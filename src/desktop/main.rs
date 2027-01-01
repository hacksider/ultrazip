#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod authenticator;
#[cfg(windows)]
mod defaults;
mod drag;
#[cfg(windows)]
mod drive;
mod extraction;
mod folder;
#[path = "../icon.rs"]
mod icon;
mod launcher;
mod marquee;
mod password;
mod theme;
mod ui;
mod workspace;

use eframe::egui::{self, *};
use egui_phosphor::regular as glyph;
use password::Protection;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};
use theme::colors;
use ui::*;
use ultrazip::{Action, Device, Entry, Format, Job, Level, MIB, Progress, Report};
use zeroize::{Zeroize, Zeroizing};

const DEFAULT_SIZE: Vec2 = vec2(820., 488.);
const MIN_SIZE: Vec2 = vec2(704., 400.);

fn main() -> eframe::Result {
    let icon = IconData {
        rgba: icon::pixels(),
        width: icon::SIZE as _,
        height: icon::SIZE as _,
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(DEFAULT_SIZE)
            .with_min_inner_size(MIN_SIZE)
            .with_icon(Arc::new(icon)),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "UltraZip",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

enum Completed {
    Archive(Report, Vec<PathBuf>),
    #[cfg(windows)]
    Mounted(drive::Drive, Vec<Entry>),
}

#[cfg(test)]
impl Completed {
    fn report(self) -> Report {
        match self {
            Self::Archive(report, _) => report,
            #[cfg(windows)]
            Self::Mounted(..) => panic!("Expected an archive operation"),
        }
    }
}

struct Running {
    action: Action,
    read_password: Zeroizing<String>,
    start: Instant,
    progress: Arc<Progress>,
    result: Receiver<anyhow::Result<Completed>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Split {
    #[default]
    Off,
    Preset(&'static str),
    Custom,
}

impl Split {
    fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Preset(size) => size,
            Self::Custom => "Custom",
        }
    }
}

#[derive(Default)]
struct App {
    #[cfg(windows)]
    drive: Option<drive::Drive>,
    #[cfg(windows)]
    need_winfsp: bool,
    #[cfg(windows)]
    accent: Option<theme::desktop::Accent>,
    #[cfg(windows)]
    resolving_drop: Option<drag::Pending>,
    #[cfg(windows)]
    dragging: Option<drag::Preview>,
    #[cfg(windows)]
    preferences: Option<defaults::Settings>,
    extracting: bool,
    sources: Vec<PathBuf>,
    archive: Option<PathBuf>,
    contents: Vec<Entry>,
    folder: folder::Folder,
    selected: std::collections::HashSet<String>,
    loaded: bool,
    search: String,
    level: Level,
    solid: bool,
    split: Split,
    custom_size: String,
    opened_solid: bool,
    device: Device,
    format: Option<Format>,
    destination: String,
    password: Zeroizing<String>,
    // Never bind an accepted password to an editable or revealable field.
    session_password: Zeroizing<String>,
    unlock: Option<password::Prompt>,
    protection: Option<Protection>,
    confirmation: Option<Zeroizing<String>>,
    auth: authenticator::Settings,
    mismatch: bool,
    visible: bool,
    status: String,
    error: bool,
    running: Option<Running>,
    completed: Option<PathBuf>,
    extracted_items: Vec<PathBuf>,
    logo: Option<TextureHandle>,
    gpu: Option<String>,
    gpu_rx: Option<Receiver<Option<String>>>,
    close_after_cancel: bool,
    extract_when_listed: bool,
}

fn human(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if n < 1024. || unit == "TiB" {
            return if unit == "B" {
                format!("{bytes} B")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.;
    }
    unreachable!()
}

fn action_name(action: Action) -> &'static str {
    match action {
        Action::Create => "Creating archive",
        Action::List => "Reading contents",
        Action::Mount => "Mounting drive",
        Action::Test => "Verifying archive",
        Action::Extract => "Extracting files",
    }
}

impl App {
    fn new(ctx: &Context) -> Self {
        ui::setup(ctx);
        let pixels = ColorImage::from_rgba_unmultiplied([icon::SIZE; 2], &icon::pixels());
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(ultrazip::cuda_device());
            repaint.request_repaint();
        });
        let mut app = Self {
            #[cfg(windows)]
            accent: theme::desktop::Accent::watch(ctx),
            logo: Some(ctx.load_texture("ultrazip", pixels, TextureOptions::LINEAR)),
            gpu_rx: Some(rx),
            ..Default::default()
        };
        app.launch(ctx, std::env::args_os().skip(1));
        app
    }

    fn format(&self) -> Format {
        self.format.unwrap_or(Format::Zip)
    }

    fn reset_status(&mut self) {
        #[cfg(windows)]
        {
            self.need_winfsp = false;
        }
        self.status.clear();
        self.error = false;
        self.completed = None;
        self.extracted_items.clear();
    }

    fn fail(&mut self, message: impl ToString) {
        self.status = message.to_string();
        self.error = true;
        self.completed = None;
        self.extracted_items.clear();
    }

    fn switch(&mut self, extracting: bool) {
        if self.extracting == extracting {
            return;
        }
        self.reset_status();
        #[cfg(windows)]
        if self.drive.is_some() {
            self.eject(false);
        }
        self.extracting = extracting;
        self.password.zeroize();
        self.session_password.zeroize();
        self.visible = false;
        self.destination.clear();
        self.search.clear();
        if extracting {
            if let Some(path) = &self.archive {
                self.destination = extraction::suggest(path);
            }
        } else {
            self.suggest_output();
        }
    }

    fn suggest_output(&mut self) {
        if let Some(output) = ultrazip::explorer::suggested_archive(&self.sources, self.format()) {
            self.destination = output.display().to_string();
        }
    }

    fn change_format(&mut self, new: Format) {
        let old = self.format();
        if old == new {
            return;
        }
        self.reset_status();
        if self.auth.enabled && new != Format::Betlog {
            self.fail("Turn off Authenticator before switching to a different format.");
            return;
        }
        if !new.supports_password() && !self.password.is_empty() {
            self.fail("Clear the password first to switch to a format without encryption.");
            return;
        }
        self.format = Some(new);
        self.solid = false;
        self.split = Split::Off;
        if !new.lz4() && new != Format::Betlog {
            self.device = Device::Auto;
        }
        let suffix = format!(".{}", old.suffix());
        if self.destination.to_ascii_lowercase().ends_with(&suffix) {
            self.destination
                .truncate(self.destination.len() - suffix.len());
            self.destination.push('.');
            self.destination.push_str(new.suffix());
        } else if self.destination.is_empty() {
            self.suggest_output();
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        self.reset_status();
        // Preserve Explorer's selection order without scanning every earlier path.
        let mut known: std::collections::HashSet<_> = self.sources.iter().collect();
        let added: Vec<_> = paths.iter().filter(|p| known.insert(*p)).cloned().collect();
        self.sources.extend(added);
        if self.destination.is_empty() {
            self.suggest_output();
        }
    }

    fn load(&mut self, ctx: &Context, path: PathBuf) {
        self.open_archive(ctx, path, Action::List);
    }

    fn open_archive(&mut self, ctx: &Context, path: PathBuf, action: Action) {
        #[cfg(windows)]
        {
            self.drive = None;
        }
        self.extract_when_listed = false;
        self.unlock = None;
        self.switch(true);
        self.password.zeroize();
        self.session_password.zeroize();
        self.visible = false;
        self.clear_listing();
        self.destination = extraction::suggest(&path);
        self.auth.required = ultrazip::auth::required(&path);
        self.protection = self.auth.required.map(|_| Protection::Names);
        self.opened_solid = ultrazip::is_solid_betlog(&path);
        self.archive = Some(path);
        self.start(ctx, action);
    }

    fn drop_paths(&mut self, ctx: &Context, paths: Vec<PathBuf>) {
        if paths.len() == 1
            && paths[0].is_file()
            && (self.extracting
                || (self.sources.is_empty() && Format::from_path(&paths[0]).is_ok()))
        {
            self.load(ctx, paths[0].clone());
        } else if self.extracting {
            self.fail("Drop one archive here, or switch to Create to add multiple files.");
        } else {
            self.add(paths);
        }
    }

    fn pick(&mut self, ctx: &Context) {
        if self.extracting {
            if let Some(path) = rfd::FileDialog::new().set_title("Open archive").pick_file() {
                self.load(ctx, path);
            }
        } else if let Some(paths) = rfd::FileDialog::new().set_title("Add files").pick_files() {
            self.add(paths);
        }
    }

    fn browse(&mut self) {
        let path = Path::new(&self.destination);
        let mut dialog = rfd::FileDialog::new();
        if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
        let selected = if self.extracting {
            if path.is_dir() {
                dialog = dialog.set_directory(path);
            }
            dialog
                .set_title("Choose where to extract the files")
                .pick_folder()
        } else {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("Archive.{}", self.format().suffix()));
            dialog
                .set_title("Save archive as")
                .set_file_name(name)
                .save_file()
        };
        if let Some(path) = selected {
            self.reset_status();
            self.destination = path.display().to_string();
            if !self.extracting && Format::from_path(&path).is_err() {
                self.destination.push('.');
                self.destination.push_str(self.format().suffix());
            }
        }
    }

    fn start(&mut self, ctx: &Context, action: Action) {
        if self.running.is_some() || self.unlock.is_some() {
            return;
        }
        self.reset_status();
        let inputs = if action == Action::Create {
            self.sources.clone()
        } else {
            self.archive.iter().cloned().collect()
        };
        if inputs.is_empty() {
            self.fail(if self.extracting {
                "Choose an archive first."
            } else {
                "Add files or a folder first."
            });
            return;
        }
        let output = if matches!(action, Action::Create | Action::Extract) {
            if self.destination.is_empty() {
                self.fail("Choose an output location.");
                return;
            }
            let path = PathBuf::from(&self.destination);
            if action == Action::Create && Format::from_path(&path).ok() != Some(self.format()) {
                self.fail(format!(
                    "The archive name must end in .{}",
                    self.format().suffix()
                ));
                return;
            }
            Some(path)
        } else {
            None
        };
        let mut job = Job::new(action, inputs, output);
        if action == Action::Create && self.format() == Format::Rar && self.split != Split::Off {
            let size = match self.split {
                Split::Custom => &self.custom_size,
                preset => preset.label(),
            };
            match ultrazip::parse_volume_size(size) {
                Ok(bytes) => job.volume_size = Some(bytes),
                Err(message) => {
                    self.fail(message);
                    return;
                }
            }
        }
        let protected = if action == Action::Create {
            self.auth.enabled
        } else {
            self.auth.required.is_some()
        };
        if action == Action::Create && protected && self.password.is_empty() {
            self.fail("Enter the archive password first, then confirm your authenticator code.");
            return;
        }
        if action == Action::Create && !self.password.is_empty() && self.confirmation.is_none() {
            self.visible = false;
            self.mismatch = false;
            self.confirmation = Some(Zeroizing::default());
            ctx.memory_mut(|m| m.request_focus(Id::new("confirm-password")));
            return;
        }
        job.level = self.level;
        if action == Action::Create {
            job.solid = self.solid;
            job.device = self.device;
        } else {
            if action != Action::List
                && !self.opened_solid
                && self
                    .archive
                    .as_deref()
                    .and_then(|p| Format::from_path(p).ok())
                    == Some(Format::Betlog)
            {
                job.device = self.device;
            }
            if action == Action::Extract {
                let Some(paths) = self.extraction_paths() else {
                    self.fail("No matching items to extract.");
                    return;
                };
                job.include = paths;
            }
            let needs_password = match &self.protection {
                Some(Protection::Names) => true,
                Some(Protection::Contents(_)) if !self.loaded || action == Action::List => true,
                _ => self
                    .contents
                    .iter()
                    .any(|entry| entry.encrypted && job.selected(&entry.name)),
            };
            if self.password.is_empty()
                && self.session_password.is_empty()
                && (protected || needs_password)
            {
                self.ask_password(ctx, action, false);
                return;
            }
        }
        job.password = if action == Action::Create {
            self.password.clone()
        } else if self.password.is_empty() {
            self.session_password.clone()
        } else {
            std::mem::take(&mut self.password)
        };
        self.visible = false;
        if protected {
            self.challenge(ctx, job);
        } else {
            self.submit(ctx, job);
        }
    }

    fn submit(&mut self, ctx: &Context, mut job: Job) {
        let action = job.action;
        if action == Action::List
            && let Some(Protection::Contents(member)) = &self.protection
        {
            // A test returns the same directory as a list, but actually reads
            // the encrypted member. Keep the pending UI action as Open.
            job.action = Action::Test;
            job.include.insert(member.clone());
        }
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let progress = job.progress.clone();
        self.running = Some(Running {
            action,
            read_password: if action == Action::Create {
                Zeroizing::default()
            } else {
                job.password.clone()
            },
            start: Instant::now(),
            progress,
            result: rx,
        });
        let scope = self.folder.path.clone();
        std::thread::spawn(move || {
            let result = match action {
                #[cfg(windows)]
                Action::Mount => drive::Drive::mount(&job)
                    .map(|(host, entries)| Completed::Mounted(host, entries)),
                Action::Extract => extraction::run(job, &scope)
                    .map(|(report, items)| Completed::Archive(report, items)),
                _ => job
                    .run()
                    .map(|report| Completed::Archive(report, Vec::new())),
            };
            let _ = tx.send(result);
            repaint.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &Context) {
        #[cfg(windows)]
        if let Some(drive) = &self.drive {
            if drive.idle() && !self.busy() {
                self.eject(true);
            } else {
                ctx.request_repaint_after(Duration::from_secs(5));
            }
        }
        if let Some(rx) = &self.gpu_rx
            && let Ok(gpu) = rx.try_recv()
        {
            self.gpu = gpu;
            self.gpu_rx = None;
        }
        let Some(running) = &self.running else {
            return;
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            running.progress.cancel();
            self.close_after_cancel = true;
        }
        let action = running.action;
        let result = match running.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(60));
                return;
            }
            Err(_) => Err(anyhow::anyhow!("The archive engine stopped unexpectedly.")),
        };
        let finished = self.running.take().unwrap();
        let password = finished.read_password;
        let supplied_password = !password.is_empty();
        let quick_extract = std::mem::take(&mut self.extract_when_listed);
        let requested = if quick_extract {
            Action::Extract
        } else {
            action
        };
        if self.close_after_cancel {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        match result {
            Err(e) => {
                #[cfg(windows)]
                {
                    self.need_winfsp = e.is::<drive::MissingRuntime>();
                }
                if action == Action::List {
                    self.clear_listing();
                }
                if action != Action::Create
                    && !self.close_after_cancel
                    && ultrazip::is_password_error(&e)
                {
                    if matches!(action, Action::List | Action::Mount) {
                        self.protection.get_or_insert(Protection::Names);
                    }
                    self.ask_password(ctx, requested, supplied_password);
                } else {
                    self.fail(format!("{e:#}"));
                }
            }
            #[cfg(windows)]
            Ok(Completed::Mounted(drive, entries)) => {
                if finished.progress.cancelled() || self.close_after_cancel {
                    self.status = "Mount cancelled.".into();
                    return;
                }
                if entries.iter().any(|e| e.encrypted) {
                    self.session_password = password;
                }
                self.update_listing(entries);
                self.status = format!(
                    "{}: mounted read-only  ·  Eject or close UltraZip to unmount",
                    drive.letter
                );
                self.completed = Some(drive.root());
                self.drive = Some(drive);
                if !cfg!(test) {
                    self.show_output();
                }
                ctx.request_repaint_after(Duration::from_secs(5));
            }
            Ok(Completed::Archive(report, items)) => {
                if action == Action::List
                    && !supplied_password
                    && !self.close_after_cancel
                    && let Some(entry) = report
                        .entries
                        .iter()
                        .filter(|entry| entry.encrypted && !entry.directory)
                        .min_by_key(|entry| entry.size.unwrap_or(u64::MAX))
                {
                    // ZIP and archives with public headers can list names without
                    // a password. Do not publish them in the UI until unlocked.
                    self.protection = Some(Protection::Contents(entry.name.clone()));
                    self.clear_listing();
                    self.ask_password(ctx, requested, false);
                    return;
                }
                if supplied_password
                    && (self.protection.is_some() || report.entries.iter().any(|e| e.encrypted))
                {
                    self.session_password = password;
                }
                let secs = report.elapsed.as_secs_f64();
                let speed = report.plain_bytes as f64 / MIB as f64 / secs;
                let stats = format!(
                    "{secs:.2} s  ·  {speed:.1} MiB/s  ·  {}",
                    if report.cuda { "CPU + CUDA" } else { "CPU" }
                );
                self.status = match action {
                    Action::Mount => unreachable!(),
                    Action::Create if !report.volumes.is_empty() => {
                        let count = report.volumes.len();
                        let unit = if count == 1 { "part" } else { "parts" };
                        format!(
                            "Created {count} {unit}  ·  {}  ·  {stats}",
                            human(report.archive_bytes)
                        )
                    }
                    Action::Create => {
                        format!("Created {}  ·  {stats}", human(report.archive_bytes))
                    }
                    Action::Extract => {
                        format!("Extracted {}  ·  {stats}", human(report.plain_bytes))
                    }
                    Action::Test => format!("Verification passed  ·  {stats}"),
                    Action::List => format!(
                        "Opened {} archive  ·  {}",
                        report.format.suffix().to_uppercase(),
                        human(report.archive_bytes)
                    ),
                };
                if action != Action::Create {
                    self.update_listing(report.entries);
                }
                if let Some(path) = report.output {
                    self.completed = if action == Action::Create {
                        path.parent().map(Path::to_owned)
                    } else {
                        Some(path)
                    };
                    self.password.zeroize();
                }
                if action == Action::Extract {
                    self.extracted_items = items;
                    if !cfg!(test) && !self.close_after_cancel {
                        self.show_output();
                    }
                }
                if quick_extract && action == Action::List && !self.close_after_cancel {
                    self.start(ctx, Action::Extract);
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        if let Some(accent) = &self.accent {
            accent.refresh(ctx);
        }
        self.poll(ctx);
        #[cfg(windows)]
        self.poll_drop(ctx);
        if !self.busy() {
            let paths: Vec<_> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|d| d.path.clone())
                    .collect()
            });
            if !paths.is_empty() {
                self.receive_drop(ctx, paths, drag::pointer(ctx));
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
                self.switch(true);
                self.pick(ctx);
            }
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let mut workspace = ui.new_child(UiBuilder::new().max_rect(full));
                if self.busy() {
                    workspace.disable();
                }
                self.workspace(&mut workspace, full);
                self.footer(ui, full);
            });
        self.confirm_password(ctx);
        self.password_dialog(ctx);
        self.auth_dialog(ctx);
        #[cfg(windows)]
        self.settings_dialog(ctx);
        for id in [
            "password",
            "unlock-password",
            "confirm-password",
            "auth-code",
            "auth-recovery",
        ] {
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, Id::new(id)) {
                state.clear_undoer();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_format_preserves_encryption_intent() {
        let mut app = App {
            destination: "sample.zip".into(),
            ..App::default()
        };
        app.password.push_str("test");
        app.change_format(Format::TarGz);
        assert!(app.error);
        assert_eq!(app.destination, "sample.zip");
        assert_eq!(app.password.as_str(), "test");
        app.change_format(Format::Rar);
        assert!(!app.error);
        assert_eq!(app.destination, "sample.rar");
        app.switch(true);
        assert!(app.password.is_empty());
    }

    #[test]
    fn encrypted_creation_requires_a_matching_confirmation() {
        let ctx = Context::default();
        ui::setup(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file.txt");
        std::fs::write(&file, "data").unwrap();
        let mut app = App::default();
        app.add(vec![file]);
        app.password.push_str("example");
        app.start(&ctx, Action::Create);
        assert!(app.running.is_none() && app.confirmation.is_some());
        let enter = || RawInput {
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(RawInput::default(), |ctx| app.confirm_password(ctx));
        for text in ["mismatch", "example"] {
            let confirmation = app.confirmation.as_mut().unwrap();
            confirmation.clear();
            confirmation.push_str(text);
            ctx.memory_mut(|m| m.request_focus(Id::new("confirm-password")));
            let _ = ctx.run(enter(), |ctx| app.confirm_password(ctx));
            if text == "mismatch" {
                assert!(app.running.is_none() && app.mismatch);
            }
        }
        let report = app
            .running
            .unwrap()
            .result
            .recv_timeout(Duration::from_secs(15))
            .unwrap()
            .unwrap()
            .report();
        assert!(report.output.unwrap().is_file());
    }
}
