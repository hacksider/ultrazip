use eframe::egui::*;

// The same colors drive egui widgets and the custom-painted file manager.
pub struct Palette {
    pub text: Color32,
    pub muted: Color32,
    pub surface: Color32,
    pub panel: Color32,
    pub edge: Color32,
    pub success: Color32,
    pub error: Color32,
    pub folder: Color32,
    pub accent: Color32,
    pub tint: Color32,
}

impl Palette {
    fn new(dark: bool, accent: Color32) -> Self {
        let rgb = Color32::from_rgb;
        if dark {
            let surface = rgb(30, 31, 35);
            Self {
                text: rgb(242, 243, 247),
                muted: rgb(185, 190, 202),
                surface,
                panel: rgb(40, 42, 47),
                edge: rgb(75, 78, 87),
                success: rgb(94, 216, 170),
                error: rgb(255, 139, 151),
                folder: rgb(243, 186, 84),
                accent,
                tint: surface.lerp_to_gamma(accent, 0.16),
            }
        } else {
            Self {
                text: rgb(29, 34, 56),
                muted: rgb(92, 102, 125),
                surface: Color32::WHITE,
                panel: rgb(245, 246, 251),
                edge: rgb(214, 218, 231),
                success: rgb(12, 119, 91),
                error: rgb(182, 48, 79),
                folder: rgb(178, 111, 8),
                accent,
                tint: Color32::WHITE.lerp_to_gamma(accent, 0.1),
            }
        }
    }
}

pub fn colors(ui: &Ui) -> Palette {
    let v = ui.visuals();
    Palette::new(v.dark_mode, v.hyperlink_color)
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color| {
        let rgb = Rgba::from(color);
        0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b() + 0.05
    };
    let a = luminance(a);
    let b = luminance(b);
    a.max(b) / a.min(b)
}

// A desktop accent can be anything from near-white to black. Keep its hue,
// shifting only as far as needed for text on the tinted selection background.
fn readable_accent(dark: bool, base: Color32) -> Color32 {
    let target = if dark { Color32::WHITE } else { Color32::BLACK };
    for step in 0..20 {
        let accent = base.lerp_to_gamma(target, step as f32 / 20.);
        let c = Palette::new(dark, accent);
        if contrast(accent, c.tint) >= 4.5 && contrast(accent, c.panel) >= 4.5 {
            return accent;
        }
    }
    target
}

pub(super) fn apply(ctx: &Context, accent: Option<Color32>) {
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        let base = accent.unwrap_or(Color32::from_rgb(99, 69, 228));
        let c = Palette::new(v.dark_mode, readable_accent(v.dark_mode, base));
        v.override_text_color = Some(c.text);
        v.weak_text_color = Some(c.muted);
        v.hyperlink_color = c.accent;
        v.error_fg_color = c.error;
        v.selection.bg_fill = c.surface.lerp_to_gamma(c.accent, 0.32);
        v.selection.stroke.color = c.accent;
        v.text_cursor.stroke.color = c.accent;
        v.panel_fill = c.panel;
        v.window_fill = c.surface;
        v.window_stroke = Stroke::new(1_f32, c.edge);
        v.extreme_bg_color = c.panel;
        v.widgets.noninteractive.bg_stroke = v.window_stroke;
        v.widgets.noninteractive.fg_stroke.color = c.muted;
        v.widgets.inactive.bg_fill = c.panel;
        v.widgets.inactive.weak_bg_fill = c.surface;
        v.widgets.inactive.bg_stroke = v.window_stroke;
        for widget in [
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            widget.weak_bg_fill = c.tint;
            widget.bg_fill = c.tint;
            widget.bg_stroke = Stroke::new(1_f32, c.accent);
            widget.fg_stroke.color = c.accent;
        }
    });
}

#[cfg(windows)]
pub(super) mod desktop {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use windows::{
        Foundation::TypedEventHandler,
        UI::ViewManagement::{UIColorType, UISettings},
    };

    // winit already delivers light/dark changes. Windows sends separate events
    // for accent changes, including those triggered by a wallpaper rotation.
    pub struct Accent {
        settings: UISettings,
        token: i64,
        changed: Arc<AtomicBool>,
    }

    impl Accent {
        pub fn watch(ctx: &Context) -> Option<Self> {
            let settings = UISettings::new().ok()?;
            let changed = Arc::new(AtomicBool::new(false));
            let flag = changed.clone();
            let repaint = ctx.clone();
            let subscription = settings.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
                flag.store(true, Ordering::Relaxed);
                repaint.request_repaint();
                Ok(())
            }));
            update(ctx, &settings);
            Some(Self {
                settings,
                token: subscription.ok()?,
                changed,
            })
        }

        pub fn refresh(&self, ctx: &Context) {
            if self.changed.swap(false, Ordering::Relaxed) {
                update(ctx, &self.settings);
            }
        }
    }

    fn update(ctx: &Context, settings: &UISettings) {
        if let Ok(color) = settings.GetColorValue(UIColorType::Accent) {
            apply(ctx, Some(Color32::from_rgb(color.R, color.G, color.B)));
        }
    }

    impl Drop for Accent {
        fn drop(&mut self) {
            let _ = self.settings.RemoveColorValuesChanged(self.token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_theme_changes_switch_widgets_and_custom_surfaces_together() {
        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let blue = Color32::from_rgb(0, 120, 212);
        let red = Color32::from_rgb(206, 38, 48);
        for (system_theme, accent) in [
            (None, None),
            (Some(Theme::Dark), Some(blue)),
            (Some(Theme::Dark), Some(red)),
            (Some(Theme::Light), Some(red)),
        ] {
            apply(&ctx, accent);
            let input = RawInput {
                system_theme,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let dark = system_theme == Some(Theme::Dark);
                    let v = ui.visuals();
                    let c = colors(ui);
                    assert_eq!(v.dark_mode, dark);
                    assert_eq!(v.window_fill, c.surface);
                    assert_eq!(v.panel_fill, c.panel);
                    assert_eq!(v.selection.stroke.color, c.accent);
                    assert_eq!(v.text_color(), c.text);
                    assert_eq!(v.weak_text_color(), c.muted);
                    assert_eq!(
                        ui.text_style_height(&TextStyle::Body),
                        ui.text_style_height(&TextStyle::Button)
                    );
                    if let Some(base) = accent {
                        assert_eq!(c.accent, readable_accent(dark, base));
                    }
                });
            });
        }
    }

    #[test]
    fn accent_text_and_primary_button_stay_legible() {
        for dark in [false, true] {
            for base in [
                Color32::BLACK,
                Color32::WHITE,
                Color32::YELLOW,
                Color32::BLUE,
                Color32::from_rgb(0, 120, 212),
                Color32::from_gray(128),
            ] {
                let c = Palette::new(dark, readable_accent(dark, base));
                for bg in [c.surface, c.panel, c.tint] {
                    assert!(contrast(c.accent, bg) >= 4.5);
                    assert!(contrast(c.text, bg) >= 4.5);
                }
                for fg in [c.muted, c.success, c.error] {
                    assert!(contrast(fg, c.surface) >= 4.5);
                }
            }
        }
    }
}
