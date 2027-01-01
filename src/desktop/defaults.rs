use super::*;
use windows::{
    Win32::{
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, w},
};

const DEFAULT_APPS: &str = "ms-settings:defaultapps";
const ULTRAZIP: &str = "ms-settings:defaultapps?registeredAppUser=UltraZip";

fn matches_value(key: PCWSTR, name: PCWSTR, expected: &str) -> bool {
    let mut data = vec![0u16; expected.encode_utf16().count() + 1];
    let mut bytes = (data.len() * 2) as u32;
    // SAFETY: key and name are static wide literals or null for the default
    // value. The buffer is writable for the supplied byte count.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    status.is_ok()
        && String::from_utf16_lossy(&data)
            .trim_end_matches('\0')
            .eq_ignore_ascii_case(expected)
}

fn registered(exe: &Path) -> bool {
    // A portable copy can be running alongside an installed copy.
    matches_value(
        w!(r"Software\RegisteredApplications"),
        w!("UltraZip"),
        r"Software\Hacksider\UltraZip\Capabilities",
    ) && matches_value(
        w!(r"Software\Classes\UltraZip.zip\shell\open\command"),
        PCWSTR::null(),
        &format!("\"{}\" \"%1\"", exe.display()),
    )
}

fn shell_open(uri: &str) -> bool {
    let uri = HSTRING::from(uri);
    // SAFETY: both strings live through the call. No handles are retained.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &uri,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    }
}

fn launch(installed: bool, mut open: impl FnMut(&str) -> bool) -> bool {
    (installed && open(ULTRAZIP)) || open(DEFAULT_APPS)
}

pub(super) struct Settings {
    installed: bool,
    exe: Option<PathBuf>,
    failed: bool,
    copied: bool,
}

impl Settings {
    pub(super) fn new() -> Self {
        let exe = std::env::current_exe().ok();
        Self {
            installed: exe.as_deref().is_some_and(registered),
            exe,
            failed: false,
            copied: false,
        }
    }
}

impl App {
    pub(super) fn settings_dialog(&mut self, ctx: &Context) {
        let Some(settings) = &mut self.preferences else {
            return;
        };
        let mut close = false;
        let modal = Modal::new(Id::new("settings"))
            .frame(Frame::window(&ctx.style()).inner_margin(16).corner_radius(6))
            .show(ctx, |ui| {
                ui.set_width(380.);
                ui.label(RichText::new("Settings").font(bold(16.)));
                ui.add_space(8.);
                ui.label(RichText::new("Default app for compressed files").font(bold(14.)));
                if settings.installed {
                    ui.label("Choose UltraZip in Windows for each file type you want it to open, such as .zip, .rar, .7z or .tar.");
                    ui.label("If Windows opens the full Default apps list, search for UltraZip.");
                } else {
                    ui.label("Search for a file type such as .zip, .rar or .7z in Windows Default apps. Browse to ultrazip-desktop.exe and confirm your choice.");
                    if let Some(path) = &settings.exe {
                        ui.add_space(4.);
                        let (row, _) = ui.allocate_exact_size(vec2(380., 28.), Sense::hover());
                        if button(ui, rect(row.left(), row.top(), 144., 28.), glyph::COPY,
                            if settings.copied { "Path copied" } else { "Copy app path" }, Tone::Border)
                            .on_hover_text(path.display().to_string()).clicked() {
                            ctx.copy_text(path.display().to_string());
                            settings.copied = true;
                        }
                    }
                }
                if settings.failed {
                    ui.colored_label(colors(ui).error, "Couldn’t open Windows Settings. Go to Apps → Default apps in Windows Settings.");
                }
                ui.add_space(10.);
                let (row, _) = ui.allocate_exact_size(vec2(380., 30.), Sense::hover());
                close = button(ui, rect(row.left(), row.top(), 128., 30.), "", "Close", Tone::Border).clicked();
                if button(ui, rect(row.left() + 140., row.top(), 240., 30.), glyph::WINDOWS_LOGO,
                    "Choose defaults in Windows", Tone::Primary).clicked() {
                    settings.failed = !launch(settings.installed, shell_open);
                }
            });
        if close || modal.should_close() {
            self.preferences = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_installed_copy_and_fall_back_to_default_apps() {
        for (installed, accepted, expected) in [
            (true, Some(ULTRAZIP), vec![ULTRAZIP]),
            (true, Some(DEFAULT_APPS), vec![ULTRAZIP, DEFAULT_APPS]),
            (false, Some(DEFAULT_APPS), vec![DEFAULT_APPS]),
            (true, None, vec![ULTRAZIP, DEFAULT_APPS]),
        ] {
            let mut calls = Vec::new();
            let success = launch(installed, |uri| {
                calls.push(uri.to_owned());
                Some(uri) == accepted
            });
            assert_eq!(calls, expected);
            assert_eq!(success, accepted.is_some());
        }
    }
}
