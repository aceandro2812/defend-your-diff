use crate::{
    ACCENT, ACCENT_BG, ACCENT_BORDER, BG_CANVAS, BG_CARD, BG_SUNKEN, BORDER, INFO_BG, INFO_BORDER,
    INFO_FG, RECORD_BG, RECORD_BORDER, RECORD_FG, TEXT_MUTED, TEXT_PRIMARY, WARN_BG, WARN_BORDER,
    WARN_FG, action_button, card, heading, pill, preferences::ReplyMode, primary_button, voice,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn inline_code(
    ui: &egui::Ui,
    text: &str,
    size: Option<f32>,
    color: Color32,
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
            egui::TextFormat {
                font_id: egui::FontId::monospace(normal.size * 0.92),
                color: ACCENT,
                background: BG_SUNKEN,
                ..Default::default()
            },
        );
        remaining = after_close;
    }
    job.append(remaining, 0.0, egui::TextFormat::simple(normal, color));
    job
}

fn render_diff(ui: &mut egui::Ui, diff: &str) {
    let mono = egui::FontId::monospace(12.5);
    for line in diff.lines() {
        let (color, bg) = if line.starts_with("+++") || line.starts_with("---") {
            (TEXT_MUTED, Color32::TRANSPARENT)
        } else if line.starts_with('+') {
            (
                Color32::from_rgb(134, 239, 172),
                Color32::from_rgba_unmultiplied(34, 90, 64, 90),
            )
        } else if line.starts_with('-') {
            (
                Color32::from_rgb(252, 165, 165),
                Color32::from_rgba_unmultiplied(120, 40, 45, 90),
            )
        } else if line.starts_with("@@") {
            (INFO_FG, Color32::TRANSPARENT)
        } else {
            (TEXT_PRIMARY, Color32::TRANSPARENT)
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(
            line,
            0.0,
            egui::TextFormat {
                font_id: mono.clone(),
                color,
                background: bg,
                ..Default::default()
            },
        );
        ui.label(job);
    }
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
    recording_started: Option<Instant>,
    transcription: Option<mpsc::Receiver<Result<String, String>>>,
    voice_status: String,
    focus_editor: bool,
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
            recording_started: None,
            transcription: None,
            voice_status: String::new(),
            focus_editor: false,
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
            self.focus_editor = true;
            self.voice_status = "TinyASR models are unavailable. You can type your answer.".into();
            return;
        }
        match voice::Recording::start() {
            Ok(recording) => {
                self.recording = Some(recording);
                self.recording_started = Some(Instant::now());
                self.voice_status = "Microphone active · speak up to 30 seconds".into();
            }
            Err(error) => {
                self.typed_fallback = true;
                self.focus_editor = true;
                self.voice_status =
                    format!("Could not start recording. You can type your answer. {error}");
            }
        }
    }

    fn stop_recording(&mut self, ctx: egui::Context) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        self.recording_started = None;
        match recording.stop() {
            Ok(pcm) => {
                let (send, receive) = mpsc::channel();
                self.transcription = Some(receive);
                self.voice_status = "Transcribing locally with TinyASR…".into();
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
                        self.coverage = format!("{shown} of {total} hunks");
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
                        if !start_automatically {
                            self.focus_editor = true;
                        }
                    } else if matches!(
                        &message,
                        Message::Question {
                            feedback: Some(_),
                            ..
                        }
                    ) {
                        self.focus_editor = true;
                    }
                    self.grading = false;
                    self.message = Some(message);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    start_automatically = false;
                    self.recording = None;
                    self.recording_started = None;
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
                    self.focus_editor = true;
                    self.voice_status =
                        "Transcript ready. Review and edit the wording before submitting.".into();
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
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }

        let mut finish_recording = false;
        let mut start_recording = false;
        let mut submit_answer = false;
        let mut type_instead = false;
        let mut selecting_requirements = false;

        let is_question = matches!(self.message, Some(Message::Question { .. }));
        let audio_busy = self.transcription.is_some() || self.recording.is_some();
        let show_editor = self
            .reply_mode
            .shows_editor(self.spoken, self.typed_fallback);
        let can_submit = is_question
            && show_editor
            && !self.grading
            && !audio_busy
            && !self.answer.trim().is_empty()
            && self.answer.len() <= 4000;

        // Keyboard shortcut: Ctrl+Enter submits the current answer
        if can_submit
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
        {
            submit_answer = true;
        }

        // Pinned bottom action bar — essential actions always stay visible while content scrolls
        egui::TopBottomPanel::bottom("review_actions")
            .frame(
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                if !self.voice_status.is_empty() {
                    let status_color = if self.recording.is_some() {
                        RECORD_FG
                    } else if self.spoken {
                        ACCENT
                    } else if self.transcription.is_some() {
                        INFO_FG
                    } else {
                        TEXT_MUTED
                    };
                    ui.label(
                        RichText::new(&self.voice_status)
                            .small()
                            .color(status_color),
                    );
                    ui.add_space(2.0);
                }
                ui.horizontal(|ui| match &self.message {
                    Some(Message::Finished {
                        passed,
                        warning,
                        report,
                        ..
                    }) => {
                        if let Some(report) = report
                            && ui
                                .button("Open report")
                                .on_hover_text("Open the Markdown report in Notepad")
                                .clicked()
                            && let Err(error) = Command::new("notepad.exe").arg(report).spawn()
                        {
                            self.voice_status = error.to_string();
                        }
                        if *warning && ui.button("Cancel push").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if *passed {
                                if primary_button(ui, "Continue push", true).clicked() {
                                    if let Err(error) = Self::send(json!({ "confirm": true })) {
                                        self.voice_status =
                                            format!("Could not continue the push: {error}");
                                        return;
                                    }
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            } else if *warning {
                                if action_button(
                                    ui,
                                    "Continue push (warn)",
                                    WARN_FG,
                                    WARN_BG,
                                    WARN_BORDER,
                                )
                                .on_hover_text("Proceeds with push without saving a pass receipt")
                                .clicked()
                                {
                                    if let Err(error) = Self::send(json!({ "confirm": true })) {
                                        self.voice_status =
                                            format!("Could not continue the push: {error}");
                                        return;
                                    }
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            } else if ui.button("Close").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    Some(Message::Question { .. }) => {
                        if ui.button("Cancel push").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if show_editor
                                && primary_button(ui, "Submit answer", can_submit)
                                    .on_hover_text("Submit answer (Ctrl+Enter)")
                                    .clicked()
                            {
                                submit_answer = true;
                            }
                            if self.recording.is_some() {
                                if action_button(
                                    ui,
                                    "Stop recording",
                                    RECORD_FG,
                                    RECORD_BG,
                                    RECORD_BORDER,
                                )
                                .clicked()
                                {
                                    finish_recording = true;
                                }
                            } else if self.reply_mode.allows_recording() {
                                let rec_label = if self.spoken {
                                    "Record again"
                                } else {
                                    "Record answer"
                                };
                                if ui
                                    .add_enabled(
                                        !self.grading && !audio_busy && voice::assets().is_some(),
                                        egui::Button::new(rec_label),
                                    )
                                    .on_disabled_hover_text(
                                        "Requires the local TinyASR model files",
                                    )
                                    .clicked()
                                {
                                    start_recording = true;
                                }
                            }
                            if !show_editor
                                && self.transcription.is_none()
                                && ui.button("Type instead").clicked()
                            {
                                type_instead = true;
                            }
                            if self.grading {
                                ui.spinner();
                                ui.label(RichText::new("Checking answer…").small().color(INFO_FG));
                            }
                        });
                    }
                    _ => {
                        if ui.button("Cancel push").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Compact header with metadata pills
                        ui.horizontal_wrapped(|ui| {
                            heading(ui, "Review your push");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if !self.coverage.is_empty() {
                                        pill(ui, &self.coverage, TEXT_MUTED, BG_CARD, BORDER);
                                    }
                                    if let Some(source) = &self.requirements {
                                        pill(ui, source, INFO_FG, INFO_BG, INFO_BORDER);
                                    }
                                },
                            );
                        });
                        if !self.context.is_empty() {
                            ui.label(RichText::new(&self.context).small().color(ACCENT));
                        }
                        ui.add_space(6.0);

                        match &self.message {
                            Some(Message::Requirements {
                                root,
                                path,
                                preview,
                                error,
                                ..
                            }) => {
                                card(ui, BG_CARD, BORDER, 14, |ui| {
                                    ui.label(
                                        RichText::new("Requirements for this review")
                                            .size(18.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    if let Some(path) = path {
                                        ui.label(format!(
                                            "{path} changed in this push. Confirm to review against the outgoing version."
                                        ));
                                    } else {
                                        ui.label("Choose a committed Markdown specification for this repository, or continue with behavior-only questions.");
                                    }
                                    ui.label(
                                        RichText::new(
                                            "Selected requirements and diff excerpts may be sent to the reviewer’s model provider.",
                                        )
                                        .small()
                                        .color(TEXT_MUTED),
                                    );
                                    if let Some(preview) = preview {
                                        ui.add_space(4.0);
                                        egui::CollapsingHeader::new("Show requirement changes")
                                            .default_open(true)
                                            .show(ui, |ui| {
                                                card(ui, BG_SUNKEN, BORDER, 8, |ui| {
                                                    egui::ScrollArea::both()
                                                        .max_height(180.0)
                                                        .show(ui, |ui| {
                                                            render_diff(ui, preview);
                                                        });
                                                });
                                            });
                                    }
                                    if let Some(error) = error {
                                        ui.add_space(4.0);
                                        card(ui, WARN_BG, WARN_BORDER, 8, |ui| {
                                            ui.label(RichText::new(error).color(WARN_FG));
                                        });
                                    }
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let choice = if ui.button("Choose Markdown…").clicked() {
                                            rfd::FileDialog::new()
                                                .set_directory(root)
                                                .add_filter("Markdown", &["md"])
                                                .pick_file()
                                                .map(|path| {
                                                    json!({ "selection": "file", "path": path })
                                                })
                                        } else if path.is_some()
                                            && primary_button(
                                                ui,
                                                "Review outgoing requirements",
                                                true,
                                            )
                                            .clicked()
                                        {
                                            Some(json!({ "selection": "keep" }))
                                        } else if path.is_none()
                                            && primary_button(
                                                ui,
                                                "Continue without requirements",
                                                true,
                                            )
                                            .clicked()
                                        {
                                            Some(json!({ "selection": "skip" }))
                                        } else {
                                            None
                                        };
                                        if let Some(choice) = choice {
                                            match Self::send(choice) {
                                                Ok(()) => selecting_requirements = true,
                                                Err(error) => {
                                                    self.voice_status = error.to_string()
                                                }
                                            }
                                        }
                                    });
                                });
                            }
                            None | Some(Message::Loading { .. }) => {
                                card(ui, BG_CARD, BORDER, 18, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Antigravity is preparing questions…")
                                                .size(15.0)
                                                .color(TEXT_PRIMARY),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(
                                            "Analyzing sampled diff hunks and selected requirements.",
                                        )
                                        .small()
                                        .color(TEXT_MUTED),
                                    );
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
                                // Visually dominant Question card
                                card(ui, BG_CARD, ACCENT_BORDER, 14, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        pill(
                                            ui,
                                            &format!("QUESTION {index} OF {total}"),
                                            ACCENT,
                                            ACCENT_BG,
                                            ACCENT_BORDER,
                                        );
                                        if let Some(id) =
                                            requirement.as_ref().filter(|id| !id.is_empty())
                                        {
                                            pill(
                                                ui,
                                                &format!("Section {id}"),
                                                INFO_FG,
                                                INFO_BG,
                                                INFO_BORDER,
                                            );
                                        }
                                    });
                                    ui.add_space(4.0);
                                    ui.label(inline_code(
                                        ui,
                                        prompt,
                                        Some(18.5),
                                        TEXT_PRIMARY,
                                    ));
                                });

                                ui.add_space(4.0);

                                // Prominent active recording banner when mic is open
                                if self.recording.is_some() {
                                    let elapsed = self
                                        .recording_started
                                        .map(|start| start.elapsed().as_secs_f32())
                                        .unwrap_or(0.0);
                                    let progress = (elapsed / 30.0).clamp(0.0, 1.0);
                                    card(ui, RECORD_BG, RECORD_BORDER, 12, |ui| {
                                        ui.horizontal(|ui| {
                                            pill(
                                                ui,
                                                "RECORDING",
                                                RECORD_FG,
                                                BG_SUNKEN,
                                                RECORD_BORDER,
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{:02}:{:02} / 00:30",
                                                    elapsed as u32 / 60,
                                                    elapsed as u32 % 60
                                                ))
                                                .strong()
                                                .color(RECORD_FG),
                                            );
                                            ui.label(
                                                RichText::new("Speak your answer, then click Stop recording.")
                                                    .small()
                                                    .color(TEXT_PRIMARY),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::ProgressBar::new(progress)
                                                .desired_height(5.0)
                                                .fill(RECORD_FG),
                                        );
                                    });
                                    ui.add_space(4.0);
                                } else if self.transcription.is_some() {
                                    card(ui, INFO_BG, INFO_BORDER, 12, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new("Transcribing locally with TinyASR…")
                                                    .strong()
                                                    .color(INFO_FG),
                                            );
                                        });
                                    });
                                    ui.add_space(4.0);
                                }

                                // Distinct Clarification vs Retry Feedback card
                                if let Some(feedback) = feedback {
                                    let is_clarification =
                                        feedback.starts_with("Check the transcript.");
                                    if is_clarification {
                                        card(ui, INFO_BG, INFO_BORDER, 12, |ui| {
                                            ui.horizontal(|ui| {
                                                pill(
                                                    ui,
                                                    "CLARIFICATION · NO ATTEMPT USED",
                                                    INFO_FG,
                                                    BG_SUNKEN,
                                                    INFO_BORDER,
                                                );
                                            });
                                            ui.add_space(3.0);
                                            ui.label(inline_code(ui, feedback, None, TEXT_PRIMARY));
                                        });
                                    } else {
                                        card(ui, WARN_BG, WARN_BORDER, 12, |ui| {
                                            ui.horizontal(|ui| {
                                                pill(
                                                    ui,
                                                    "RETRY FEEDBACK",
                                                    WARN_FG,
                                                    BG_SUNKEN,
                                                    WARN_BORDER,
                                                );
                                            });
                                            ui.add_space(3.0);
                                            ui.label(inline_code(ui, feedback, None, TEXT_PRIMARY));
                                        });
                                    }
                                    ui.add_space(4.0);
                                }

                                // Answer / Editable Transcript editor
                                if show_editor {
                                    let border = if self.spoken {
                                        ACCENT_BORDER
                                    } else {
                                        BORDER
                                    };
                                    card(ui, BG_CARD, border, 10, |ui| {
                                        ui.horizontal(|ui| {
                                            if self.spoken {
                                                pill(
                                                    ui,
                                                    "EDITABLE TRANSCRIPT",
                                                    ACCENT,
                                                    ACCENT_BG,
                                                    ACCENT_BORDER,
                                                );
                                                ui.label(
                                                    RichText::new(
                                                        "Fix any misheard words before submitting.",
                                                    )
                                                    .small()
                                                    .color(TEXT_MUTED),
                                                );
                                            } else {
                                                ui.label(
                                                    RichText::new("Your answer")
                                                        .small()
                                                        .strong()
                                                        .color(TEXT_MUTED),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new("Ctrl+Enter to submit")
                                                                .size(11.0)
                                                                .color(TEXT_MUTED),
                                                        );
                                                    },
                                                );
                                            }
                                        });
                                        ui.add_space(2.0);
                                        let response = ui.add_enabled(
                                            !self.grading && !audio_busy,
                                            egui::TextEdit::multiline(&mut self.answer)
                                                .hint_text(if self.spoken {
                                                    "Edit your transcript before submitting…"
                                                } else {
                                                    "Explain the expected outcome in plain language…"
                                                })
                                                .desired_rows(3)
                                                .desired_width(f32::INFINITY)
                                                .frame(true),
                                        );
                                        if self.focus_editor && !self.grading && !audio_busy {
                                            response.request_focus();
                                            self.focus_editor = false;
                                        }
                                        let count = self.answer.len();
                                        if count > 3500 {
                                            ui.label(
                                                RichText::new(format!("{count} / 4000 characters"))
                                                    .small()
                                                    .color(if count > 4000 {
                                                        RECORD_FG
                                                    } else {
                                                        WARN_FG
                                                    }),
                                            );
                                        }
                                    });
                                    ui.add_space(4.0);
                                }

                                // Diff evidence kept accessible below without crowding the answer
                                egui::CollapsingHeader::new(
                                    RichText::new(format!(
                                        "Diff evidence · {}",
                                        file.trim_start_matches("diff --git ")
                                    ))
                                    .color(TEXT_MUTED),
                                )
                                .default_open(true)
                                .show(ui, |ui| {
                                    card(ui, BG_SUNKEN, BORDER, 8, |ui| {
                                        egui::ScrollArea::both()
                                            .max_height(150.0)
                                            .show(ui, |ui| {
                                                render_diff(ui, diff);
                                            });
                                    });
                                });
                            }
                            Some(Message::Finished {
                                passed,
                                warning,
                                message,
                                report,
                            }) => {
                                let (badge, title, fg, bg, border, hint) = if *passed {
                                    (
                                        "PASSED",
                                        "Review passed",
                                        ACCENT,
                                        ACCENT_BG,
                                        ACCENT_BORDER,
                                        "Click Continue push to proceed with your Git push.",
                                    )
                                } else if *warning {
                                    (
                                        "FINDINGS · WARN MODE",
                                        "Review has findings",
                                        WARN_FG,
                                        WARN_BG,
                                        WARN_BORDER,
                                        if report.is_some() {
                                            "Open the report, continue without a pass receipt, or cancel the push."
                                        } else {
                                            "Continue without a pass receipt or cancel the push."
                                        },
                                    )
                                } else if report.is_some() {
                                    (
                                        "BLOCKED",
                                        "Review ended",
                                        RECORD_FG,
                                        RECORD_BG,
                                        RECORD_BORDER,
                                        "The push was stopped. Open the report for details before retrying.",
                                    )
                                } else {
                                    (
                                        "REVIEW ENDED",
                                        "Review ended",
                                        RECORD_FG,
                                        RECORD_BG,
                                        RECORD_BORDER,
                                        "Check the Git terminal for the push outcome.",
                                    )
                                };
                                card(ui, bg, border, 16, |ui| {
                                    pill(ui, badge, fg, BG_SUNKEN, border);
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(title)
                                            .size(22.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(inline_code(ui, message, Some(14.0), TEXT_PRIMARY));
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(hint).small().color(TEXT_MUTED));
                                    if let Some(report) = report {
                                        ui.add_space(4.0);
                                        egui::Frame::new()
                                            .fill(BG_SUNKEN)
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(Margin::symmetric(8, 4))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Report: {}",
                                                        report.display()
                                                    ))
                                                    .small()
                                                    .color(TEXT_MUTED),
                                                );
                                            });
                                    }
                                });
                            }
                        }
                    });
            });

        if start_recording {
            self.start_recording();
        }
        if type_instead {
            self.recording = None;
            self.recording_started = None;
            self.typed_fallback = true;
            self.focus_editor = true;
            self.voice_status.clear();
        }
        if selecting_requirements {
            self.message = None;
        }
        if submit_answer && !self.answer.trim().is_empty() && self.answer.len() <= 4000 {
            match Self::send(json!({ "answer": self.answer, "spoken": self.spoken })) {
                Ok(()) => self.grading = true,
                Err(error) => self.voice_status = error.to_string(),
            }
        }
        if finish_recording {
            self.stop_recording(ctx.clone());
        }
    }
}
