//! A drag stays inside our own process until the user releases the button.
//! Use a tracking tooltip so feedback isn't clipped to the eframe window.
use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;

mod tip;
use tip::Tip;

pub(crate) struct Preview {
    member: Option<String>,
    title: String,
    tip: Option<Tip>,
    checking: Option<Receiver<(Pos2, Option<PathBuf>)>>,
    last_check: Option<Instant>,
    target: Option<(Pos2, Option<PathBuf>)>,
    message: String,
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

impl Preview {
    pub(crate) fn status(&self) -> String {
        format!("{}   ·   {}   ·   Esc to cancel", self.title, self.message)
    }

    // Limit Explorer / UI Automation work to one lookup at a time. A slow
    // result at a previous point must never confirm the current location.
    fn feedback(&mut self, point: Pos2, outside: bool) -> (CursorIcon, String) {
        if !outside {
            self.target = None;
            return (
                CursorIcon::Grabbing,
                "Drag to a File Explorer folder".into(),
            );
        }
        if let Some(rx) = &self.checking {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                result => {
                    self.target = result.ok();
                    self.checking = None;
                }
            }
        }
        let fresh = self.target.as_ref().is_some_and(|(at, _)| *at == point);
        let delay = if fresh { 500 } else { 85 };
        if self.checking.is_none()
            && self
                .last_check
                .is_none_or(|start| start.elapsed() >= Duration::from_millis(delay))
        {
            let (tx, rx) = mpsc::channel();
            self.checking = Some(rx);
            self.last_check = Some(Instant::now());
            std::thread::spawn(move || {
                let _ = tx.send((point, shell::folder_at(point)));
            });
        }
        match &self.target {
            Some((_, Some(folder))) if fresh => {
                (CursorIcon::Copy, format!("✓  Drop in {}", label(folder)))
            }
            Some((_, None)) if fresh => (
                CursorIcon::NotAllowed,
                "Can't drop here. Try a folder in Explorer.".into(),
            ),
            _ => (CursorIcon::Grabbing, "Checking folder…".into()),
        }
    }
}

impl App {
    pub(crate) fn begin_drag(&mut self, member: Option<String>) {
        if self.busy() {
            return;
        }
        let title = if self.extracting {
            let item = if let Some(path) = &member {
                label(Path::new(path))
            } else if self.selected.len() == 1 {
                label(Path::new(self.selected.iter().next().unwrap()))
            } else if !self.selected.is_empty() {
                format!("{} selected items", self.selected.len())
            } else if !self.search.is_empty() {
                "visible items".into()
            } else if !self.folder.path.is_empty() {
                "folder contents".into()
            } else {
                "entire archive".into()
            };
            format!("Extract  ·  {item}")
        } else {
            let item = if let [file] = self.sources.as_slice() {
                label(file)
            } else {
                format!("{} items", self.sources.len())
            };
            format!("Compress  ·  {item}")
        };
        // SAFETY: only borrow the handle captured on this UI thread by winit.
        let owner = unsafe { GetCapture() };
        let tip = (!owner.is_invalid())
            .then(|| Tip::new(owner, &title))
            .flatten();
        self.dragging = Some(Preview {
            title,
            member,
            tip,
            checking: None,
            target: None,
            last_check: None,
            message: String::new(),
        });
    }

    pub(crate) fn update_drag(&mut self, ctx: &Context) {
        let Some(mut drag) = self.dragging.take() else {
            return;
        };
        let (cancel, released, held, origin) = ctx.input(|i| {
            (
                i.key_pressed(Key::Escape) || !i.focused,
                i.pointer.primary_released(),
                i.pointer.primary_down(),
                i.viewport().inner_rect.map(|r| r.min),
            )
        });
        if cancel || self.busy() {
            return;
        }
        let Some(origin) = origin else { return };
        let scale = ctx.pixels_per_point();
        let Some(pos) = ctx
            .pointer_interact_pos()
            .or_else(|| shell::cursor().map(|screen| (screen / scale - origin).to_pos2()))
        else {
            return;
        };
        let outside = !ctx.content_rect().contains(pos);
        let point = (origin + pos.to_vec2()) * scale;
        if released {
            if outside {
                // Always recheck the release, even if the preview saw a valid folder.
                drop(drag.tip);
                self.resolve_drop(ctx, point, drag.member);
            }
            return;
        }
        // SAFETY: GetCapture is local to the UI thread. Losing capture can
        // prevent the application from receiving the final button event.
        if !held || (drag.tip.is_some() && unsafe { GetCapture() }.is_invalid()) {
            return;
        }
        let (icon, message) = drag.feedback(point, outside);
        ctx.set_cursor_icon(icon);
        if let Some(tip) = &mut drag.tip {
            tip.show(point, &message, scale);
        }
        drag.message = message;
        self.dragging = Some(drag);
        ctx.request_repaint_after(Duration::from_millis(32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_matches_dragged_group_and_only_confirms_current_point() {
        let mut app = App {
            extracting: true,
            selected: ["A".into(), "B".into()].into(),
            ..Default::default()
        };
        app.begin_drag(None);
        let mut drag = app.dragging.take().unwrap();
        assert!(drag.title.contains("2 selected items"));
        let point = pos2(10., 20.);
        let other = pos2(30., 40.);
        let (tx, rx) = mpsc::channel();
        drag.checking = Some(rx);
        drag.last_check = Some(Instant::now());
        tx.send((point, Some("Downloads".into()))).unwrap();
        let (icon, message) = drag.feedback(point, true);
        assert_eq!(icon, CursorIcon::Copy);
        assert!(message.contains("Downloads"));
        assert_eq!(drag.feedback(other, true).0, CursorIcon::Grabbing);
        drag.target = Some((other, None));
        assert_eq!(drag.feedback(other, true).0, CursorIcon::NotAllowed);
        app.begin_drag(Some("Photos/extra.jpg".into()));
        assert!(app.dragging.as_ref().unwrap().title.ends_with("extra.jpg"));
    }
}
