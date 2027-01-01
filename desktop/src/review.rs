use crate::{ACCENT, heading, preferences::ReplyMode, voice};
use eframe::egui::{self, RichText};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    process::Command,
    sync::mpsc,
    thread,
    time::Duration,
};

fn inline_code(
    ui: &egui::Ui,
    text: &str,
    size: Option<f32>,
    color: egui::Color32,
) -> egui::text::LayoutJob {
    let mut normal = egui::TextStyle::Body.resolve(ui.style());
    if let Some(size) = size {
        normal.size = size;
    }
    let mut job = egui::text::LayoutJob::default();
    let mut remaining = text;
    while let Some((before, after_open)) = remaining.split_once('`') {
        let Some((code, after_close)) = after_open.split_once('`') else {
            break;
        };
        job.append(before, 0.0, egui::TextFormat::simple(normal.clone(), color));
        job.append(
            code,
            0.0,
            egui::TextFormat::simple(egui::FontId::monospace(normal.size), color),
        );
        remaining = after_close;
    }
    job.append(remaining, 0.0, egui::TextFormat::simple(normal, color));
    job
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Message {
    Requirements {
        #[serde(flatten)]
        context: ReviewContext,
        root: PathBuf,
        path: Option<String>,
        preview: Option<String>,
        error: Option<String>,
    },
    Loading {
        #[serde(flatten)]
        context: ReviewContext,
        requirements: Option<String>,
    },
    Question {
        index: usize,
        total: usize,
        prompt: String,
        file: String,
        diff: String,
        feedback: Option<String>,
        requirement: Option<String>,
    },
    Finished {
        passed: bool,
        #[serde(default)]
        warning: bool,
        message: String,
        report: Option<PathBuf>,
    },
}

#[derive(Deserialize)]
struct ReviewContext {
    workspace: String,
    r#ref: String,
    head: String,
    shown: usize,
    total: usize,
}

pub struct Review {
    incoming: mpsc::Receiver<Message>,
    message: Option<Message>,
    context: String,
    coverage: String,
    requirements: Option<String>,
    reply_mode: ReplyMode,
    typed_fallback: bool,
    answer: String,
    spoken: bool,
    grading: bool,
    recording: Option<voice::Recording>,
    transcription: Option<mpsc::Receiver<Result<String, String>>>,
    voice_status: String,
}

impl Review {
    pub fn new(ctx: egui::Context) -> Self {
        let (send, incoming) = mpsc::channel();
        thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                let Ok(message) = serde_json::from_str(&line) else {
                    break;
                };
                if send.send(message).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            ctx.request_repaint();
        });
        Self {
            incoming,
            message: None,
            context: String::new(),
            coverage: String::new(),
            requirements: None,
            reply_mode: ReplyMode::load(),
            typed_fallback: false,
            answer: String::new(),
            spoken: false,
            grading: false,
            recording: None,
            transcription: None,
            voice_status: String::new(),
        }
    }

    fn send(message: Value) -> io::Result<()> {
        let mut output = io::stdout().lock();
        writeln!(output, "{message}")?;
        output.flush()
    }

    fn start_recording(&mut self) {
        if !self.reply_mode.allows_recording() {
            return;
        }
        if voice::assets().is_none() {
            self.typed_fallback = true;
            self.voice_status = "TinyASR models are unavailable. You can type your answer.".into();
            return;
        }
        match voice::Recording::start() {
            Ok(recording) => {
                self.recording = Some(recording);
                self.voice_status = "Recording · up to 30 seconds".into();
            }
            Err(error) => {
                self.typed_fallback = true;
                self.voice_status =
                    format!("Could not start recording. You can type your answer. {error}");
            }
        }
    }

    fn stop_recording(&mut self, ctx: egui::Context) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        match recording.stop() {
            Ok(pcm) => {
                let (send, receive) = mpsc::channel();
                self.transcription = Some(receive);
                self.voice_status = "Transcribing locally…".into();
                let question = match &self.message {
                    Some(Message::Question { prompt, .. }) => prompt.clone(),
                    _ => String::new(),
                };
                thread::spawn(move || {
                    let _ = send.send(voice::transcribe(pcm, &question));
                    ctx.request_repaint();
                });
            }
            Err(error) => self.voice_status = error,
        }
    }
}

impl eframe::App for Review {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut start_automatically = false;
        loop {
            match self.incoming.try_recv() {
                Ok(message) => {
                    if let Message::Loading { context, .. }
                    | Message::Requirements { context, .. } = &message
                    {
                        let ReviewContext {
                            workspace,
                            r#ref,
                            head,
                            shown,
                            total,
                        } = context;
                        self.context = format!(
                            "{workspace}  ·  {}  ·  {head}",
                            r#ref.trim_start_matches("refs/heads/")
                        );
                        self.coverage = format!("{shown} of {total} changed hunks selected");
                    }
                    if let Message::Loading { requirements, .. } = &message {
                        self.requirements = requirements.clone();
                    }
                    start_automatically = false;
                    if matches!(&message, Message::Question { feedback: None, .. }) {
                        self.answer.clear();
                        self.spoken = false;
                        self.typed_fallback = false;
                        self.voice_status.clear();
                        start_automatically = self.reply_mode.starts_recording();
                    }
                    self.grading = false;
                    self.message = Some(message);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    start_automatically = false;
                    self.recording = None;
                    if !matches!(self.message, Some(Message::Finished { .. })) {
                        self.message = Some(Message::Finished {
                            passed: false,
                            warning: false,
                            message: "The Git review closed.".into(),
                            report: None,
                        });
                    }
                    break;
                }
            }
        }
        if start_automatically && self.recording.is_none() && self.transcription.is_none() {
            self.start_recording();
        }
        if let Some(receiver) = &self.transcription {
            match receiver.try_recv() {
                Ok(Ok(text)) => {
                    self.answer = text;
                    self.spoken = true;
                    self.voice_status =
                        "Transcript ready. Check the wording before submitting.".into();
                    self.transcription = None;
                }
                Ok(Err(error)) => {
                    self.voice_status = error;
                    self.transcription = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.voice_status = "Transcription stopped. You can type your answer.".into();
                    self.transcription = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(recording) = &self.recording {
            if recording.expired() {
                self.stop_recording(ctx.clone());
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        let mut finish_recording = false;
        let mut start_recording = false;
        let mut type_instead = false;
        let mut selecting_requirements = false;
        egui::TopBottomPanel::bottom("review_actions").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(Message::Finished {
                    passed,
                    warning,
                    report,
                    ..
                }) = &self.message
                {
                    let can_continue = *passed || *warning;
                    if let Some(report) = report
                        && ui.button("Open report").clicked()
                        && let Err(error) = Command::new("notepad.exe").arg(report).spawn()
                    {
                        self.voice_status = error.to_string();
                    }
                    if ui
                        .button(if can_continue {
                            "Continue push"
                        } else {
                            "Close"
                        })
                        .clicked()
                    {
                        if can_continue && let Err(error) = Self::send(json!({ "confirm": true })) {
                            self.voice_status = format!("Could not continue the push: {error}");
                            return;
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if *warning && ui.button("Cancel push").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                } else if ui.button("Cancel push").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            if !self.voice_status.is_empty() {
                ui.label(&self.voice_status);
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(&self.context).color(ACCENT));
                heading(ui, "Review your push");
                ui.label(&self.coverage);
                if let Some(source) = &self.requirements {
                    ui.label(format!("Requirements: {source}"));
                }
                ui.separator();
                match &self.message {
                    Some(Message::Requirements { root, path, preview, error, .. }) => {
                        ui.label(RichText::new("Requirements for this review").size(19.0).strong());
                        if let Some(path) = path {
                            ui.label(format!("{path} changed in this push. The review will use the outgoing version."));
                        } else {
                            ui.label("Choose a committed Markdown specification for this repository, or continue with a behavior-only review.");
                        }
                        ui.label("Selected requirements and diff excerpts may be sent to the reviewer’s model provider.");
                        if let Some(preview) = preview {
                            egui::CollapsingHeader::new("Show requirement changes")
                                .default_open(true)
                                .show(ui, |ui| {
                                    egui::ScrollArea::both().max_height(160.0).show(ui, |ui| {
                                        ui.monospace(preview);
                                    });
                                });
                        }
                        if let Some(error) = error {
                            ui.label(RichText::new(error).color(egui::Color32::LIGHT_YELLOW));
                        }
                        ui.horizontal_wrapped(|ui| {
                            let choice = if ui.button("Choose Markdown…").clicked() {
                                rfd::FileDialog::new().set_directory(root).add_filter("Markdown", &["md"]).pick_file()
                                    .map(|path| json!({ "selection": "file", "path": path }))
                            } else if path.is_some() && ui.button("Review outgoing requirements").clicked() {
                                Some(json!({ "selection": "keep" }))
                            } else if path.is_none() && ui.button("Continue without requirements").clicked() {
                                Some(json!({ "selection": "skip" }))
                            } else { None };
                            if let Some(choice) = choice {
                                match Self::send(choice) {
                                    Ok(()) => selecting_requirements = true,
                                    Err(error) => self.voice_status = error.to_string(),
                                }
                            }
                        });
                    }
                    None | Some(Message::Loading { .. }) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Antigravity is preparing questions…");
                        });
                    }
                    Some(Message::Question {
                        index,
                        total,
                        prompt,
                        file,
                        diff,
                        feedback,
                        requirement,
                    }) => {
                        ui.label(
                            RichText::new(format!("Question {index} of {total}")).color(ACCENT),
                        );
                        ui.label(inline_code(
                            ui,
                            prompt,
                            Some(19.0),
                            ui.visuals().strong_text_color(),
                        ));
                        if let Some(id) = requirement.as_ref().filter(|id| !id.is_empty()) {
                            ui.label(format!("Requirement section {id}"));
                        }
                        egui::CollapsingHeader::new(file.trim_start_matches("diff --git "))
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::ScrollArea::both().max_height(124.0).show(ui, |ui| {
                                    ui.monospace(diff);
                                });
                            });
                        if let Some(feedback) = feedback {
                            ui.label(inline_code(ui, feedback, None, egui::Color32::LIGHT_YELLOW));
                        }
                        let audio_busy = self.transcription.is_some() || self.recording.is_some();
                        let show_editor = self.reply_mode.shows_editor(self.spoken, self.typed_fallback);
                        if show_editor {
                            ui.add_enabled(
                                !self.grading && !audio_busy,
                                egui::TextEdit::multiline(&mut self.answer)
                                    .hint_text(if self.spoken { "Edit your transcript" } else { "Type your answer" })
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY),
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            if self.recording.is_some() {
                                if ui.button("Stop recording").clicked() {
                                    finish_recording = true;
                                }
                            } else if self.reply_mode.allows_recording() && ui
                                .add_enabled(
                                    !self.grading && !audio_busy && voice::assets().is_some(),
                                    egui::Button::new(if self.spoken { "Record again" } else { "Record answer" }),
                                )
                                .on_disabled_hover_text("Requires the local TinyASR model files")
                                .clicked()
                            {
                                start_recording = true;
                            }
                            if !show_editor && self.transcription.is_none() && ui.button("Type instead").clicked() {
                                type_instead = true;
                            }
                            if show_editor && ui
                                .add_enabled(
                                    !self.grading
                                        && !audio_busy
                                        && !self.answer.trim().is_empty()
                                        && self.answer.len() <= 4000,
                                    egui::Button::new("Submit answer"),
                                )
                                .clicked()
                            {
                                match Self::send(json!({ "answer": self.answer, "spoken": self.spoken })) {
                                    Ok(()) => self.grading = true,
                                    Err(error) => self.voice_status = error.to_string(),
                                }
                            }
                            if self.grading {
                                ui.spinner();
                                ui.label("Checking answer…");
                            }
                        });
                    }
                    Some(Message::Finished { passed, warning, message, .. }) => {
                        ui.label(
                            RichText::new(if *passed {
                                "Review passed"
                            } else if *warning {
                                "Review has findings"
                            } else {
                                "Review ended"
                            })
                            .size(20.0)
                            .strong(),
                        );
                        ui.label(inline_code(ui, message, None, ui.visuals().text_color()));
                    }
                }
            });
        });
        if start_recording {
            self.start_recording();
        }
        if type_instead {
            self.recording = None;
            self.typed_fallback = true;
            self.voice_status.clear();
        }
        if selecting_requirements {
            self.message = None;
        }
        if finish_recording {
            self.stop_recording(ctx.clone());
        }
    }
}
