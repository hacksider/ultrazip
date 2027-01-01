use eframe::egui::Pos2;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

pub(super) struct Tip {
    window: HWND,
    tool: TTTOOLINFOW,
    text: Vec<u16>,
    message: String,
}

fn short(text: &str) -> String {
    if text.chars().count() > 46 {
        let end = text.char_indices().rev().nth(11).unwrap().0;
        format!(
            "{}…{}",
            text.chars().take(32).collect::<String>(),
            &text[end..]
        )
    } else {
        text.into()
    }
}

impl Tip {
    pub(super) fn new(owner: HWND, title: &str) -> Option<Self> {
        // SAFETY: create and destroy the non-activating popup on the UI
        // thread. The control copies its title during the synchronous call.
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            })
            .ok()
            .ok()?;
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                TOOLTIPS_CLASSW,
                PCWSTR::null(),
                WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_NOANIMATE | TTS_NOFADE),
                0,
                0,
                0,
                0,
                Some(owner),
                None,
                None,
                None,
            )
            .ok()?;
            let title = HSTRING::from(short(title));
            SendMessageW(
                window,
                TTM_SETTITLEW,
                None,
                Some(LPARAM(title.as_ptr() as isize)),
            );
            Some(Self {
                window,
                tool: TTTOOLINFOW {
                    // The bundled Windows controls also run without a v6
                    // manifest. v5 rejects the trailing reserved pointer.
                    cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
                    uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
                    hwnd: owner,
                    uId: 1,
                    ..Default::default()
                },
                text: vec![],
                message: String::new(),
            })
        }
    }

    pub(super) fn show(&mut self, pos: Pos2, message: &str, scale: f32) {
        let first = self.text.is_empty();
        // SAFETY: all pointer-bearing messages are synchronous. Keep the text
        // allocation alive until the next update or window destruction.
        unsafe {
            if self.message != message {
                let mut text: Vec<_> = short(message).encode_utf16().chain([0]).collect();
                self.tool.lpszText = PWSTR(text.as_mut_ptr());
                let tool = LPARAM(&self.tool as *const _ as isize);
                if first {
                    if SendMessageW(self.window, TTM_ADDTOOLW, None, Some(tool)).0 == 0 {
                        return;
                    }
                    SendMessageW(self.window, TTM_TRACKACTIVATE, Some(WPARAM(1)), Some(tool));
                } else {
                    SendMessageW(self.window, TTM_UPDATETIPTEXTW, None, Some(tool));
                }
                self.text = text;
                self.message = message.to_owned();
            }
            let mut rect = RECT::default();
            let _ = GetWindowRect(self.window, &mut rect);
            let point = POINT {
                x: pos.x.round() as i32,
                y: pos.y.round() as i32,
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let gap = (20. * scale).round() as i32;
            let mut x = point.x + gap;
            let mut y = point.y + gap;
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                if x + width > info.rcMonitor.right {
                    x = point.x - width - gap;
                }
                if y + height > info.rcMonitor.bottom {
                    y = point.y - height - gap;
                }
            }
            let packed = (x as u16 as u32) | ((y as u16 as u32) << 16);
            SendMessageW(
                self.window,
                TTM_TRACKPOSITION,
                None,
                Some(LPARAM(packed as isize)),
            );
        }
    }
}

impl Drop for Tip {
    fn drop(&mut self) {
        // SAFETY: this tooltip belongs to the calling UI thread.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

#[test]
fn tooltip_tracks_outside_owner_without_taking_focus() {
    use windows::{Win32::UI::Input::KeyboardAndMouse::GetActiveWindow, core::w};
    // SAFETY: the test owns both windows on this thread. The owner stays hidden.
    unsafe {
        let owner = CreateWindowExW(
            WS_EX_NOACTIVATE,
            w!("STATIC"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let active = GetActiveWindow();
        let mut tip = Tip::new(owner, "Extract  ·  two.txt").unwrap();
        let window = tip.window;
        for (x, message) in [(40., "Checking folder…"), (180., "✓  Drop in Documents")] {
            tip.show(Pos2::new(x, 60.), message, 1.);
            let mut rect = RECT::default();
            GetWindowRect(window, &mut rect).unwrap();
            assert!(IsWindowVisible(window).as_bool());
            assert!(
                rect.left >= x as i32 && rect.top > 60 && rect.right > rect.left,
                "{rect:?}"
            );
            assert_eq!(GetActiveWindow(), active);
        }
        drop(tip);
        assert!(!IsWindow(Some(window)).as_bool());
        DestroyWindow(owner).unwrap();
    }
}
