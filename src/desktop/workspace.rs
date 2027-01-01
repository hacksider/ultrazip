use super::*;
use drag::FolderTarget;

const TOOLBAR: f32 = 44.;
const STATUS: f32 = 32.;
pub(super) const ROW: f32 = 24.;

pub(super) fn output_row(full: Rect) -> Rect {
    rect(0., full.bottom() - STATUS - 44., full.width(), 44.)
}

pub(super) fn action_rect(full: Rect) -> Rect {
    rect(full.right() - 164., output_row(full).top() + 5., 152., 30.)
}

fn betlog_file(title: &str, icon: &str) -> bool {
    icon != glyph::FOLDER
        && Path::new(title)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("betlog"))
}

impl App {
    fn draw_logo(&self, ui: &Ui, area: Rect) {
        if let Some(logo) = &self.logo {
            ui.painter()
                .image(logo.id(), area, rect(0., 0., 1., 1.), Color32::WHITE);
        }
    }

    pub(super) fn confirm_password(&mut self, ctx: &Context) {
        let Some(confirmation) = &mut self.confirmation else {
            return;
        };
        let mut submit = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("confirm-create"))
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(16)
                    .corner_radius(6),
            )
            .show(ctx, |ui| {
                ui.set_width(344.);
                ui.label(RichText::new("Confirm password").font(bold(16.)));
                ui.add_space(6.);
                ui.label(
                    if matches!(
                        self.format,
                        Some(Format::Rar | Format::Seven | Format::Betlog)
                    ) {
                        "This will encrypt both file names and contents."
                    } else {
                        "ZIP encrypts file contents. Names remain visible."
                    },
                );
                ui.add_space(8.);
                let (area, _) = ui.allocate_exact_size(vec2(344., 30.), Sense::hover());
                let edit = field(
                    ui,
                    "confirm-password",
                    area,
                    confirmation,
                    "Repeat password",
                    glyph::LOCK_KEY,
                    true,
                );
                if edit.changed() {
                    self.mismatch = false;
                }
                if self.mismatch {
                    ui.colored_label(colors(ui).error, "Passwords do not match.");
                }
                ui.add_space(8.);
                let (buttons, _) = ui.allocate_exact_size(vec2(344., 30.), Sense::hover());
                cancel = button(
                    ui,
                    rect(buttons.left(), buttons.top(), 116., 30.),
                    "",
                    "Cancel",
                    Tone::Border,
                )
                .clicked();
                submit = button(
                    ui,
                    rect(buttons.left() + 128., buttons.top(), 216., 30.),
                    glyph::LOCK,
                    "Create encrypted",
                    Tone::Primary,
                )
                .clicked()
                    || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            });
        if cancel || modal.should_close() {
            self.confirmation = None;
        } else if submit {
            if *confirmation == self.password {
                self.start(ctx, Action::Create);
                self.confirmation = None;
            } else {
                self.mismatch = true;
                ctx.memory_mut(|m| m.request_focus(Id::new("confirm-password")));
            }
        }
    }

    pub(super) fn workspace(&mut self, ui: &mut Ui, full: Rect) {
        let palette = colors(ui);
        let ctx = ui.ctx().clone();
        self.toolbar(ui, &ctx, full.width());
        let betlog = if self.extracting {
            self.archive
                .as_deref()
                .and_then(|p| Format::from_path(p).ok())
                == Some(Format::Betlog)
        } else {
            self.format() == Format::Betlog
        };
        // Keep the commands and output path fixed while the list takes all extra space.
        let settings_height = if !self.extracting && (betlog || self.format() == Format::Rar) {
            118.
        } else {
            82.
        };
        let options = rect(
            0.,
            full.bottom() - STATUS - settings_height,
            full.width(),
            settings_height,
        );
        let body = rect(0., TOOLBAR, full.width(), options.top() - TOOLBAR);
        ui.painter().rect_filled(body, 0, palette.surface);
        line(ui, 0., body.top(), body.width());
        let hover = !self.busy() && ui.input(|i| !i.raw.hovered_files.is_empty());
        let folder_hover = hover
            && ui.input(|i| match &i.raw.hovered_files[..] {
                [file] => file.path.as_deref().is_some_and(Path::is_dir),
                _ => false,
            });
        let target = folder_hover
            .then(|| self.folder_target(full, drag::pointer(&ctx)))
            .flatten();
        let empty = if self.extracting {
            self.archive.is_none()
        } else {
            self.sources.is_empty()
        };
        if empty || (hover && target.is_none()) {
            self.drop_area(ui, &ctx, body, hover);
        } else if self.extracting {
            self.archive_panel(ui, &ctx, body);
        } else {
            self.file_list(ui, body);
        }
        line(ui, 0., options.top(), full.width());
        self.settings(ui, &ctx, options, betlog);
        #[cfg(windows)]
        self.update_drag(&ctx);
        if folder_hover {
            // Windows does not send ordinary pointer moves during an OLE drag.
            ctx.request_repaint_after(Duration::from_millis(40));
            let area = if target == Some(FolderTarget::Run) {
                action_rect(full)
            } else {
                let row = output_row(full);
                Rect::from_min_max(row.min + vec2(4., 6.), row.max - vec2(172., 10.))
            };
            ui.painter().rect_filled(area, 4, palette.tint);
            ui.painter().rect_stroke(
                area,
                4,
                Stroke::new(1_f32, palette.accent),
                StrokeKind::Inside,
            );
            let message = match target {
                Some(FolderTarget::Run) if self.extracting => "Release to extract",
                Some(FolderTarget::Run) => "Release to create",
                Some(FolderTarget::Destination) => "Release to set destination folder",
                None => "Drop here to set the destination folder",
            };
            center(ui, area.center(), message, bold(13.), palette.accent);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, ctx: &Context, width: f32) {
        let palette = colors(ui);
        ui.painter()
            .rect_filled(rect(0., 0., width, TOOLBAR), 0, palette.surface);
        self.draw_logo(ui, rect(9., 8., 28., 28.));
        for (i, (icon, title)) in [
            (glyph::FILE_PLUS, "Create"),
            (glyph::FOLDER_OPEN, "Extract"),
        ]
        .iter()
        .enumerate()
        {
            let active = self.extracting == (i == 1);
            let area = rect(44. + i as f32 * 88., 7., 86., 30.);
            if button(
                ui,
                area,
                icon,
                title,
                if active { Tone::Soft } else { Tone::Plain },
            )
            .clicked()
            {
                self.switch(i == 1);
            }
        }
        divider(ui, 228., 10., 24.);
        let mut x = 238.;
        let mut tool = |ui: &mut Ui, w, icon: &str, title: &str| {
            let response = button(ui, rect(x, 7., w, 30.), icon, title, Tone::Plain);
            x += w + 2.;
            response
        };
        if self.extracting {
            if tool(ui, 122., glyph::FOLDER_OPEN, "Open archive")
                .on_hover_text("Open archive (Ctrl+O)")
                .clicked()
            {
                self.pick(ctx);
            }
            if self.archive.is_some() {
                if tool(ui, 66., glyph::SHIELD_CHECK, "Test").clicked() {
                    self.start(ctx, Action::Test);
                }
                if tool(ui, 32., glyph::ARROWS_CLOCKWISE, "")
                    .on_hover_text("Read contents again")
                    .clicked()
                {
                    self.start(ctx, Action::List);
                }
                if !self.selected.is_empty() && tool(ui, 88., glyph::X, "Deselect").clicked() {
                    self.selected.clear();
                }
            }
        } else {
            if tool(ui, 92., glyph::PLUS, "Add files").clicked() {
                self.pick(ctx);
            }
            if tool(ui, 103., glyph::FOLDER_PLUS, "Add folder").clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.add(vec![path]);
            }
        }
        let can_clear = if self.extracting {
            self.archive.is_some()
        } else {
            !self.sources.is_empty()
        };
        if can_clear && tool(ui, 70., glyph::TRASH, "Clear").clicked() {
            self.reset_status();
            self.destination.clear();
            self.password.zeroize();
            self.visible = false;
            if self.extracting {
                #[cfg(windows)]
                {
                    self.drive = None;
                }
                self.archive = None;
                self.session_password.zeroize();
                self.protection = None;
                self.auth.required = None;
                self.opened_solid = false;
                self.clear_listing();
            } else {
                self.sources.clear();
            }
        }
        let description = if self.extracting && !self.selected.is_empty() {
            format!("{} selected", self.selected.len())
        } else if self.extracting && self.loaded {
            format!(
                "{} entries  ·  {}",
                self.folder.len(),
                human(self.folder.bytes)
            )
        } else if self.extracting {
            String::new()
        } else if self.sources.len() == 1 {
            "1 item".into()
        } else {
            format!("{} items", self.sources.len())
        };
        #[cfg(windows)]
        if button(
            ui,
            rect(width - 40., 7., 32., 30.),
            glyph::GEAR,
            "",
            Tone::Plain,
        )
        .on_hover_text("Settings · Default app for compressed files")
        .clicked()
        {
            self.preferences = Some(defaults::Settings::new());
        }
        let right = if cfg!(windows) { 46. } else { 12. };
        let count = rect(x, 0., width - x - right, TOOLBAR);
        let compact = count.width() < 82.;
        if compact {
            ui.interact(count, Id::new("item-count"), Sense::hover())
                .on_hover_text(&description);
        }
        ui.painter().with_clip_rect(count).text(
            count.right_center(),
            Align2::RIGHT_CENTER,
            if compact {
                description.split_whitespace().next().unwrap_or_default()
            } else {
                &description
            },
            FontId::proportional(13.),
            palette.muted,
        );
    }

    fn drop_area(&mut self, ui: &mut Ui, ctx: &Context, r: Rect, hover: bool) {
        let palette = colors(ui);
        let hit = ui
            .interact(r, Id::new("drop"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if hover {
            ui.painter().rect(
                r.shrink(4.),
                4,
                palette.tint,
                Stroke::new(1_f32, palette.accent),
                StrokeKind::Inside,
            );
        }
        let c = r.center();
        let title = if hover {
            if self.extracting {
                "Release to open"
            } else {
                "Release to add"
            }
        } else if self.extracting {
            "Drop an archive here"
        } else {
            "Drop files or folders here"
        };
        symbol(
            ui,
            c - vec2(0., 20.),
            if self.extracting {
                glyph::FILE_ZIP
            } else {
                glyph::FOLDER_PLUS
            },
            36.,
            palette.accent,
        );
        center(ui, c + vec2(0., 12.), title, bold(15.), palette.text);
        if !hover {
            center(
                ui,
                c + vec2(0., 33.),
                "or click to browse",
                FontId::proportional(13.),
                if hit.hovered() {
                    palette.accent
                } else {
                    palette.muted
                },
            );
        }
        if hit.clicked() {
            self.pick(ctx);
        }
    }

    fn table_header(&self, ui: &Ui, r: Rect, split: f32) -> Rect {
        let palette = colors(ui);
        let head = rect(r.left(), r.top(), r.width(), 26.);
        ui.painter().rect_filled(head, 0, palette.panel);
        line(ui, head.left(), head.top(), head.width());
        line(ui, head.left(), head.bottom(), head.width());
        divider(ui, split, head.top() + 5., 16.);
        label(
            ui,
            head.left_center() + vec2(if self.extracting { 56. } else { 34. }, 0.),
            "Name",
            bold(13.),
            palette.text,
        );
        if self.extracting {
            ui.painter().text(
                head.right_center() - vec2(20., 0.),
                Align2::RIGHT_CENTER,
                "Size",
                bold(13.),
                palette.text,
            );
        } else {
            label(
                ui,
                pos2(split + 10., head.center().y),
                "Folder",
                bold(13.),
                palette.text,
            );
        }
        Rect::from_min_max(head.left_bottom() + vec2(0., 1.), r.max)
    }

    fn file_list(&mut self, ui: &mut Ui, r: Rect) {
        let palette = colors(ui);
        let split = (r.width() * 0.45).round();
        let list = self.table_header(ui, r, split);
        let mut remove = None;
        #[cfg(windows)]
        let mut dragging = false;
        let mut rows = ui.new_child(UiBuilder::new().id_salt("sources").max_rect(list));
        rows.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().show_rows(&mut rows, ROW, self.sources.len(), |ui, range| {
            for i in range {
                let (row, response) =
                    ui.allocate_exact_size(vec2(list.width() - 10., ROW), Sense::hover());
                let path = &self.sources[i];
                let icon = if path.is_dir() {
                    glyph::FOLDER
                } else {
                    glyph::FILE_TEXT
                };
                if response.hovered() {
                    ui.painter().rect_filled(row, 0, palette.panel);
                }
                #[cfg(windows)]
                if response
                    .interact(Sense::click_and_drag())
                    .drag_started_by(PointerButton::Primary)
                {
                    dragging = true;
                }
                let mut tooltip = path.display().to_string();
                if cfg!(windows) {
                    tooltip
                        .push_str("\nDrag to a File Explorer folder to compress all listed items");
                }
                response.on_hover_text(tooltip);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.name_cell(ui, rect(10., row.top(), split - 18., ROW), icon, &name);
                clipped(
                    ui,
                    rect(split + 10., row.top(), row.right() - split - 42., ROW),
                    &path.parent().unwrap_or(path).display().to_string(),
                    palette.muted,
                );
                if button(
                    ui,
                    rect(row.right() - 26., row.top(), 24., ROW),
                    glyph::X,
                    "",
                    Tone::Plain,
                )
                .on_hover_text("Remove")
                .clicked()
                {
                    remove = Some(i);
                }
            }
        });
        #[cfg(windows)]
        if dragging {
            self.begin_drag(None);
        }
        if let Some(i) = remove {
            self.reset_status();
            self.sources.remove(i);
            if self.sources.is_empty() {
                self.destination.clear();
            }
        }
    }

    fn name_cell(&self, ui: &Ui, r: Rect, icon: &str, title: &str) -> Rect {
        let palette = colors(ui);
        let center = r.left_center() + vec2(9., 0.);
        if betlog_file(title, icon) {
            self.draw_logo(ui, Rect::from_center_size(center, Vec2::splat(18.)));
            if icon == glyph::LOCK_KEY {
                let badge = center + vec2(6., 4.);
                ui.painter().circle_filled(badge, 6., palette.surface);
                symbol(ui, badge, glyph::LOCK_KEY, 11., palette.accent);
            }
        } else {
            let color = if icon == glyph::FOLDER {
                palette.folder
            } else if icon == glyph::LOCK_KEY {
                palette.accent
            } else {
                palette.muted
            };
            symbol(ui, center, icon, 17., color);
        }
        clipped(
            ui,
            Rect::from_min_max(r.min + vec2(24., 0.), r.max),
            title,
            palette.text,
        )
    }

    fn archive_panel(&mut self, ui: &mut Ui, ctx: &Context, r: Rect) {
        let palette = colors(ui);
        let shortcuts = ui.is_enabled()
            && !self.busy()
            && !Popup::is_any_open(ctx)
            && !ui.memory(|m| {
                ["search", "password", "destination"]
                    .iter()
                    .any(|id| m.has_focus(Id::new(id)))
            });
        if !self.folder.path.is_empty()
            && (button(
                ui,
                rect(8., r.top() + 5., 30., 28.),
                glyph::ARROW_UP,
                "",
                Tone::Border,
            )
            .on_hover_text("Up one folder (Backspace)")
            .clicked()
                || (shortcuts && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))))
        {
            self.navigate(self.folder.parent());
        }
        let mut reserved = 338.;
        #[cfg(windows)]
        if self
            .archive
            .as_deref()
            .and_then(|p| Format::from_path(p).ok())
            == Some(Format::Betlog)
        {
            reserved += 138.;
            let (icon, title, hint) = if let Some(drive) = &self.drive {
                (
                    glyph::EJECT,
                    format!("Eject {}:", drive.letter),
                    "Unmount the read-only drive and forget its password",
                )
            } else {
                (
                    glyph::HARD_DRIVE,
                    "Mount as drive".to_owned(),
                    "Open the whole archive in Explorer as a read-only drive. Ejects after 15 minutes without drive activity.",
                )
            };
            if button(
                ui,
                rect(r.right() - reserved + 5., r.top() + 5., 132., 28.),
                icon,
                &title,
                Tone::Soft,
            )
            .on_hover_text(hint)
            .clicked()
            {
                if self.drive.is_some() {
                    self.eject(false);
                } else {
                    self.start(ctx, Action::Mount);
                }
            }
        }
        let path = self.archive.as_ref().unwrap();
        let root = self.folder.path.is_empty();
        let left = if root { 10. } else { 46. };
        let file = rect(left, r.top() + 5., r.width() - reserved - left, 28.);
        let archive = path.file_name().unwrap_or_default().to_string_lossy();
        let location = if root {
            archive.into_owned()
        } else {
            format!("{archive}/{}", self.folder.path)
        };
        let icon = if root { glyph::FILE_ZIP } else { glyph::FOLDER };
        // Keep the current folder visible even for deeply nested paths.
        let short;
        let title = if !root
            && ui
                .painter()
                .layout_no_wrap(location.clone(), FontId::proportional(13.), palette.text)
                .size()
                .x
                > file.width() - 24.
        {
            short = format!(
                "…/{}",
                self.folder.path.rsplit('/').next().unwrap_or_default()
            );
            &short
        } else {
            &location
        };
        self.name_cell(ui, file, icon, title);
        ui.interact(file, Id::new("archive-name"), Sense::hover())
            .on_hover_text(if root {
                path.display().to_string()
            } else {
                location
            });
        if !self.loaded {
            let c = r.center() + vec2(0., 12.);
            let waiting = self.running.is_some();
            center(
                ui,
                c - vec2(0., 24.),
                if waiting {
                    "Reading archive…"
                } else if self.protection.is_some() {
                    "Password required"
                } else {
                    "Unable to read contents"
                },
                bold(15.),
                palette.text,
            );
            if !waiting {
                center(
                    ui,
                    c,
                    if self.protection.is_some() {
                        "Unlock the archive to see its contents."
                    } else {
                        "Check the archive and try again."
                    },
                    FontId::proportional(13.),
                    palette.muted,
                );
                if button(
                    ui,
                    Rect::from_center_size(c + vec2(0., 36.), vec2(112., 28.)),
                    if self.protection.is_some() {
                        glyph::LOCK_KEY
                    } else {
                        glyph::ARROWS_CLOCKWISE
                    },
                    if self.protection.is_some() {
                        "Unlock"
                    } else {
                        "Try again"
                    },
                    Tone::Soft,
                )
                .clicked()
                {
                    self.start(ctx, Action::List);
                }
            }
            return;
        }
        let search = field(
            ui,
            "search",
            rect(r.right() - 226., r.top() + 5., 216., 28.),
            &mut self.search,
            "Filter this folder",
            glyph::MAGNIFYING_GLASS,
            false,
        );
        let table = Rect::from_min_max(r.min + vec2(0., 38.), r.max);
        let split = r.right() - 118.;
        let list = self.table_header(ui, table, split);
        let filter = self.search.to_lowercase();
        if search.changed() && !filter.is_empty() {
            self.selected.retain(|path| {
                path.rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&filter)
            });
        }
        let mut marquee = self.folder.marquee.take();
        if search.changed() {
            marquee = None;
        }
        let item_at = |index| self.folder.item(&self.contents, index);
        let filtered = (!filter.is_empty()).then(|| {
            self.folder
                .matching(&self.contents, &filter)
                .collect::<Vec<_>>()
        });
        let n = filtered.as_ref().map_or(self.folder.len(), Vec::len);
        let visible = |i: usize| filtered.as_ref().map_or_else(|| item_at(i), |v| v[i]);
        if n > 0 {
            let select = button(
                ui,
                rect(r.right() - 328., r.top() + 5., 96., 28.),
                glyph::SELECTION_ALL,
                "Select all",
                Tone::Plain,
            )
            .on_hover_text(if filtered.is_some() {
                "Select all matching entries (Ctrl+A)"
            } else {
                "Select all entries in this folder (Ctrl+A)"
            });
            if select.clicked()
                || (shortcuts && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)))
            {
                self.selected
                    .extend((0..n).map(|i| visible(i).name.clone()));
            }
        }
        if n == 0 {
            center(
                ui,
                list.center(),
                if !filter.is_empty() {
                    "No matching entries"
                } else if root {
                    "Empty archive"
                } else {
                    "Empty folder"
                },
                bold(15.),
                palette.muted,
            );
        }
        let mut rows = ui.new_child(UiBuilder::new().max_rect(list).id_salt((
            "archive-list",
            &self.archive,
            &self.folder.path,
        )));
        rows.spacing_mut().item_spacing.y = 0.;
        let mut change = None;
        let mut open = None;
        let mut click = None;
        #[cfg(windows)]
        let mut dragging = None;
        let background = rows.interact(list, rows.id().with("background"), Sense::click_and_drag());
        let mut selecting = background.drag_started_by(PointerButton::Primary);
        let area = ScrollArea::vertical().scroll_source(egui::scroll_area::ScrollSource {
            drag: false,
            ..Default::default()
        });
        let scroll = area.show_rows(&mut rows, ROW, n, |ui, range| {
            for i in range {
                let item = visible(i);
                let name = folder::label(item);
                let (row, response) =
                    ui.allocate_exact_size(vec2(list.width() - 10., ROW), Sense::hover());
                let icon = if item.directory {
                    glyph::FOLDER
                } else if item.encrypted {
                    glyph::LOCK_KEY
                } else {
                    glyph::FILE
                };
                let mut checked = self.selected.contains(&item.name);
                if checked || response.hovered() {
                    ui.painter().rect_filled(
                        row,
                        0,
                        if checked { palette.tint } else { palette.panel },
                    );
                }
                let label = self.name_cell(ui, rect(32., row.top(), split - 40., ROW), icon, name);
                // Keep a comfortable drag-out target even for very short names.
                let entry = ui.interact(
                    Rect::from_min_max(row.min + vec2(28., 0.), row.max),
                    ui.auto_id_with(("entry", &item.name)),
                    Sense::click_and_drag(),
                );
                if entry.drag_started_by(PointerButton::Primary)
                    && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                {
                    selecting = origin.x > (label.right() + 8.).max(row.left() + 144.);
                    #[cfg(windows)]
                    if !selecting {
                        dragging = Some((!checked).then(|| item.name.clone()));
                    }
                }
                // egui counts rapid clicks across different rows too.
                if entry.clicked() {
                    click = Some(entry.id);
                }
                if item.directory {
                    let double_click = (entry.double_clicked() || entry.triple_clicked())
                        && self.folder.last_click == Some(entry.id);
                    let arrow = button(
                        ui,
                        rect(row.right() - 32., row.top(), 30., ROW),
                        glyph::CARET_RIGHT,
                        "",
                        Tone::Plain,
                    )
                    .on_hover_text("Open folder");
                    if double_click || arrow.clicked() {
                        open = Some(item.name.clone());
                    }
                }
                let clicked = if item.directory {
                    entry.on_hover_text(format!("{name}\nDouble-click to open folder"))
                } else {
                    entry.on_hover_text(name)
                }
                .clicked();
                let area =
                    Rect::from_center_size(row.left_center() + vec2(17., 0.), vec2(22., ROW));
                let mut cell = ui.new_child(UiBuilder::new().max_rect(area).id_salt(("select", i)));
                if clicked {
                    checked = !checked;
                }
                if cell
                    .place(area, Checkbox::without_text(&mut checked))
                    .changed()
                    || clicked
                {
                    change = Some((item.name.clone(), checked));
                }
                if !item.directory {
                    ui.painter().text(
                        row.right_center() - vec2(10., 0.),
                        Align2::RIGHT_CENTER,
                        item.size.map_or_else(|| "—".into(), human),
                        FontId::proportional(13.),
                        palette.muted,
                    );
                }
            }
        });
        if selecting {
            marquee = marquee::Marquee::start(ui, list, scroll.state.offset.y, &mut self.selected);
        } else if background.clicked() {
            self.selected.clear();
        }
        self.folder.marquee =
            marquee.and_then(|drag| drag.update(ui, list, scroll, n, visible, &mut self.selected));
        #[cfg(windows)]
        if let Some(member) = dragging {
            self.begin_drag(member);
        }
        if let Some(path) = open {
            self.navigate(path);
        } else if let Some((name, checked)) = change {
            self.folder.last_click = click;
            if checked {
                self.selected.insert(name);
            } else {
                self.selected.remove(&name);
            }
        }
    }

    fn format_menu(&mut self, ui: &mut Ui, area: Rect) {
        let palette = colors(ui);
        let f = self.format();
        let betlog = f == Format::Betlog;
        let mut choice = f;
        let mut menu = ui.new_child(UiBuilder::new().max_rect(area));
        menu.spacing_mut().interact_size.y = area.height();
        menu.spacing_mut().button_padding = vec2(7., 3.);
        let mut selected = egui::text::LayoutJob::default();
        selected.append(
            &f.suffix().to_uppercase(),
            23.,
            TextFormat::simple(TextStyle::Button.resolve(menu.style()), palette.text),
        );
        let dropdown = egui::ComboBox::from_id_salt("format")
            .width(area.width())
            .height((area.top() - 22.).min(330.))
            .selected_text(selected)
            .show_ui(&mut menu, |ui| {
                ui.set_min_width(166.);
                ui.spacing_mut().interact_size.y = 22.;
                for option in Format::ALL {
                    let mut name = option.suffix().to_uppercase();
                    if option.single() {
                        name.push_str("  ·  Single file");
                    }
                    if option == Format::Betlog
                        && let Some(logo) = &self.logo
                    {
                        let icon = Image::new((logo.id(), Vec2::splat(18.)));
                        if ui
                            .add(Button::selectable(choice == option, (icon, name)))
                            .clicked()
                        {
                            choice = option;
                        }
                    } else {
                        ui.selectable_value(&mut choice, option, name);
                    }
                }
            });
        let center = dropdown.response.rect.left_center() + vec2(16., 0.);
        if betlog {
            self.draw_logo(ui, Rect::from_center_size(center, Vec2::splat(18.)));
        } else {
            symbol(ui, center, glyph::FILE_ZIP, 18., palette.muted);
        }
        self.change_format(choice);
    }

    fn volume_menu(&mut self, ui: &mut Ui, row: Rect) {
        let palette = colors(ui);
        let y = row.top();
        label(
            ui,
            row.left_center(),
            "Split into volumes",
            bold(13.),
            palette.text,
        );
        let mut menu = ui.new_child(UiBuilder::new().max_rect(rect(138., y, 126., 28.)));
        menu.spacing_mut().interact_size.y = 28.;
        let old = self.split;
        egui::ComboBox::from_id_salt("rar-volumes")
            .width(126.)
            .selected_text(self.split.label())
            .show_ui(&mut menu, |ui| {
                ui.spacing_mut().interact_size.y = 22.;
                for option in [
                    Split::Off,
                    Split::Preset("100 MB"),
                    Split::Preset("500 MB"),
                    Split::Preset("1 GB"),
                    Split::Preset("2 GB"),
                    Split::Preset("4 GB"),
                    Split::Custom,
                ] {
                    ui.selectable_value(&mut self.split, option, option.label());
                }
            });
        if self.split != old {
            self.reset_status();
        }
        let mut left = 278.;
        let hint = match self.split {
            Split::Off => "Save as one RAR file.",
            Split::Preset(_) => "Open .part1.rar to extract the whole set.",
            Split::Custom => {
                let edit = field(
                    ui,
                    "volume-size",
                    rect(left, y, 124., 28.),
                    &mut self.custom_size,
                    "e.g. 250 MB",
                    "",
                    false,
                );
                if old != Split::Custom {
                    edit.request_focus();
                }
                if edit.changed() {
                    self.reset_status();
                }
                left += 138.;
                "Use KB, MB or GB. Numbers alone use MB."
            }
        };
        clipped(
            ui,
            rect(left, y, row.right() - left, 28.),
            hint,
            palette.muted,
        );
    }

    fn device_menu(&mut self, ui: &mut Ui, area: Rect, solid: bool) {
        let palette = colors(ui);
        if solid {
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                "CPU · Solid",
                bold(13.),
                palette.accent,
            );
        } else {
            let mut menu = ui.new_child(UiBuilder::new().max_rect(area));
            menu.spacing_mut().interact_size.y = area.height();
            egui::ComboBox::from_id_salt("betlog-device")
                .width(area.width())
                .selected_text(match self.device {
                    Device::Auto => "Automatic",
                    Device::Cpu => "CPU",
                    Device::Cuda => "CUDA",
                })
                .show_ui(&mut menu, |ui| {
                    ui.selectable_value(&mut self.device, Device::Auto, "Automatic");
                    ui.selectable_value(&mut self.device, Device::Cpu, "CPU only");
                    ui.selectable_value(&mut self.device, Device::Cuda, "CPU + CUDA");
                })
                .response
                .on_hover_text(format!(
                    "Processing device · {} MiB memory window",
                    ultrazip::betlog_batch_mib()
                ));
        }
    }

    fn authenticator_button(&mut self, ui: &mut Ui, area: Rect) {
        let enabled = self.extracting || self.auth.enabled;
        if button(
            ui,
            area,
            glyph::LOCK_KEY,
            if enabled {
                "Authenticator on"
            } else {
                "Authenticator…"
            },
            if enabled { Tone::Soft } else { Tone::Border },
        )
        .on_hover_text("Manage the six-digit code and recovery key")
        .clicked()
        {
            self.manage_authenticator();
        }
    }

    fn password_field(&mut self, ui: &mut Ui, ctx: &Context, area: Rect, encrypted: bool) {
        let palette = colors(ui);
        label(ui, area.left_center(), "Password", bold(13.), palette.text);
        let area = Rect::from_min_max(area.min + vec2(66., 0.), area.max);
        let response = field(
            ui,
            "password",
            area,
            &mut self.password,
            if self.extracting && !self.session_password.is_empty() {
                "Unlocked"
            } else if encrypted {
                "Enter password"
            } else {
                "Optional"
            },
            glyph::LOCK_KEY,
            !self.visible,
        );
        if response.changed() {
            self.reset_status();
        }
        if button(
            ui,
            rect(area.right() - 27., area.top() + 1., 26., 26.),
            if self.visible {
                glyph::EYE_SLASH
            } else {
                glyph::EYE
            },
            "",
            Tone::Plain,
        )
        .on_hover_text("Show or hide password")
        .clicked()
        {
            self.visible = !self.visible;
        }
        if self.extracting && response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.start(ctx, Action::List);
        }
    }

    fn settings(&mut self, ui: &mut Ui, ctx: &Context, r: Rect, betlog: bool) {
        let palette = colors(ui);
        let create = !self.extracting;
        let y = r.top() + 9.;
        let right = r.right() - 12.;
        if create {
            label(ui, pos2(12., y + 14.), "Format", bold(13.), palette.text);
            self.format_menu(ui, rect(78., y, 126., 28.));
            let f = self.format();
            let group = rect(270., y, 194., 28.);
            if f.lz4() {
                label(ui, pos2(220., y + 14.), "Device", bold(13.), palette.text);
                segmented(
                    ui,
                    group,
                    &mut self.device,
                    &[
                        (Device::Auto, "Auto"),
                        (Device::Cpu, "CPU"),
                        (Device::Cuda, "CUDA"),
                    ],
                );
            } else if matches!(f, Format::Tar | Format::Cab) {
                label(
                    ui,
                    pos2(220., y + 14.),
                    if f == Format::Tar {
                        "No compression"
                    } else {
                        "MSZIP compression"
                    },
                    FontId::proportional(13.),
                    palette.muted,
                );
            } else {
                label(ui, pos2(220., y + 14.), "Level", bold(13.), palette.text);
                segmented(
                    ui,
                    group,
                    &mut self.level,
                    &[
                        (Level::Fast, "Fast"),
                        (Level::Balanced, "Balanced"),
                        (Level::Best, "Best"),
                    ],
                );
            }
            if f.supports_password() {
                self.password_field(ui, ctx, rect(480., y, right - 480., 28.), false);
            } else {
                label(
                    ui,
                    pos2(480., y + 14.),
                    "Password unavailable",
                    FontId::proportional(13.),
                    palette.muted,
                );
            }
            if f == Format::Rar && r.height() >= 118. {
                self.volume_menu(ui, rect(12., y + 36., right - 12., 28.));
            }
            if betlog && f == Format::Betlog {
                let toggle = ui.put(rect(78., y+36., 126., 28.), Checkbox::new(&mut self.solid, "Solid mode"))
                    .on_hover_text("Use 4 MiB Zstandard groups on the CPU. Opening these archives requires UltraZip 0.6.0 or later.");
                if toggle.changed() {
                    self.device = Device::Auto;
                    self.reset_status();
                    if self.solid {
                        self.status = "Solid archives require UltraZip 0.6.0 or later.".into();
                    }
                }
                label(ui, pos2(220., y + 50.), "Device", bold(13.), palette.text);
                self.device_menu(ui, rect(270., y + 36., 194., 28.), self.solid);
                if cfg!(windows) {
                    self.authenticator_button(ui, rect(546., y + 36., 146., 28.));
                }
            }
        } else {
            let encrypted = self.protection.is_some() || self.folder.encrypted;
            self.password_field(ui, ctx, rect(12., y, 312., 28.), encrypted);
            if betlog {
                label(ui, pos2(340., y + 14.), "Device", bold(13.), palette.text);
                self.device_menu(ui, rect(390., y, 134., 28.), self.opened_solid);
            }
            if cfg!(windows) && self.auth.required.is_some() {
                self.authenticator_button(ui, rect(right - 146., y, 146., 28.));
            } else if !betlog {
                let hint = if !self.selected.is_empty() {
                    "Selected folders include all their files."
                } else if !self.session_password.is_empty() {
                    "Clear the archive to forget its password."
                } else if encrypted {
                    "A password is required for locked files."
                } else {
                    "Check entries to extract only those files."
                };
                label(
                    ui,
                    pos2(342., y + 14.),
                    hint,
                    FontId::proportional(13.),
                    palette.muted,
                );
            }
        }
        let area = rect(78., r.bottom() - 38., r.width() - 252., 28.);
        label(
            ui,
            pos2(12., area.center().y),
            if create { "Save as" } else { "Extract to" },
            bold(13.),
            palette.text,
        );
        let resp = field(
            ui,
            "destination",
            area,
            &mut self.destination,
            if create {
                "Choose an archive path"
            } else {
                "Choose a new folder"
            },
            "",
            false,
        );
        if resp.changed() {
            self.reset_status();
        }
        if !self.destination.is_empty() {
            resp.on_hover_text(&self.destination);
        }
        if button(
            ui,
            rect(area.right() - 27., area.top() + 1., 26., 26.),
            glyph::FOLDER_OPEN,
            "",
            Tone::Plain,
        )
        .on_hover_text(if create {
            "Choose archive path"
        } else {
            "Choose extraction folder"
        })
        .clicked()
        {
            self.browse();
        }

        let (icon, title, action) = if create {
            (glyph::PACKAGE, "Create archive", Action::Create)
        } else if !self.selected.is_empty() {
            (glyph::DOWNLOAD_SIMPLE, "Extract selected", Action::Extract)
        } else if !self.search.is_empty() {
            (glyph::DOWNLOAD_SIMPLE, "Extract visible", Action::Extract)
        } else {
            (glyph::DOWNLOAD_SIMPLE, "Extract all", Action::Extract)
        };
        let response = button(ui, action_rect(ui.max_rect()), icon, title, Tone::Primary);
        #[cfg(windows)]
        let response = self.drag_output(response, action);
        if response.clicked() {
            self.start(ctx, action);
        }
    }

    pub(super) fn footer(&mut self, ui: &mut Ui, r: Rect) {
        let palette = colors(ui);
        let y = r.bottom() - STATUS / 2.;
        ui.painter().rect_filled(
            rect(0., r.bottom() - STATUS, r.width(), STATUS),
            0,
            palette.surface,
        );
        line(ui, 0., r.bottom() - STATUS, r.width());
        #[cfg(windows)]
        if let Some(drag) = &self.dragging {
            clipped(
                ui,
                rect(12., y - 14., r.width() - 24., 28.),
                &drag.status(),
                palette.text,
            );
            return;
        }
        #[cfg(windows)]
        if self.resolving_drop.is_some() {
            label(
                ui,
                pos2(12., y),
                "Finding destination folder…   Esc to cancel",
                bold(13.),
                palette.accent,
            );
            return;
        }
        if let Some(active) = &self.running {
            let (done, total) = active.progress.bytes();
            let fraction = if total > 0 {
                (done as f32 / total as f32).min(1.)
            } else {
                0.
            };
            let desc = if active.progress.cancelled() {
                "Cancelling…"
            } else {
                action_name(active.action)
            };
            label(ui, pos2(12., y), desc, bold(13.), palette.accent);
            ui.place(
                rect(142., y - 5., r.width() - 465., 10.),
                ProgressBar::new(fraction)
                    .animate(true)
                    .fill(palette.accent),
            );
            let seconds = active.start.elapsed().as_secs_f32();
            let speed = done as f32 / MIB as f32 / seconds.max(0.01);
            let text = if total > 0 {
                format!(
                    "{:.0}%   ·   {:.1} MiB/s   ·   {:.1} s",
                    fraction * 100.,
                    speed,
                    seconds
                )
            } else {
                format!("{}   ·   {:.1} s", human(done), seconds)
            };
            ui.painter().text(
                pos2(r.right() - 108., y),
                Align2::RIGHT_CENTER,
                text,
                FontId::proportional(13.),
                palette.muted,
            );
            if button(
                ui,
                rect(r.right() - 92., y - 13., 84., 26.),
                glyph::X,
                "Cancel",
                Tone::Border,
            )
            .clicked()
            {
                active.progress.cancel();
            }
        } else if self.status.is_empty() {
            symbol(ui, pos2(19., y), glyph::CHECK_CIRCLE, 16., palette.success);
            label(
                ui,
                pos2(34., y),
                "Ready",
                FontId::proportional(13.),
                palette.muted,
            );
            let gpu = self.gpu.as_deref().unwrap_or("CPU");
            let hardware = rect(100., y - 14., r.width() - 112., 28.);
            ui.painter().with_clip_rect(hardware).text(
                hardware.right_center(),
                Align2::RIGHT_CENTER,
                format!(
                    "{} threads    ·    {gpu}    |    v{}",
                    ultrazip::threads(),
                    env!("CARGO_PKG_VERSION")
                ),
                FontId::proportional(12.5),
                palette.muted,
            );
            ui.interact(hardware, Id::new("hardware"), Sense::hover())
                .on_hover_text(format!(
                    "Logical CPU threads available to UltraZip\nCUDA for LZ4 and BETLOG: {}",
                    self.gpu.as_deref().unwrap_or("unavailable")
                ));
        } else {
            let (icon, color) = if self.error {
                (glyph::X_CIRCLE, palette.error)
            } else {
                (glyph::CHECK_CIRCLE, palette.success)
            };
            symbol(ui, pos2(19., y), icon, 16., color);
            #[cfg(windows)]
            if self.need_winfsp
                && button(
                    ui,
                    rect(r.right() - 130., y - 13., 122., 26.),
                    glyph::DOWNLOAD,
                    "Get WinFsp",
                    Tone::Border,
                )
                .clicked()
            {
                let _ = open::that("https://winfsp.dev/rel/");
            }
            let has_button = self.completed.is_some();
            #[cfg(windows)]
            let has_button = has_button || self.need_winfsp;
            let status = rect(
                34.,
                y - 14.,
                r.width() - if has_button { 176. } else { 46. },
                28.,
            );
            ui.painter().with_clip_rect(status).text(
                status.left_center(),
                Align2::LEFT_CENTER,
                &self.status,
                bold(13.),
                color,
            );
            ui.interact(status, Id::new("status"), Sense::hover())
                .on_hover_text(&self.status);
            if self.completed.is_some()
                && button(
                    ui,
                    rect(r.right() - 130., y - 13., 122., 26.),
                    glyph::FOLDER_OPEN,
                    if self
                        .completed
                        .as_deref()
                        .is_some_and(|p| p.parent().is_none())
                    {
                        "Show drive"
                    } else if self.extracted_items.is_empty() {
                        "Show folder"
                    } else {
                        "Show in folder"
                    },
                    Tone::Border,
                )
                .clicked()
            {
                self.show_output();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn frame(ctx: &Context, app: &mut App, events: Vec<Event>) -> FullOutput {
        frame_with_modifiers(ctx, app, events, Modifiers::NONE)
    }

    fn frame_with_modifiers(
        ctx: &Context,
        app: &mut App,
        events: Vec<Event>,
        modifiers: Modifiers,
    ) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, MIN_SIZE)),
            events,
            modifiers,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                if app.busy() {
                    ui.disable();
                }
                app.workspace(ui, ui.max_rect());
                app.footer(ui, ui.max_rect());
            });
            app.confirm_password(ctx);
            app.password_dialog(ctx);
            #[cfg(windows)]
            app.settings_dialog(ctx);
        })
    }

    fn click(ctx: &Context, app: &mut App, pos: Pos2) {
        mouse_click(ctx, app, pos, PointerButton::Primary);
    }

    fn mouse_click(ctx: &Context, app: &mut App, pos: Pos2, button: PointerButton) -> FullOutput {
        let event = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, app, vec![]);
        frame(ctx, app, vec![Event::PointerMoved(pos), event(true)]);
        frame(ctx, app, vec![event(false)])
    }

    #[cfg(windows)]
    #[test]
    fn settings_fit_both_toolbars_at_minimum_size() {
        for extracting in [false, true] {
            let ctx = Context::default();
            ui::setup(&ctx);
            let mut app = App {
                extracting,
                ..Default::default()
            };
            if extracting {
                app.archive = Some("backup.zip".into());
                app.selected.insert("photo".into());
            }
            click(&ctx, &mut app, pos2(MIN_SIZE.x - 24., 22.));
            assert!(app.preferences.is_some() && app.busy());
            frame(&ctx, &mut app, vec![]);
            let dialog = ctx.memory(|m| m.area_rect(Id::new("settings"))).unwrap();
            assert!(Rect::from_min_size(Pos2::ZERO, MIN_SIZE).contains_rect(dialog));
            frame(
                &ctx,
                &mut app,
                vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert!(!app.busy());
            assert_eq!(app.selected.contains("photo"), extracting);
        }
    }

    #[test]
    fn custom_split_size_is_checked_and_used_by_create() {
        let ctx = Context::default();
        ui::setup(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "a short note").unwrap();
        let mut app = App::default();
        app.add(vec![file]);
        app.change_format(Format::Rar);
        assert!(app.split == Split::Off);
        app.split = Split::Custom;
        let create = action_rect(Rect::from_min_size(Pos2::ZERO, MIN_SIZE)).center();
        click(&ctx, &mut app, create);
        assert!(app.error && app.running.is_none());
        click(&ctx, &mut app, pos2(310., MIN_SIZE.y - 91.));
        frame(&ctx, &mut app, vec![Event::Text("1 MB".into())]);
        assert_eq!(app.custom_size, "1 MB");
        click(&ctx, &mut app, create);
        let report = app
            .running
            .take()
            .unwrap()
            .result
            .recv_timeout(Duration::from_secs(15))
            .unwrap()
            .unwrap()
            .report();
        assert_eq!(report.volumes, [dir.path().join("notes.part1.rar")]);
        Job::new(Action::Test, report.volumes, None).run().unwrap();
        app.change_format(Format::Zip);
        assert!(app.split == Split::Off);
    }

    #[test]
    fn browse_one_level_at_a_time_and_go_back() {
        let ctx = Context::default();
        ui::setup(&ctx);
        let mut app = App {
            archive: Some("backup.7z".into()),
            extracting: true,
            ..Default::default()
        };
        let entries: Vec<_> = [
            "readme",
            "photos/trip/scene.jpg",
            "photos/day.jpg",
            "photos/trip",
            "photos",
            "empty",
            "photos2/day.jpg",
        ]
        .into_iter()
        .map(|name| Entry {
            name: name.into(),
            directory: matches!(name, "photos/trip" | "photos" | "empty"),
            size: None,
            encrypted: name.ends_with(".jpg"),
        })
        .collect();
        let names = |app: &App| {
            (0..app.folder.len())
                .map(|i| folder::label(app.folder.item(&app.contents, i)).to_owned())
                .collect::<Vec<_>>()
        };
        app.update_listing(entries.clone());
        assert_eq!(names(&app), ["photos", "empty", "photos2", "readme"]);
        app.search = "photos".into();
        for _ in 0..2 {
            click(&ctx, &mut app, pos2(110., 121.));
        }
        assert_eq!(app.folder.path, "photos");
        assert!(app.selected.is_empty() && app.search.is_empty());
        assert_eq!(names(&app), ["trip", "day.jpg"]);
        click(&ctx, &mut app, pos2(424., 63.));
        assert_eq!(
            app.selected,
            HashSet::from(["photos/trip".into(), "photos/day.jpg".into()])
        );
        click(&ctx, &mut app, pos2(MIN_SIZE.x - 26., 121.));
        assert_eq!(names(&app), ["scene.jpg"]);
        assert!(app.selected.is_empty());
        assert_eq!(
            app.extraction_paths(),
            Some(HashSet::from(["photos/trip".into()]))
        );
        app.update_listing(entries);
        assert_eq!(app.folder.path, "photos/trip");
        let back = || {
            vec![Event::Key {
                key: Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]
        };
        frame(&ctx, &mut app, back());
        assert_eq!(app.folder.path, "photos");
        click(&ctx, &mut app, pos2(22., 63.));
        assert_eq!(app.folder.path, "");
        click(&ctx, &mut app, pos2(MIN_SIZE.x - 26., 145.));
        assert_eq!(app.folder.path, "empty");
        assert!(names(&app).is_empty());
        app.update_listing(vec![]);
        assert_eq!(app.folder.path, "");
    }

    fn primary(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn archive_list(names: impl IntoIterator<Item = String>) -> (Context, App) {
        let ctx = Context::default();
        ui::setup(&ctx);
        let mut app = App {
            archive: Some("test.zip".into()),
            extracting: true,
            ..Default::default()
        };
        app.update_listing(
            names
                .into_iter()
                .map(|name| Entry {
                    name,
                    directory: false,
                    size: None,
                    encrypted: false,
                })
                .collect(),
        );
        frame(&ctx, &mut app, vec![]);
        (ctx, app)
    }

    #[test]
    fn marquee_from_below_selects_all_and_tracks_the_box_when_it_shrinks() {
        let (ctx, mut app) = archive_list(["folder/file", "one", "two"].map(String::from));
        let start = pos2(600., 244.);
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(start), primary(start, true)],
        );
        frame(&ctx, &mut app, vec![Event::PointerMoved(pos2(50., 120.))]);
        assert_eq!(
            app.selected,
            HashSet::from(["folder".into(), "one".into(), "two".into()])
        );
        let end = pos2(80., 165.);
        frame(&ctx, &mut app, vec![Event::PointerMoved(end)]);
        frame(&ctx, &mut app, vec![primary(end, false)]);
        assert_eq!(app.selected, HashSet::from(["two".into()]));
        assert!(app.folder.marquee.is_none());
        let first = pos2(400., 121.);
        let left = pos2(90., 121.);
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(first), primary(first, true)],
        );
        frame_with_modifiers(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(left)],
            Modifiers::CTRL,
        );
        frame(&ctx, &mut app, vec![primary(left, false)]);
        assert_eq!(app.selected, HashSet::from(["folder".into(), "two".into()]));
        click(&ctx, &mut app, start);
        assert!(app.selected.is_empty());
    }

    #[test]
    fn marquee_from_row_whitespace_scrolls_through_filtered_rows_and_can_cancel() {
        let (ctx, mut app) =
            archive_list((0..24).flat_map(|i| [format!("{i}.txt"), format!("{i}.jpg")]));
        app.search = "txt".into();
        app.selected.insert("4.txt".into());
        frame(&ctx, &mut app, vec![]);
        let start = pos2(500., 121.);
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(start), primary(start, true)],
        );
        frame(&ctx, &mut app, vec![Event::PointerMoved(pos2(180., 145.))]);
        assert_eq!(
            app.selected,
            HashSet::from(["0.txt".into(), "1.txt".into()])
        );
        frame(
            &ctx,
            &mut app,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        frame(&ctx, &mut app, vec![primary(pos2(180., 145.), false)]);
        assert_eq!(app.selected, HashSet::from(["4.txt".into()]));
        let end = pos2(80., 316.);
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(start), primary(start, true)],
        );
        frame(&ctx, &mut app, vec![Event::PointerMoved(end)]);
        for _ in 0..80 {
            frame(&ctx, &mut app, vec![]);
        }
        frame(&ctx, &mut app, vec![primary(end, false)]);
        assert_eq!(app.selected, (0..24).map(|i| format!("{i}.txt")).collect());
        #[cfg(windows)]
        assert!(app.dragging.is_none() && app.resolving_drop.is_none());
    }

    #[test]
    fn select_all_respects_filter_folder_checks_and_text_focus() {
        let ctx = Context::default();
        ui::setup(&ctx);
        let mut app = App {
            archive: Some("test.zip".into()),
            extracting: true,
            search: "TXT".into(),
            ..Default::default()
        };
        app.update_listing(
            ["a/notes.txt", "a", "b.png", "b.txt"]
                .map(|name| Entry {
                    name: name.into(),
                    directory: name == "a",
                    size: None,
                    encrypted: false,
                })
                .into(),
        );
        let shortcut = || {
            vec![Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::CTRL | Modifiers::COMMAND,
            }]
        };
        click(&ctx, &mut app, pos2(530., 63.));
        frame(&ctx, &mut app, shortcut());
        assert!(app.selected.is_empty());
        frame(&ctx, &mut app, vec![Event::Text("txt".into())]);
        assert_eq!(app.search, "txt");
        app.selected.insert("b.png".into());
        click(&ctx, &mut app, pos2(424., 63.));
        assert_eq!(
            app.selected,
            HashSet::from(["b.txt".into(), "b.png".into()])
        );
        app.search.clear();
        frame(&ctx, &mut app, shortcut());
        assert_eq!(
            app.selected,
            HashSet::from(["a".into(), "b.txt".into(), "b.png".into()])
        );
        click(&ctx, &mut app, pos2(100., 121.));
        assert_eq!(app.selected.len(), 2);
        assert!(!app.selected.contains("a"));
        app.password.push_str("test");
        click(&ctx, &mut app, pos2(200., 300.));
        frame(&ctx, &mut app, shortcut());
        frame(&ctx, &mut app, vec![Event::Text("new".into())]);
        assert_eq!(app.password.as_str(), "new");
        assert_eq!(app.selected.len(), 2);
    }

    #[test]
    fn password_context_menu_pastes_into_the_intended_field() {
        for field in ["password", "confirm-password", "unlock-password"] {
            let ctx = Context::default();
            ui::setup(&ctx);
            let mut app = App::default();
            match field {
                "unlock-password" => app.ask_password(&ctx, Action::List, false),
                "confirm-password" => app.confirmation = Some(Zeroizing::default()),
                _ => app.visible = true,
            }
            let id = Id::new(field);
            for _ in 0..3 {
                frame(&ctx, &mut app, vec![]);
            }
            let edit = ctx.read_response(id).unwrap();
            let menu = |app: &mut App, first: bool| {
                mouse_click(&ctx, app, edit.rect.center(), PointerButton::Secondary);
                frame(&ctx, app, vec![]);
                let area = ctx
                    .memory(|m| m.area_rect(Popup::default_response_id(&edit)))
                    .unwrap();
                let y = if first {
                    area.top() + 14.
                } else {
                    area.bottom() - 14.
                };
                mouse_click(&ctx, app, pos2(area.center().x, y), PointerButton::Primary)
            };
            let output = menu(&mut app, true);
            assert!(
                output.viewport_output[&ViewportId::ROOT]
                    .commands
                    .iter()
                    .any(|cmd| matches!(cmd, ViewportCommand::RequestPaste)),
                "{field}"
            );
            assert!(ctx.memory(|m| m.has_focus(id)), "{field}");
            // Supply the native integration's response without touching the user's clipboard.
            frame(&ctx, &mut app, vec![Event::Paste("old密码".into())]);
            menu(&mut app, false);
            let range = || {
                TextEdit::load_state(&ctx, id)
                    .unwrap()
                    .cursor
                    .char_range()
                    .unwrap()
                    .as_sorted_char_range()
            };
            assert_eq!(range(), 0..5, "{field}");
            menu(&mut app, true);
            frame(&ctx, &mut app, vec![Event::Paste("new".into())]);
            assert_eq!(range(), 3..3, "{field}");
            if field == "password" {
                assert_eq!(app.password.as_str(), "new");
            } else {
                assert!(app.password.is_empty());
            }
        }
    }

    #[test]
    fn compact_rows_target_the_correct_file_at_minimum_size() {
        let ctx = Context::default();
        ui::setup(&ctx);
        let mut app = App {
            format: Some(Format::Betlog),
            sources: vec!["a.txt".into(), "b.txt".into(), "c.txt".into()],
            ..Default::default()
        };
        click(&ctx, &mut app, pos2(MIN_SIZE.x - 24., 107.));
        assert_eq!(
            app.sources,
            [PathBuf::from("a.txt"), PathBuf::from("c.txt")]
        );
        click(&ctx, &mut app, pos2(170., 22.));
        assert!(app.extracting);
        app.archive = Some("test.zip".into());
        app.update_listing(
            ["notes", "notes/book.txt", "image.png"]
                .map(|name| Entry {
                    name: name.into(),
                    size: None,
                    directory: name == "notes",
                    encrypted: false,
                })
                .into(),
        );
        click(&ctx, &mut app, pos2(100., 121.));
        assert!(app.selected.contains("notes"));
        assert_eq!(app.folder.len(), 2);
        assert_eq!(app.folder.item(&app.contents, 1).name, "image.png");
        assert_eq!(app.selected.len(), 1);
        app.search = "png".into();
        click(&ctx, &mut app, pos2(17., 121.));
        assert!(app.selected.contains("image.png") && app.selected.contains("notes"));
        click(&ctx, &mut app, pos2(500., 22.));
        assert!(app.selected.is_empty() && app.archive.is_some());
    }

    #[test]
    fn droplet_identifies_betlog_files_in_all_lists() {
        assert!(betlog_file("Project backup.betlog", glyph::FILE_ZIP));
        assert!(betlog_file("Backups/2026.BetLog", glyph::FILE));
        assert!(betlog_file("part.1.BETLOG", glyph::LOCK_KEY));
        assert!(betlog_file("文档.betlog", glyph::FILE_TEXT));
        assert!(!betlog_file("Backups.betlog", glyph::FOLDER));
        assert!(!betlog_file("notes.betlog.txt", glyph::FILE));
        assert!(!betlog_file("other.zip", glyph::FILE_ZIP));
    }
}
