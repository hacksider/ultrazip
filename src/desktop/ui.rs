use eframe::egui::{self, *};
use egui_phosphor::{Variant, regular as glyph};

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
        s.visuals.widgets.inactive.corner_radius = 8.into();
        s.visuals.widgets.hovered.corner_radius = 8.into();
        s.visuals.widgets.active.corner_radius = 8.into();
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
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

pub fn panel(ui: &Ui, r: Rect) {
    ui.painter()
        .rect_filled(r.translate(vec2(0., 2.)), 16, Color32::from_black_alpha(5));
    ui.painter()
        .rect(r, 16, WHITE, Stroke::new(1_f32, EDGE), StrokeKind::Inside);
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
    ui.painter().rect(r, 9, bg, stroke, StrokeKind::Inside);
    let font = bold(if r.height() >= 44. { 16. } else { 14. });
    let text = ui.painter().layout_no_wrap(title.into(), font, fg);
    let gap = if !icon.is_empty() && !title.is_empty() {
        26.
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
                    left + 9.
                },
                r.center().y,
            ),
            icon,
            19.,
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
        9,
        WHITE,
        Stroke::new(1_f32, if focus { PURPLE } else { EDGE }),
        StrokeKind::Inside,
    );
    let mut input = r.shrink2(vec2(12., 2.));
    if !icon.is_empty() {
        symbol(ui, pos2(r.left() + 20., r.center().y), icon, 18., SOFT);
        input.min.x += 24.;
    }
    if matches!(id, "password" | "destination") {
        input.max.x -= 30.;
    }
    // Keep the actual file name and suffix visible in a long save path.
    if id == "destination" && !focus && !value.is_empty() {
        let font = FontId::proportional(14.5);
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
            .font(FontId::proportional(14.5))
            .hint_text(hint)
            .password(secret)
            .margin(0.)
            .vertical_align(Align::Center)
            .desired_width(input.width()),
    )
}

pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, r: Rect, value: &mut T, choices: &[(T, &str)]) {
    ui.painter().rect_filled(r, 9, BG);
    let w = (r.width() - 6.) / choices.len() as f32;
    for (i, (option, name)) in choices.iter().enumerate() {
        let b = rect(
            r.left() + 3. + i as f32 * w,
            r.top() + 3.,
            w,
            r.height() - 6.,
        );
        let response = ui
            .interact(b, ui.auto_id_with(("seg", name)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            *value = *option;
        }
        let active = *value == *option;
        if active || response.hovered() {
            ui.painter().rect(
                b,
                7,
                WHITE,
                Stroke::new(1_f32, if active { EDGE } else { BG }),
                StrokeKind::Inside,
            );
        }
        center(
            ui,
            b.center(),
            name,
            bold(13.5),
            if active { PURPLE } else { SOFT },
        );
    }
}

// Draw the empty-state illustration directly at the current display scale.
pub fn folder_art(ui: &Ui, c: Pos2, opening: bool) {
    let p = ui.painter();
    let point = |x, y| c + vec2(x, y);
    let poly = |pts: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(
            pts.iter().map(|&(x, y)| point(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    p.circle_filled(c, 71., Color32::from_rgb(239, 236, 255));
    p.add(epaint::EllipseShape::filled(
        point(0., 48.),
        vec2(64., 6.),
        Color32::from_rgb(220, 214, 249),
    ));
    let back = Color32::from_rgb(91, 65, 206);
    p.rect_filled(
        Rect::from_two_pos(point(-55., -25.), point(55., 45.)),
        9,
        back,
    );
    p.rect_filled(
        Rect::from_two_pos(point(-55., -36.), point(-8., -10.)),
        8,
        back,
    );
    poly(
        &[(-21., -36.), (-11., -36.), (6., -21.), (-21., -21.)],
        back,
    );
    poly(
        &[(-34., -30.), (28., -50.), (43., 8.), (-14., 20.)],
        Color32::from_rgb(188, 177, 255),
    );
    p.rect(
        Rect::from_two_pos(point(-29., -46.), point(32., 24.)),
        6,
        WHITE,
        Stroke::new(1_f32, EDGE),
        StrokeKind::Inside,
    );
    for i in 0..3 {
        let y = -35. + i as f32 * 8.;
        p.line_segment(
            [point(-18., y), point(if i == 2 { 4. } else { 20. }, y)],
            Stroke::new(3.5_f32, Color32::from_rgb(211, 207, 247)),
        );
    }
    let front = Color32::from_rgb(124, 98, 247);
    poly(
        &[
            (-58., -8.),
            (58., -8.),
            (53., 41.),
            (47., 46.),
            (-47., 46.),
            (-53., 41.),
        ],
        front,
    );
    p.rect_filled(
        Rect::from_two_pos(point(-58., -12.), point(58., 6.)),
        6,
        front,
    );
    symbol(
        ui,
        point(0., 17.),
        if opening {
            glyph::DOWNLOAD_SIMPLE
        } else {
            glyph::UPLOAD_SIMPLE
        },
        32.,
        WHITE,
    );
    for (x, y, size, color) in [
        (-74., -26., 7., PURPLE),
        (65., -40., 9., Color32::from_rgb(245, 166, 55)),
        (78., 13., 5., PURPLE),
    ] {
        for (dx, dy) in [(0., size), (size, 0.)] {
            p.line_segment(
                [point(x - dx, y - dy), point(x + dx, y + dy)],
                Stroke::new(2.6_f32, color),
            );
        }
    }
    p.circle_filled(point(-69., 24.), 3., Color32::from_rgb(244, 172, 68));
    p.circle_filled(point(42., -59.), 3., Color32::from_rgb(162, 149, 246));
}
