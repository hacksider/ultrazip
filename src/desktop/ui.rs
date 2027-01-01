use eframe::egui::{self, *};
use egui_phosphor::Variant;

use super::{colors, theme};

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, Variant::Regular);
    let family = FontFamily::Name("semibold".into());
    fonts.families.insert(
        family.clone(),
        fonts.families[&FontFamily::Proportional].clone(),
    );
    #[cfg(windows)]
    {
        let path = std::path::Path::new(r"C:\Windows\Fonts");
        for (file, target) in [
            ("segoeui.ttf", FontFamily::Proportional),
            ("seguisb.ttf", family.clone()),
        ] {
            if let Ok(data) = std::fs::read(path.join(file)) {
                fonts
                    .font_data
                    .insert(file.into(), FontData::from_owned(data).into());
                fonts
                    .families
                    .get_mut(&target)
                    .unwrap()
                    .insert(0, file.into());
            }
        }
        if let Ok(data) = std::fs::read(path.join("msyh.ttc")) {
            fonts
                .font_data
                .insert("cjk".into(), FontData::from_owned(data).into());
            for key in [&FontFamily::Proportional, &family] {
                fonts.families.get_mut(key).unwrap().push("cjk".into());
            }
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(ThemePreference::System);
    ctx.options_mut(|o| o.fallback_theme = Theme::Light);
    theme::apply(ctx, None);
    ctx.all_styles_mut(|s| {
        s.visuals.widgets.inactive.corner_radius = 4.into();
        s.visuals.widgets.hovered.corner_radius = 4.into();
        s.visuals.widgets.active.corner_radius = 4.into();
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(13.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(13.));
        s.spacing.item_spacing = vec2(6., 3.);
        s.spacing.button_padding = vec2(7., 3.);
        s.spacing.scroll = egui::style::ScrollStyle::floating();
    });
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn label(ui: &Ui, p: Pos2, text: impl ToString, font: FontId, color: Color32) {
    ui.painter().text(p, Align2::LEFT_CENTER, text, font, color);
}

pub fn center(ui: &Ui, p: Pos2, text: impl ToString, font: FontId, color: Color32) {
    ui.painter()
        .text(p, Align2::CENTER_CENTER, text, font, color);
}

pub fn symbol(ui: &Ui, p: Pos2, glyph: &str, size: f32, color: Color32) {
    center(ui, p, glyph, FontId::proportional(size), color);
}

pub fn line(ui: &Ui, x: f32, y: f32, w: f32) {
    let c = colors(ui);
    ui.painter().hline(x..=x + w, y, Stroke::new(1_f32, c.edge));
}

pub fn divider(ui: &Ui, x: f32, y: f32, h: f32) {
    let c = colors(ui);
    ui.painter().vline(x, y..=y + h, Stroke::new(1_f32, c.edge));
}

pub fn clipped(ui: &Ui, r: Rect, text: &str, color: Color32) -> Rect {
    ui.painter()
        .with_clip_rect(r)
        .text(
            r.left_center(),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(13.),
            color,
        )
        .intersect(r)
}

#[derive(Clone, Copy)]
pub enum Tone {
    Primary,
    Soft,
    Border,
    Plain,
}

pub fn button(ui: &mut Ui, r: Rect, icon: &str, title: &str, tone: Tone) -> Response {
    let c = colors(ui);
    let response = ui
        .interact(
            r,
            ui.auto_id_with(("btn", r.min.x.to_bits(), r.min.y.to_bits(), title)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), title));
    let hover = response.hovered() || response.has_focus();
    let (bg, fg, stroke) = match tone {
        Tone::Primary => (
            if hover {
                c.accent.lerp_to_gamma(c.text, 0.18)
            } else {
                c.accent
            },
            c.surface,
            Stroke::NONE,
        ),
        Tone::Soft => (
            if hover {
                c.tint.lerp_to_gamma(c.surface, 0.45)
            } else {
                c.tint
            },
            c.accent,
            Stroke::NONE,
        ),
        Tone::Border => (
            if hover { c.panel } else { c.surface },
            c.text,
            Stroke::new(1_f32, if hover { c.accent } else { c.edge }),
        ),
        Tone::Plain => (
            if hover { c.panel } else { Color32::TRANSPARENT },
            if hover { c.accent } else { c.muted },
            Stroke::NONE,
        ),
    };
    ui.painter().rect(r, 4, bg, stroke, StrokeKind::Inside);
    let font = bold(13.);
    let text = ui.painter().layout_no_wrap(title.into(), font, fg);
    let gap = if !icon.is_empty() && !title.is_empty() {
        21.
    } else {
        0.
    };
    let left = r.center().x - (text.size().x + gap) / 2.;
    if !icon.is_empty() {
        symbol(
            ui,
            pos2(
                if title.is_empty() {
                    r.center().x
                } else {
                    left + 8.
                },
                r.center().y,
            ),
            icon,
            17.,
            fg,
        );
    }
    ui.painter().galley(
        pos2(left + gap, r.center().y - text.size().y / 2.),
        text,
        fg,
    );
    response
}

pub fn field(
    ui: &mut Ui,
    id: &str,
    r: Rect,
    value: &mut String,
    hint: &str,
    icon: &str,
    secret: bool,
) -> Response {
    let c = colors(ui);
    let focus = ui.memory(|m| m.has_focus(Id::new(id)));
    ui.painter().rect(
        r,
        4,
        c.surface,
        Stroke::new(1_f32, if focus { c.accent } else { c.edge }),
        StrokeKind::Inside,
    );
    let mut input = r.shrink2(vec2(8., 2.));
    if !icon.is_empty() {
        symbol(ui, pos2(r.left() + 15., r.center().y), icon, 16., c.muted);
        input.min.x += 19.;
    }
    if matches!(id, "password" | "destination") {
        input.max.x -= 24.;
    }
    // Keep the actual file name and suffix visible in a long save path.
    if id == "destination" && !focus && !value.is_empty() {
        let font = FontId::proportional(13.);
        let text = ui
            .painter()
            .layout_no_wrap(value.clone(), font.clone(), c.text);
        if text.size().x > input.width() {
            let clip = Rect::from_min_max(input.min + vec2(16., 0.), input.max);
            ui.painter().with_clip_rect(clip).galley(
                input.right_center() - vec2(text.size().x, text.size().y / 2.),
                text,
                c.text,
            );
            label(ui, input.left_center(), "…", font, c.muted);
            let hit = ui
                .interact(input, Id::new(id), Sense::click())
                .on_hover_cursor(CursorIcon::Text);
            if hit.clicked() {
                hit.request_focus();
            }
            return hit;
        }
    }
    let password = matches!(id, "password" | "confirm-password" | "unlock-password");
    // TextEdit moves the caret on any mouse press. Preserve an existing
    // selection on right-click so Paste can replace the highlighted text.
    let selection = if password && focus && ui.input(|i| i.pointer.secondary_pressed()) {
        TextEdit::load_state(ui.ctx(), Id::new(id))
            .and_then(|state| state.cursor.char_range())
            .filter(|range| !range.is_empty())
    } else {
        None
    };
    let response = ui.place(
        input,
        TextEdit::singleline(value)
            .id(Id::new(id))
            .frame(false)
            .font(FontId::proportional(13.))
            .hint_text(hint)
            .password(secret)
            .margin(0.)
            .vertical_align(Align::Center)
            .desired_width(input.width()),
    );
    if password && response.enabled() {
        if let Some(range) = selection
            && response.hovered()
        {
            set_selection(&response, range);
        }
        response.context_menu(|ui| {
            ui.set_min_width(128.);
            if ui
                .add(Button::new("Paste").shortcut_text("Ctrl+V"))
                .clicked()
            {
                ui.close();
                response.request_focus();
                ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                ui.ctx().request_repaint();
            }
            if ui
                .add_enabled(
                    !value.is_empty(),
                    Button::new("Select all").shortcut_text("Ctrl+A"),
                )
                .clicked()
            {
                ui.close();
                response.request_focus();
                set_selection(
                    &response,
                    text::CCursorRange::two(
                        text::CCursor::new(0),
                        text::CCursor::new(value.chars().count()),
                    ),
                );
            }
        });
    }
    response
}

fn set_selection(response: &Response, range: text::CCursorRange) {
    if let Some(mut state) = TextEdit::load_state(&response.ctx, response.id) {
        state.cursor.set_char_range(Some(range));
        state.store(&response.ctx, response.id);
    }
}

pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, r: Rect, value: &mut T, choices: &[(T, &str)]) {
    let c = colors(ui);
    ui.painter().rect(
        r,
        4,
        c.surface,
        Stroke::new(1_f32, c.edge),
        StrokeKind::Inside,
    );
    let w = (r.width() - 4.) / choices.len() as f32;
    for (i, (option, name)) in choices.iter().enumerate() {
        let b = rect(
            r.left() + 2. + i as f32 * w,
            r.top() + 2.,
            w,
            r.height() - 4.,
        );
        let response = ui
            .interact(b, ui.auto_id_with(("seg", name)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::SelectableLabel,
                ui.is_enabled(),
                *value == *option,
                *name,
            )
        });
        if response.clicked() {
            *value = *option;
        }
        let active = *value == *option;
        if active || response.hovered() {
            ui.painter()
                .rect_filled(b, 3, if active { c.tint } else { c.panel });
        }
        center(
            ui,
            b.center(),
            name,
            bold(13.),
            if active { c.accent } else { c.muted },
        );
    }
}
