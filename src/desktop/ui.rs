use eframe::egui::{self, *};
use egui_phosphor::Variant;

pub const INK: Color32 = Color32::from_rgb(29, 34, 56);
pub const SOFT: Color32 = Color32::from_rgb(100, 110, 134);
pub const PURPLE: Color32 = Color32::from_rgb(99, 69, 228);
pub const LILAC: Color32 = Color32::from_rgb(239, 236, 255);
pub const EDGE: Color32 = Color32::from_rgb(221, 224, 235);
pub const BG: Color32 = Color32::from_rgb(245, 246, 251);
pub const WHITE: Color32 = Color32::WHITE;
pub const GREEN: Color32 = Color32::from_rgb(18, 132, 103);
pub const RED: Color32 = Color32::from_rgb(182, 48, 79);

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
    ctx.set_visuals(Visuals::light());
    ctx.style_mut(|s| {
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = Color32::from_rgb(199, 192, 255);
        s.visuals.selection.stroke.color = PURPLE;
        s.visuals.window_fill = WHITE;
        s.visuals.window_stroke = Stroke::new(1_f32, EDGE);
        s.visuals.widgets.hovered.weak_bg_fill = LILAC;
        s.visuals.widgets.inactive.weak_bg_fill = WHITE;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, EDGE);
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, PURPLE);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, EDGE);
        s.visuals.widgets.noninteractive.fg_stroke.color = SOFT;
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
    ui.painter().hline(x..=x + w, y, Stroke::new(1_f32, EDGE));
}

pub fn divider(ui: &Ui, x: f32, y: f32, h: f32) {
    ui.painter().vline(x, y..=y + h, Stroke::new(1_f32, EDGE));
}

pub fn clipped(ui: &Ui, r: Rect, text: &str, color: Color32) {
    ui.painter().with_clip_rect(r).text(
        r.left_center(),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.),
        color,
    );
}

#[derive(Clone, Copy)]
pub enum Tone {
    Primary,
    Soft,
    Border,
    Plain,
}

pub fn button(ui: &mut Ui, r: Rect, icon: &str, title: &str, tone: Tone) -> Response {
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
                Color32::from_rgb(77, 52, 198)
            } else {
                PURPLE
            },
            WHITE,
            Stroke::NONE,
        ),
        Tone::Soft => (
            if hover {
                Color32::from_rgb(224, 218, 255)
            } else {
                LILAC
            },
            PURPLE,
            Stroke::NONE,
        ),
        Tone::Border => (
            if hover { BG } else { WHITE },
            INK,
            Stroke::new(1_f32, if hover { PURPLE } else { EDGE }),
        ),
        Tone::Plain => (
            if hover { BG } else { Color32::TRANSPARENT },
            if hover { PURPLE } else { SOFT },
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
    let focus = ui.memory(|m| m.has_focus(Id::new(id)));
    ui.painter().rect(
        r,
        4,
        WHITE,
        Stroke::new(1_f32, if focus { PURPLE } else { EDGE }),
        StrokeKind::Inside,
    );
    let mut input = r.shrink2(vec2(8., 2.));
    if !icon.is_empty() {
        symbol(ui, pos2(r.left() + 15., r.center().y), icon, 16., SOFT);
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
            .layout_no_wrap(value.clone(), font.clone(), INK);
        if text.size().x > input.width() {
            let clip = Rect::from_min_max(input.min + vec2(16., 0.), input.max);
            ui.painter().with_clip_rect(clip).galley(
                input.right_center() - vec2(text.size().x, text.size().y / 2.),
                text,
                INK,
            );
            label(ui, input.left_center(), "…", font, SOFT);
            let hit = ui
                .interact(input, Id::new(id), Sense::click())
                .on_hover_cursor(CursorIcon::Text);
            if hit.clicked() {
                hit.request_focus();
            }
            return hit;
        }
    }
    ui.place(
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
    )
}

pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, r: Rect, value: &mut T, choices: &[(T, &str)]) {
    ui.painter()
        .rect(r, 4, WHITE, Stroke::new(1_f32, EDGE), StrokeKind::Inside);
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
                .rect_filled(b, 3, if active { LILAC } else { BG });
        }
        center(
            ui,
            b.center(),
            name,
            bold(13.),
            if active { PURPLE } else { SOFT },
        );
    }
}
