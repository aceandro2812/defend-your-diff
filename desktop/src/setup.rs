use crate::{ACCENT, heading, preferences::ReplyMode};
use eframe::egui::{self, RichText};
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

impl Setup {
    pub fn new(storage: Option<&dyn eframe::Storage>) -> Self {
        let mut settings: Settings = storage
            .and_then(|storage| eframe::get_value(storage, "settings"))
            .unwrap_or_default();
        if settings.agent.is_empty() {
            settings.agent = find_agent();
        }
        Self {
            settings,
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
        if let Some(receiver) = &self.updates {
            while let Ok(update) = receiver.try_recv() {
                match update {
                    Update::Scan(Ok(repos)) => {
                        self.status = format!("{} repositories found", repos.len());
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
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(10.0);
            heading(ui, "Defend Your Diff");
            ui.label("Set up a review before you push.");
            ui.add_space(8.0);
            let busy = self.updates.is_some();
            ui.add_enabled_ui(!busy, |ui| {
                ui.label(RichText::new("Project folder").strong());
                ui.horizontal(|ui| {
                    if ui.add_sized([320.0, 25.0], egui::TextEdit::singleline(&mut self.settings.root)).changed() {
                        self.repositories.clear();
                    }
                    if ui.button("Browse…").clicked() && let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.settings.root = path.to_string_lossy().into_owned();
                        self.scan(ctx.clone());
                    }
                    if ui.add_enabled(!self.settings.root.trim().is_empty(), egui::Button::new("Scan")).clicked() {
                        self.scan(ctx.clone());
                    }
                });
                ui.label(RichText::new("Antigravity executable").strong());
                ui.horizontal(|ui| {
                    ui.add_sized([410.0, 25.0], egui::TextEdit::singleline(&mut self.settings.agent));
                    if ui.button("Browse…").clicked() && let Some(path) = rfd::FileDialog::new().add_filter("Executable", &["exe"]).pick_file() {
                        self.settings.agent = path.to_string_lossy().into_owned();
                    }
                });
                ui.label(RichText::new("Reply mode").strong());
                let mut reply_mode = self.reply_mode;
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut reply_mode, ReplyMode::Record, "Record");
                    ui.selectable_value(&mut reply_mode, ReplyMode::Hybrid, "Hybrid");
                    ui.selectable_value(&mut reply_mode, ReplyMode::Text, "Text only");
                });
                if reply_mode != self.reply_mode {
                    match reply_mode.save() {
                        Ok(()) => {
                            self.reply_mode = reply_mode;
                            self.reply_error = None;
                        }
                        Err(error) => self.reply_error = Some(format!("Could not save reply mode: {error}")),
                    }
                }
                ui.label(match self.reply_mode {
                    ReplyMode::Record => "Starts the microphone when a new question appears.",
                    ReplyMode::Hybrid => "Type an answer or start recording when ready.",
                    ReplyMode::Text => "Type your answers with the microphone off.",
                });
                if let Some(error) = &self.reply_error {
                    ui.label(RichText::new(error).color(egui::Color32::LIGHT_YELLOW));
                }
                ui.checkbox(&mut self.settings.block, "Block pushes when review fails");
                ui.label("Antigravity may send selected requirements, diff excerpts, and answers to its model provider.");
            });
            ui.separator();
            if busy { ui.spinner(); }
            ui.label(RichText::new(&self.status).color(ACCENT));
            let valid_agent = Path::new(&self.settings.agent).is_absolute() && Path::new(&self.settings.agent).is_file();
            let any = self.repositories.iter().any(|repo| repo.selected);
            if ui.add_enabled(!busy && valid_agent && any, egui::Button::new("Enable selected hooks")).clicked() {
                self.apply(ctx.clone());
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    for repo in &mut self.repositories {
                        let name = repo.path.file_name().unwrap_or_default().to_string_lossy();
                        ui.checkbox(&mut repo.selected, name).on_hover_text(repo.path.display().to_string());
                        ui.label(RichText::new(&repo.status).small());
                        ui.push_id(&repo.path, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Choose requirements…").clicked()
                                    && let Some(path) = rfd::FileDialog::new().set_directory(&repo.path)
                                        .add_filter("Markdown", &["md"]).pick_file()
                                {
                                    if path.starts_with(&repo.path) {
                                        repo.requirements = RequirementChoice::File(path);
                                    } else {
                                        repo.status = "Choose a Markdown file inside this repository.".into();
                                    }
                                }
                                if ui.button("Use no spec").clicked() {
                                    repo.requirements = RequirementChoice::Clear;
                                }
                                match &repo.requirements {
                                    RequirementChoice::Keep => {}
                                    RequirementChoice::File(path) => {
                                        ui.label(path.strip_prefix(&repo.path).unwrap_or(path).display().to_string());
                                    }
                                    RequirementChoice::Clear => { ui.label("Behavior-only review"); }
                                }
                            });
                        });
                        ui.separator();
                    }
                });
            });
        });
    }
}
