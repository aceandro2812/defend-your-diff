use crate::{
    badge, icons,
    preferences::ReplyMode,
    primary_button, section_label,
    theme::{Palette, ThemeMode, sunken_well, surface_card},
};
use eframe::egui::{self, Margin, RichText, Stroke};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::{fs::MetadataExt, process::CommandExt};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
};

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    root: String,
    agent: String,
    block: bool,
}

struct Repository {
    path: PathBuf,
    selected: bool,
    status: String,
    requirements: RequirementChoice,
}

#[derive(Clone)]
enum RequirementChoice {
    Keep,
    File(PathBuf),
    Clear,
}

enum Update {
    Scan(Result<Vec<Repository>, String>),
    Repository(PathBuf, String),
    Finished,
}

pub struct Setup {
    settings: Settings,
    theme_mode: ThemeMode,
    reply_mode: ReplyMode,
    reply_error: Option<String>,
    repositories: Vec<Repository>,
    updates: Option<mpsc::Receiver<Update>>,
    status: String,
}

fn discover(root: &Path) -> Result<Vec<Repository>, String> {
    let root = std::path::absolute(root).map_err(|error| error.to_string())?;
    let mut pending = vec![root];
    let mut repositories = Vec::new();
    let mut visited = 0;
    while let Some(path) = pending.pop() {
        visited += 1;
        if visited > 10_000 {
            return Err(
                "This folder has more than 10,000 directories. Choose a smaller folder.".into(),
            );
        }
        if path.join(".git").exists() {
            repositories.push(Repository {
                path,
                selected: true,
                status: "Ready".into(),
                requirements: RequirementChoice::Keep,
            });
            continue;
        }
        let entries =
            fs::read_dir(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.')
                || matches!(
                    name.to_str(),
                    Some("node_modules" | "target" | "dist" | "vendor")
                )
            {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            #[cfg(windows)]
            if metadata.file_attributes() & 0x400 != 0 {
                continue;
            }
            if metadata.is_dir() && !metadata.file_type().is_symlink() {
                pending.push(entry.path());
            }
        }
    }
    repositories.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(repositories)
}

fn find_agent() -> String {
    env::var_os("PATH")
        .into_iter()
        .flat_map(|value| env::split_paths(&value).collect::<Vec<_>>())
        .map(|dir| dir.join("agy.exe"))
        .chain(env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("agy/bin/agy.exe")))
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn engine(exe: &Path) -> Result<(PathBuf, PathBuf), String> {
    let dir = exe.parent().ok_or("The application path is unavailable.")?;
    let bundled_node = dir.join("runtime/node.exe");
    let bundled_cli = dir.join("engine/cli.js");
    if bundled_node.is_file() && bundled_cli.is_file() {
        return Ok((bundled_node, bundled_cli));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("Missing source directory.")?;
    let cli = root.join("src/cli.js");
    if cli.is_file() {
        return Ok((PathBuf::from("node.exe"), cli));
    }
    Err("Application files are missing. Extract the full desktop package.".into())
}

fn install(
    repo: &Path,
    agent: &Path,
    block: bool,
    requirements: RequirementChoice,
) -> Result<(), String> {
    let exe = env::current_exe().map_err(|error| error.to_string())?;
    let (node, cli) = engine(&exe)?;
    let mut command = Command::new(node);
    command
        .current_dir(repo)
        .arg(cli)
        .args([
            "install",
            "--mode",
            if block { "block" } else { "warn" },
            "--base",
            "refs/remotes/origin/main",
            "--agy",
        ])
        .arg(agent)
        .arg("--desktop")
        .arg(exe);
    match requirements {
        RequirementChoice::Keep => {}
        RequirementChoice::File(file) => {
            command.arg("--requirements").arg(file);
        }
        RequirementChoice::Clear => {
            command.arg("--no-requirements");
        }
    }
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr)
        .lines()
        .last()
        .unwrap_or("Hook setup failed.")
        .to_owned())
}

fn status_badge(ui: &mut egui::Ui, palette: &Palette, status: &str) {
    match status {
        "Hook enabled" => badge(ui, "Hook enabled", palette.accent, palette.accent_soft),
        "Queued" => badge(ui, "Queued", palette.info, palette.info_soft),
        "Ready" => badge(ui, "Ready", palette.ink_muted, palette.sunken),
        _ => badge(ui, "Needs attention", palette.danger, palette.danger_soft),
    }
}

impl Setup {
    pub fn new(storage: Option<&dyn eframe::Storage>, theme_mode: ThemeMode) -> Self {
        let mut settings: Settings = storage
            .and_then(|storage| eframe::get_value(storage, "settings"))
            .unwrap_or_default();
        if settings.agent.is_empty() {
            settings.agent = find_agent();
        }
        Self {
            settings,
            theme_mode,
            reply_mode: ReplyMode::load(),
            reply_error: None,
            repositories: Vec::new(),
            updates: None,
            status: String::new(),
        }
    }

    fn scan(&mut self, ctx: egui::Context) {
        let root = PathBuf::from(&self.settings.root);
        let (tx, rx) = mpsc::channel();
        self.updates = Some(rx);
        self.repositories.clear();
        self.status = "Looking for Git repositories…".into();
        thread::spawn(move || {
            let _ = tx.send(Update::Scan(discover(&root)));
            ctx.request_repaint();
        });
    }

    fn apply(&mut self, ctx: egui::Context) {
        let agent = PathBuf::from(&self.settings.agent);
        let block = self.settings.block;
        let paths: Vec<_> = self
            .repositories
            .iter_mut()
            .filter(|repo| repo.selected)
            .map(|repo| {
                repo.status = "Queued".into();
                (repo.path.clone(), repo.requirements.clone())
            })
            .collect();
        let (tx, rx) = mpsc::channel();
        self.updates = Some(rx);
        self.status = "Setting up hooks…".into();
        thread::spawn(move || {
            for (path, requirements) in paths {
                let status = install(&path, &agent, block, requirements)
                    .map(|_| "Hook enabled".to_string())
                    .unwrap_or_else(|error| error);
                let _ = tx.send(Update::Repository(path, status));
                ctx.request_repaint();
            }
            let _ = tx.send(Update::Finished);
            ctx.request_repaint();
        });
    }
}

impl eframe::App for Setup {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "settings", &self.settings);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let palette = Palette::for_mode(self.theme_mode);
        if let Some(receiver) = &self.updates {
            while let Ok(update) = receiver.try_recv() {
                match update {
                    Update::Scan(Ok(repos)) => {
                        self.status = if repos.len() == 1 {
                            "1 repository found".into()
                        } else {
                            format!("{} repositories found", repos.len())
                        };
                        self.repositories = repos;
                        self.updates = None;
                        break;
                    }
                    Update::Scan(Err(error)) => {
                        self.status = error;
                        self.updates = None;
                        break;
                    }
                    Update::Repository(path, status) => {
                        if let Some(repo) =
                            self.repositories.iter_mut().find(|repo| repo.path == path)
                        {
                            repo.status = status;
                        }
                    }
                    Update::Finished => {
                        let count = self
                            .repositories
                            .iter()
                            .filter(|repo| repo.selected && repo.status == "Hook enabled")
                            .count();
                        let selected = self
                            .repositories
                            .iter()
                            .filter(|repo| repo.selected)
                            .count();
                        self.status =
                            format!("{count} of {selected} selected repositories configured");
                        self.updates = None;
                        break;
                    }
                }
            }
        }

        let busy = self.updates.is_some();
        let valid_agent = Path::new(&self.settings.agent).is_absolute()
            && Path::new(&self.settings.agent).is_file();
        let selected_count = self.repositories.iter().filter(|repo| repo.selected).count();

        // Clean top header bar with brand mark, policy badge, and theme toggle
        egui::TopBottomPanel::top("setup_header")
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
                        ui.label(
                            RichText::new("Configure push reviews for local Git repositories")
                                .size(11.5)
                                .color(palette.ink_muted),
                        );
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
                        if self.settings.block {
                            badge(ui, "Block mode", palette.warn, palette.warn_soft);
                        } else {
                            badge(ui, "Warn mode", palette.info, palette.info_soft);
                        }
                    });
                });
            });

        // Pinned bottom bar: status + primary action always visible
        egui::TopBottomPanel::bottom("setup_footer")
            .frame(
                egui::Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0_f32, palette.divider))
                    .inner_margin(Margin::symmetric(18, 11)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if busy {
                        ui.spinner();
                    }
                    if !self.status.is_empty() {
                        let color = if self.status.contains("more than 10,000")
                            || self.status.contains("No such")
                        {
                            palette.warn
                        } else {
                            palette.accent
                        };
                        ui.label(RichText::new(&self.status).size(12.5).color(color));
                    } else if !valid_agent {
                        ui.label(
                            RichText::new("Select a valid Antigravity executable in Settings.")
                                .size(12.0)
                                .color(palette.warn),
                        );
                    } else if self.repositories.is_empty() {
                        ui.label(
                            RichText::new("Choose a project folder to discover repositories.")
                                .size(12.0)
                                .color(palette.ink_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!("{selected_count} selected"))
                                .size(12.0)
                                .color(palette.ink_muted),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if selected_count > 0 {
                            format!("Enable hooks ({selected_count})")
                        } else {
                            "Enable selected hooks".into()
                        };
                        if primary_button(
                            ui,
                            &palette,
                            &label,
                            !busy && valid_agent && selected_count > 0,
                        )
                        .clicked()
                        {
                            self.apply(ctx.clone());
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.canvas)
                    .inner_margin(Margin::symmetric(18, 14)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Project folder selection
                        ui.add_enabled_ui(!busy, |ui| {
                            surface_card(ui, &palette, 14, |ui| {
                                section_label(ui, &palette, "PROJECT FOLDER");
                                ui.add_space(4.0);
                                let controls_width = 166.0;
                                let input_width = (ui.available_width() - controls_width).max(160.0);
                                ui.horizontal(|ui| {
                                    let response = ui.add_sized(
                                        [input_width, 28.0],
                                        egui::TextEdit::singleline(&mut self.settings.root)
                                            .hint_text("Path to folder containing Git repositories"),
                                    );
                                    if response.changed() {
                                        self.repositories.clear();
                                    }
                                    let enter_pressed = response.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if ui.button("Browse…").clicked()
                                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                                    {
                                        self.settings.root = path.to_string_lossy().into_owned();
                                        self.scan(ctx.clone());
                                    }
                                    if ui
                                        .add_enabled(
                                            !self.settings.root.trim().is_empty(),
                                            egui::Button::new("Scan"),
                                        )
                                        .clicked()
                                        || (enter_pressed
                                            && !self.settings.root.trim().is_empty())
                                    {
                                        self.scan(ctx.clone());
                                    }
                                });
                            });
                        });

                        ui.add_space(12.0);

                        // Discovered repositories
                        ui.horizontal(|ui| {
                            section_label(ui, &palette, "REPOSITORIES");
                            if !self.repositories.is_empty() {
                                ui.label(
                                    RichText::new(format!("{} found", self.repositories.len()))
                                        .size(11.0)
                                        .color(palette.ink_muted),
                                );
                            }
                        });
                        if self.repositories.is_empty() {
                            sunken_well(ui, &palette, 14, |ui| {
                                ui.label(
                                    RichText::new(
                                        "No repositories listed yet. Enter a folder above and click Scan.",
                                    )
                                    .color(palette.ink_muted),
                                );
                            });
                        } else {
                            ui.add_enabled_ui(!busy, |ui| {
                                for repo in &mut self.repositories {
                                    let name = repo
                                        .path
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned();
                                    let full_path = repo.path.display().to_string();
                                    surface_card(ui, &palette, 12, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.checkbox(
                                                &mut repo.selected,
                                                RichText::new(&name).strong().color(palette.ink),
                                            )
                                            .on_hover_text(&full_path);
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    status_badge(ui, &palette, &repo.status);
                                                },
                                            );
                                        });
                                        if !matches!(
                                            repo.status.as_str(),
                                            "Ready" | "Queued" | "Hook enabled"
                                        ) {
                                            ui.label(
                                                RichText::new(&repo.status)
                                                    .size(11.5)
                                                    .color(palette.danger),
                                            );
                                        }
                                        ui.push_id(&repo.path, |ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                let spec_label = match &repo.requirements {
                                                    RequirementChoice::Keep => {
                                                        "Spec: keep current".to_string()
                                                    }
                                                    RequirementChoice::File(path) => format!(
                                                        "Spec: {}",
                                                        path.strip_prefix(&repo.path)
                                                            .unwrap_or(path)
                                                            .display()
                                                    ),
                                                    RequirementChoice::Clear => {
                                                        "Spec: behavior-only".to_string()
                                                    }
                                                };
                                                badge(
                                                    ui,
                                                    &spec_label,
                                                    palette.ink_secondary,
                                                    palette.sunken,
                                                );
                                                if ui
                                                    .small_button("Choose requirements…")
                                                    .clicked()
                                                    && let Some(path) = rfd::FileDialog::new()
                                                        .set_directory(&repo.path)
                                                        .add_filter("Markdown", &["md"])
                                                        .pick_file()
                                                {
                                                    if path.starts_with(&repo.path) {
                                                        repo.requirements =
                                                            RequirementChoice::File(path);
                                                    } else {
                                                        repo.status = "Choose a Markdown file inside this repository.".into();
                                                    }
                                                }
                                                if ui.small_button("Use no spec").clicked() {
                                                    repo.requirements = RequirementChoice::Clear;
                                                }
                                            });
                                        });
                                    });
                                }
                            });
                        }

                        ui.add_space(12.0);

                        // Clearly labeled Settings card
                        ui.add_enabled_ui(!busy, |ui| {
                            surface_card(ui, &palette, 14, |ui| {
                                section_label(ui, &palette, "SETTINGS");
                                ui.add_space(6.0);

                                // Reply mode
                                ui.label(
                                    RichText::new("Reply mode").strong().color(palette.ink),
                                );
                                let mut reply_mode = self.reply_mode;
                                ui.horizontal_wrapped(|ui| {
                                    ui.selectable_value(
                                        &mut reply_mode,
                                        ReplyMode::Record,
                                        "Record",
                                    );
                                    ui.selectable_value(
                                        &mut reply_mode,
                                        ReplyMode::Hybrid,
                                        "Hybrid",
                                    );
                                    ui.selectable_value(
                                        &mut reply_mode,
                                        ReplyMode::Text,
                                        "Text only",
                                    );
                                });
                                if reply_mode != self.reply_mode {
                                    match reply_mode.save() {
                                        Ok(()) => {
                                            self.reply_mode = reply_mode;
                                            self.reply_error = None;
                                        }
                                        Err(error) => {
                                            self.reply_error = Some(format!(
                                                "Could not save reply mode: {error}"
                                            ));
                                        }
                                    }
                                }
                                let mode_help = match self.reply_mode {
                                    ReplyMode::Record => {
                                        "Opens your microphone automatically when each new question appears. Stop to edit the transcript, or choose Type instead."
                                    }
                                    ReplyMode::Hybrid => {
                                        "Shows the text editor immediately and waits for a click on Record answer before opening the microphone."
                                    }
                                    ReplyMode::Text => {
                                        "Typed answers only. The microphone stays off during reviews."
                                    }
                                };
                                ui.label(
                                    RichText::new(mode_help)
                                        .size(11.5)
                                        .color(palette.ink_muted),
                                );
                                if let Some(error) = &self.reply_error {
                                    ui.label(
                                        RichText::new(error).size(11.5).color(palette.warn),
                                    );
                                }

                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);

                                // Push policy
                                ui.label(
                                    RichText::new("Push policy").strong().color(palette.ink),
                                );
                                ui.checkbox(
                                    &mut self.settings.block,
                                    "Block pushes when review fails",
                                );
                                let policy_help = if self.settings.block {
                                    "Block: stops the push if review finds drift or an answer fails."
                                } else {
                                    "Warn: reports findings and lets you explicitly continue without a pass receipt."
                                };
                                ui.label(
                                    RichText::new(policy_help)
                                        .size(11.5)
                                        .color(palette.ink_muted),
                                );

                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);

                                // Antigravity executable
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Antigravity executable")
                                            .strong()
                                            .color(palette.ink),
                                    );
                                    if valid_agent {
                                        badge(ui, "Found", palette.accent, palette.accent_soft);
                                    } else {
                                        badge(ui, "Missing", palette.danger, palette.danger_soft);
                                    }
                                });
                                let browse_width = 96.0;
                                let agent_width =
                                    (ui.available_width() - browse_width).max(160.0);
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [agent_width, 28.0],
                                        egui::TextEdit::singleline(&mut self.settings.agent)
                                            .hint_text("Absolute path to agy.exe"),
                                    );
                                    if ui.button("Browse…").clicked()
                                        && let Some(path) = rfd::FileDialog::new()
                                            .add_filter("Executable", &["exe"])
                                            .pick_file()
                                    {
                                        self.settings.agent =
                                            path.to_string_lossy().into_owned();
                                    }
                                });
                                ui.label(
                                    RichText::new(
                                        "Antigravity may send selected requirements, diff excerpts, and answers to its model provider.",
                                    )
                                    .size(11.0)
                                    .color(palette.ink_muted),
                                );
                            });
                        });
                    });
            });
    }
}
