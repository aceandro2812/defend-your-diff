use crate::{
    badge, icons,
    preferences::ReplyMode,
    primary_button, semantic_button,
    theme::{Palette, ThemeMode, callout, sunken_well, surface_card},
    voice,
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
    palette: &Palette,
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
            &format!(" {code} "),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::monospace(normal.size * 0.88),
                color: palette.ink,
                background: palette.sunken,
                ..Default::default()
            },
        );
        remaining = after_close;
    }
    job.append(remaining, 0.0, egui::TextFormat::simple(normal, color));
    job
}

fn render_diff(ui: &mut egui::Ui, palette: &Palette, diff: &str) {
    let mono = egui::FontId::monospace(12.5);
    for line in diff.lines() {
        let (color, bg) = if line.starts_with("+++") || line.starts_with("---") {
            (palette.ink_muted, Color32::TRANSPARENT)
        } else if line.starts_with('+') {
            (palette.diff_add_fg, palette.diff_add_bg)
        } else if line.starts_with('-') {
            (palette.diff_del_fg, palette.diff_del_bg)
        } else if line.starts_with("@@") {
            (palette.info, Color32::TRANSPARENT)
        } else {
            (palette.ink_secondary, Color32::TRANSPARENT)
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
    theme_mode: ThemeMode,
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
    pub fn new(ctx: egui::Context, theme_mode: ThemeMode) -> Self {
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
            theme_mode,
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
                self.voice_status = "Listening · up to 30 seconds".into();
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
        let palette = Palette::for_mode(self.theme_mode);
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
                        self.coverage = format!("{shown}/{total} hunks");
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
                    } else if matches!(&message, Message::Question { feedback: Some(_), .. }) {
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
                        "Transcript ready. Check wording before submitting.".into();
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

        if can_submit && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
            submit_answer = true;
        }

        // Clean top header bar with brand icon, repo context, and Light/Dark toggle
        egui::TopBottomPanel::top("review_header")
            .frame(
                egui::Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0_f32, palette.divider))
                    .inner_margin(Margin::symmetric(18, 11)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icons::shield_check(ui, 20.0, palette.accent);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("Defend Your Diff")
                                .size(14.5)
                                .strong()
                                .color(palette.ink),
                        );
                        if !self.context.is_empty() {
                            ui.label(
                                RichText::new(&self.context)
                                    .size(11.5)
                                    .color(palette.ink_muted),
                            );
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::theme_toggle_button(
                            ui,
                            self.theme_mode == ThemeMode::Dark,
                            palette.ink_secondary,
                            palette.surface_hover,
                            palette.divider,
                        )
                        .clicked()
                        {
                            let next = self.theme_mode.toggle();
                            self.theme_mode = next;
                            let _ = next.save();
                            Palette::for_mode(next).apply(ctx);
                        }
                        if !self.coverage.is_empty() {
                            badge(ui, &self.coverage, palette.ink_muted, palette.sunken);
                        }
                        if let Some(source) = &self.requirements {
                            badge(ui, source, palette.info, palette.info_soft);
                        }
                    });
                });
            });

        // Pinned bottom action bar — essential actions always stay visible
        egui::TopBottomPanel::bottom("review_actions")
            .frame(
                egui::Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0_f32, palette.divider))
                    .inner_margin(Margin::symmetric(18, 11)),
            )
            .show(ctx, |ui| {
                if !self.voice_status.is_empty() {
                    let status_color = if self.recording.is_some() {
                        palette.danger
                    } else if self.spoken {
                        palette.accent
                    } else if self.transcription.is_some() {
                        palette.info
                    } else {
                        palette.ink_muted
                    };
                    ui.horizontal(|ui| {
                        if self.recording.is_some() {
                            icons::mic(ui, 13.0, status_color);
                        } else if self.spoken {
                            icons::check_circle(ui, 13.0, status_color, false);
                        } else if self.transcription.is_some() {
                            ui.spinner();
                        }
                        ui.label(
                            RichText::new(&self.voice_status)
                                .size(11.5)
                                .color(status_color),
                        );
                    });
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| match &self.message {
                    Some(Message::Finished {
                        passed,
                        warning,
                        report,
                        ..
                    }) => {
                        if let Some(report) = report {
                            if ui
                                .button("Open report")
                                .on_hover_text("Open the Markdown report in Notepad")
                                .clicked()
                                && let Err(error) = Command::new("notepad.exe").arg(report).spawn()
                            {
                                self.voice_status = error.to_string();
                            }
                        }
                        if *warning && ui.button("Cancel push").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if *passed {
                                if primary_button(ui, &palette, "Continue push", true).clicked() {
                                    if let Err(error) = Self::send(json!({ "confirm": true })) {
                                        self.voice_status =
                                            format!("Could not continue the push: {error}");
                                        return;
                                    }
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            } else if *warning {
                                if semantic_button(
                                    ui,
                                    "Continue anyway",
                                    Color32::WHITE,
                                    Color32::from_rgb(180, 83, 9),
                                    None,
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
                                && primary_button(ui, &palette, "Submit answer", can_submit)
                                    .on_hover_text("Submit answer (Ctrl+Enter)")
                                    .clicked()
                            {
                                submit_answer = true;
                            }
                            if self.recording.is_some() {
                                if semantic_button(
                                    ui,
                                    "Stop recording",
                                    Color32::WHITE,
                                    palette.danger,
                                    None,
                                )
                                .clicked()
                                {
                                    finish_recording = true;
                                }
                            } else if self.reply_mode.allows_recording() {
                                let label = if self.spoken {
                                    "Record again"
                                } else {
                                    "Record answer"
                                };
                                if ui
                                    .add_enabled(
                                        !self.grading && !audio_busy && voice::assets().is_some(),
                                        egui::Button::new(label),
                                    )
                                    .on_disabled_hover_text("Requires the local TinyASR model files")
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
                                ui.label(
                                    RichText::new("Checking…")
                                        .size(12.0)
                                        .color(palette.ink_muted),
                                );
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

        // Main scrollable content area
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.canvas)
                    .inner_margin(Margin::symmetric(18, 16)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match &self.message {
                        Some(Message::Requirements {
                            root,
                            path,
                            preview,
                            error,
                            ..
                        }) => {
                            surface_card(ui, &palette, 16, |ui| {
                                ui.horizontal(|ui| {
                                    icons::file_text(ui, 18.0, palette.info);
                                    ui.label(
                                        RichText::new("Requirements for this review")
                                            .size(17.0)
                                            .strong()
                                            .color(palette.ink),
                                    );
                                });
                                ui.add_space(4.0);
                                if let Some(path) = path {
                                    ui.label(
                                        RichText::new(format!(
                                            "{path} changed in this push. Confirm to review against the outgoing version."
                                        ))
                                        .color(palette.ink_secondary),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("Choose a committed Markdown specification for this repository, or continue with behavior-only questions.")
                                            .color(palette.ink_secondary),
                                    );
                                }
                                ui.label(
                                    RichText::new(
                                        "Selected requirements and diff excerpts may be sent to the reviewer’s model provider.",
                                    )
                                    .size(11.5)
                                    .color(palette.ink_muted),
                                );
                                if let Some(preview) = preview {
                                    ui.add_space(6.0);
                                    egui::CollapsingHeader::new("Show requirement changes")
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            sunken_well(ui, &palette, 8, |ui| {
                                                egui::ScrollArea::both()
                                                    .max_height(180.0)
                                                    .show(ui, |ui| {
                                                        render_diff(ui, &palette, preview);
                                                    });
                                            });
                                        });
                                }
                                if let Some(error) = error {
                                    ui.add_space(6.0);
                                    callout(ui, palette.warn, palette.warn_soft, |ui| {
                                        ui.label(RichText::new(error).color(palette.ink));
                                    });
                                }
                                ui.add_space(8.0);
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
                                            &palette,
                                            "Review outgoing requirements",
                                            true,
                                        )
                                        .clicked()
                                    {
                                        Some(json!({ "selection": "keep" }))
                                    } else if path.is_none()
                                        && primary_button(
                                            ui,
                                            &palette,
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
                                            Err(error) => self.voice_status = error.to_string(),
                                        }
                                    }
                                });
                            });
                        }
                        None | Some(Message::Loading { .. }) => {
                            surface_card(ui, &palette, 20, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("Preparing your review…")
                                                .size(15.0)
                                                .strong()
                                                .color(palette.ink),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Checking outgoing diff hunks against selected requirements.",
                                            )
                                            .size(12.0)
                                            .color(palette.ink_muted),
                                        );
                                    });
                                });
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
                            // Calm, elevated Question card (shadow elevation, no neon border)
                            surface_card(ui, &palette, 16, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    badge(
                                        ui,
                                        &format!("Question {index} of {total}"),
                                        palette.accent,
                                        palette.accent_soft,
                                    );
                                    if let Some(id) =
                                        requirement.as_ref().filter(|id| !id.is_empty())
                                    {
                                        badge(
                                            ui,
                                            &format!("Section {id}"),
                                            palette.info,
                                            palette.info_soft,
                                        );
                                    }
                                });
                                ui.add_space(6.0);
                                ui.label(inline_code(ui, &palette, prompt, Some(18.0), palette.ink));
                            });

                            // Active recording indicator
                            if self.recording.is_some() {
                                ui.add_space(10.0);
                                let elapsed = self
                                    .recording_started
                                    .map(|start| start.elapsed().as_secs_f32())
                                    .unwrap_or(0.0);
                                let progress = (elapsed / 30.0).clamp(0.0, 1.0);
                                callout(ui, palette.danger, palette.danger_soft, |ui| {
                                    ui.horizontal(|ui| {
                                        icons::mic(ui, 16.0, palette.danger);
                                        ui.label(
                                            RichText::new("Recording")
                                                .strong()
                                                .color(palette.danger),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{:02}:{:02} / 00:30",
                                                elapsed as u32 / 60,
                                                elapsed as u32 % 60
                                            ))
                                            .monospace()
                                            .color(palette.ink_secondary),
                                        );
                                        ui.label(
                                            RichText::new("Speak clearly, then stop to edit.")
                                                .size(12.0)
                                                .color(palette.ink_muted),
                                        );
                                    });
                                    ui.add_space(5.0);
                                    ui.add(
                                        egui::ProgressBar::new(progress)
                                            .desired_height(4.0)
                                            .fill(palette.danger)
                                            .corner_radius(CornerRadius::same(2)),
                                    );
                                });
                            } else if self.transcription.is_some() {
                                ui.add_space(10.0);
                                callout(ui, palette.info, palette.info_soft, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Transcribing locally with TinyASR…")
                                                .strong()
                                                .color(palette.info),
                                        );
                                    });
                                });
                            }

                            // Clarification vs Retry feedback callout
                            if let Some(feedback) = feedback {
                                ui.add_space(10.0);
                                let is_clarification =
                                    feedback.starts_with("Check the transcript.");
                                if is_clarification {
                                    callout(ui, palette.info, palette.info_soft, |ui| {
                                        ui.horizontal(|ui| {
                                            icons::info_circle(ui, 15.0, palette.info);
                                            ui.label(
                                                RichText::new("Clarification · no attempt used")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.info),
                                            );
                                        });
                                        ui.add_space(2.0);
                                        ui.label(inline_code(
                                            ui,
                                            &palette,
                                            feedback,
                                            Some(13.0),
                                            palette.ink,
                                        ));
                                    });
                                } else {
                                    callout(ui, palette.warn, palette.warn_soft, |ui| {
                                        ui.horizontal(|ui| {
                                            icons::alert_triangle(ui, 15.0, palette.warn);
                                            ui.label(
                                                RichText::new("Needs another look")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.warn),
                                            );
                                        });
                                        ui.add_space(2.0);
                                        ui.label(inline_code(
                                            ui,
                                            &palette,
                                            feedback,
                                            Some(13.0),
                                            palette.ink,
                                        ));
                                    });
                                }
                            }

                            // Clean Answer / Editable Transcript card
                            if show_editor {
                                ui.add_space(10.0);
                                surface_card(ui, &palette, 14, |ui| {
                                    ui.horizontal(|ui| {
                                        if self.spoken {
                                            icons::mic(ui, 14.0, palette.accent);
                                            ui.label(
                                                RichText::new("Editable transcript")
                                                    .size(12.5)
                                                    .strong()
                                                    .color(palette.accent),
                                            );
                                            ui.label(
                                                RichText::new("Check any misheard words before submitting")
                                                    .size(11.5)
                                                    .color(palette.ink_muted),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Your answer")
                                                    .size(12.5)
                                                    .strong()
                                                    .color(palette.ink_secondary),
                                            );
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new("Ctrl+Enter")
                                                        .size(11.0)
                                                        .color(palette.ink_muted),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                    let response = ui.add_enabled(
                                        !self.grading && !audio_busy,
                                        egui::TextEdit::multiline(&mut self.answer)
                                            .hint_text(if self.spoken {
                                                "Edit your transcript…"
                                            } else {
                                                "Explain the expected outcome in plain language…"
                                            })
                                            .desired_rows(3)
                                            .desired_width(f32::INFINITY),
                                    );
                                    if self.focus_editor && !self.grading && !audio_busy {
                                        response.request_focus();
                                        self.focus_editor = false;
                                    }
                                    let count = self.answer.len();
                                    if count > 3500 {
                                        ui.label(
                                            RichText::new(format!("{count} / 4000 characters"))
                                                .size(11.0)
                                                .color(if count > 4000 {
                                                    palette.danger
                                                } else {
                                                    palette.warn
                                                }),
                                        );
                                    }
                                });
                            }

                            // Diff evidence tucked cleanly below
                            ui.add_space(10.0);
                            egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "Diff evidence  ·  {}",
                                    file.trim_start_matches("diff --git ")
                                ))
                                .size(12.5)
                                .color(palette.ink_secondary),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                sunken_well(ui, &palette, 10, |ui| {
                                    egui::ScrollArea::both()
                                        .max_height(155.0)
                                        .show(ui, |ui| {
                                            render_diff(ui, &palette, diff);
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
                            let (accent, soft, title, hint) = if *passed {
                                (
                                    palette.accent,
                                    palette.accent_soft,
                                    "Review passed",
                                    "Everything checks out. Click Continue push to finish pushing.",
                                )
                            } else if *warning {
                                (
                                    palette.warn,
                                    palette.warn_soft,
                                    "Findings in warn mode",
                                    "Review the report, continue without a pass receipt, or cancel the push.",
                                )
                            } else {
                                (
                                    palette.danger,
                                    palette.danger_soft,
                                    "Push blocked",
                                    "Open the report to see what needs attention before retrying.",
                                )
                            };
                            surface_card(ui, &palette, 20, |ui| {
                                ui.horizontal(|ui| {
                                    if *passed {
                                        icons::check_circle(ui, 28.0, accent, true);
                                    } else if *warning {
                                        icons::alert_triangle(ui, 26.0, accent);
                                    } else {
                                        icons::x_circle(ui, 26.0, accent);
                                    }
                                    ui.add_space(4.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new(title)
                                                .size(20.0)
                                                .strong()
                                                .color(palette.ink),
                                        );
                                        ui.label(
                                            RichText::new(hint)
                                                .size(12.0)
                                                .color(palette.ink_muted),
                                        );
                                    });
                                });
                                ui.add_space(10.0);
                                callout(ui, accent, soft, |ui| {
                                    ui.label(inline_code(
                                        ui,
                                        &palette,
                                        message,
                                        Some(13.5),
                                        palette.ink,
                                    ));
                                });
                                if let Some(report) = report {
                                    ui.add_space(10.0);
                                    sunken_well(ui, &palette, 8, |ui| {
                                        ui.horizontal(|ui| {
                                            icons::file_text(ui, 14.0, palette.ink_muted);
                                            ui.label(
                                                RichText::new(report.display().to_string())
                                                    .size(11.5)
                                                    .monospace()
                                                    .color(palette.ink_secondary),
                                            );
                                        });
                                    });
                                }
                            });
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
        if submit_answer {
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
