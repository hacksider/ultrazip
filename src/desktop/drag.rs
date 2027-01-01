use super::*;
use ultrazip::explorer::{available_archive, suggested_archive_in};

#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
pub(super) use preview::Preview;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FolderTarget {
    Destination,
    Run,
}

#[cfg(windows)]
pub(super) struct Pending {
    folder: Receiver<Option<PathBuf>>,
    member: Option<String>,
}

#[cfg(all(test, windows))]
#[test]
fn dragging_out_respects_the_row_and_keeps_clicks_separate() {
    use std::fs;
    let ctx = Context::default();
    ui::setup(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let files = ["one", "two"].map(|name| dir.path().join(name));
    for file in &files {
        fs::write(file, b"test").unwrap();
    }
    let mut app = App::default();
    app.add(files.to_vec());
    let full = Rect::from_min_size(Pos2::ZERO, MIN_SIZE);
    let drag = |app: &mut App, start: Pos2, cancel: bool| {
        let end = pos2(-30000., -30000.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let escape = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for (step, events) in [
            vec![],
            vec![Event::PointerMoved(start), button(start, true)],
            vec![Event::PointerMoved(end)],
            if cancel { vec![escape] } else { vec![] },
            vec![button(end, false)],
        ]
        .into_iter()
        .enumerate()
        {
            let mut input = RawInput {
                screen_rect: Some(full),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .inner_rect = Some(full);
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default()
                    .frame(Frame::NONE)
                    .show(ctx, |ui| app.workspace(ui, full));
            });
            if step == 2 {
                let status = app.dragging.as_ref().unwrap().status();
                assert!(status.contains(if app.extracting {
                    "Extract"
                } else {
                    "Compress"
                }));
            }
        }
        assert!(app.dragging.is_none());
        assert!(app.running.is_none());
        app.resolving_drop.take()
    };
    let action = workspace::action_rect(full).center();
    assert!(drag(&mut app, action, false).unwrap().member.is_none());
    assert!(
        drag(&mut app, pos2(130., 82.), false)
            .unwrap()
            .member
            .is_none()
    );
    let archive = dir.path().join("sample.zip");
    let mut create = Job::new(Action::Create, files.to_vec(), Some(archive.clone()));
    create.password.push_str("test pass");
    create.run().unwrap();
    app.switch(true);
    app.archive = Some(archive);
    app.session_password.push_str("test pass");
    app.update_listing(
        ["one", "two"]
            .map(|name| Entry {
                name: name.into(),
                directory: false,
                encrypted: true,
                size: Some(4),
            })
            .into(),
    );
    app.selected.insert("one".into());
    assert!(drag(&mut app, action, false).unwrap().member.is_none());
    assert!(
        drag(&mut app, pos2(120., 121.), false)
            .unwrap()
            .member
            .is_none()
    );
    assert!(drag(&mut app, pos2(120., 145.), true).is_none());
    let mut pending = drag(&mut app, pos2(120., 145.), false).unwrap();
    assert_eq!(pending.member.as_deref(), Some("two"));
    assert!(app.selected.contains("one"));
    // Substitute the test folder for the offscreen release.
    let (tx, rx) = mpsc::channel();
    tx.send(Some(dir.path().to_owned())).unwrap();
    pending.folder = rx;
    app.resolving_drop = Some(pending);
    app.poll_drop(&ctx);
    app.running
        .unwrap()
        .result
        .recv_timeout(Duration::from_secs(15))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(dir.path().join("sample/two")).unwrap(), b"test");
    assert!(!dir.path().join("sample/one").exists());
}

pub(super) fn pointer(ctx: &Context) -> Option<Pos2> {
    // OLE captures the mouse while a file is being dragged over our window.
    #[cfg(windows)]
    if let Some(origin) = ctx.input(|i| i.viewport().inner_rect.map(|r| r.min))
        && let Some(screen) = shell::cursor()
    {
        return Some((screen / ctx.pixels_per_point() - origin).to_pos2());
    }
    ctx.pointer_latest_pos()
}

impl App {
    // The list still accepts source directories in Create. In Extract a
    // directory is unambiguously a destination anywhere in the window.
    pub(super) fn folder_target(&self, full: Rect, pointer: Option<Pos2>) -> Option<FolderTarget> {
        if pointer.is_some_and(|p| workspace::action_rect(full).contains(p)) {
            Some(FolderTarget::Run)
        } else if self.extracting
            || pointer.is_some_and(|p| workspace::output_row(full).contains(p))
        {
            Some(FolderTarget::Destination)
        } else {
            None
        }
    }

    pub(super) fn receive_drop(
        &mut self,
        ctx: &Context,
        paths: Vec<PathBuf>,
        pointer: Option<Pos2>,
    ) {
        if let [folder] = paths.as_slice()
            && folder.is_dir()
            && let Some(target) = self.folder_target(ctx.content_rect(), pointer)
        {
            if self.set_folder(folder) && target == FolderTarget::Run {
                self.start_output(ctx);
            }
        } else {
            self.drop_paths(ctx, paths);
        }
    }

    fn start_output(&mut self, ctx: &Context) {
        self.start(
            ctx,
            if self.extracting {
                Action::Extract
            } else {
                Action::Create
            },
        );
    }

    pub(super) fn set_folder(&mut self, folder: &Path) -> bool {
        if !folder.is_dir() || folder.to_str().is_none() {
            self.fail("Choose an existing destination folder with a valid Unicode name.");
            return false;
        }
        let path = if self.extracting {
            let Some(name) = self.archive.as_deref().and_then(Path::file_name) else {
                self.fail("Open an archive before dropping a destination folder.");
                return false;
            };
            ultrazip::extracted_path(&folder.join(name))
        } else if self.sources.is_empty() {
            self.fail("Add files before dropping a destination folder.");
            return false;
        } else if let Some(name) = Path::new(&self.destination)
            .file_name()
            .and_then(|s| s.to_str())
        {
            // Keep a custom Save as name, including compound extensions.
            let suffix = self.format().suffix();
            if name.to_ascii_lowercase().ends_with(&format!(".{suffix}")) {
                let (stem, ext) = name.split_at(name.len() - suffix.len() - 1);
                available_archive(folder, stem, &ext[1..])
            } else {
                folder.join(name)
            }
        } else {
            suggested_archive_in(&self.sources, self.format(), folder).unwrap()
        };
        self.reset_status();
        self.destination = path.display().to_string();
        true
    }

    #[cfg(windows)]
    pub(super) fn drag_output(&mut self, response: Response, action: Action) -> Response {
        if self.busy()
            || (self.extracting && !self.loaded)
            || (!self.extracting && self.sources.is_empty())
        {
            return response;
        }
        let response =
            response
                .interact(Sense::drag())
                .on_hover_text(if action == Action::Create {
                    "Click to create here, or drag to a File Explorer folder to compress there"
                } else {
                    "Click to extract here, or drag to a File Explorer folder to extract there"
                });
        if response.drag_started_by(PointerButton::Primary) {
            self.begin_drag(None);
        }
        response
    }

    #[cfg(windows)]
    pub(super) fn resolve_drop(&mut self, ctx: &Context, point: Pos2, member: Option<String>) {
        if self.busy() {
            return;
        }
        let (tx, folder) = mpsc::channel();
        self.reset_status();
        self.resolving_drop = Some(Pending { folder, member });
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(shell::folder_at(point));
            repaint.request_repaint();
        });
    }

    #[cfg(windows)]
    pub(super) fn poll_drop(&mut self, ctx: &Context) {
        let Some(pending) = self.resolving_drop.take() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        let result = pending.folder.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            self.resolving_drop = Some(pending);
            return;
        }
        if let Ok(Some(folder)) = result {
            if self.set_folder(&folder) {
                if let Some(member) = pending.member {
                    self.selected.clear();
                    self.selected.insert(member);
                }
                self.start_output(ctx);
            }
        } else {
            self.fail("Drop onto a folder or an empty area inside a File Explorer folder.");
        }
    }
}
