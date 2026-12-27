use super::*;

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
                .image(logo.id(), area, rect(0., 0., 1., 1.), WHITE);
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
                    .inner_margin(24)
                    .corner_radius(14),
            )
            .show(ctx, |ui| {
                ui.set_width(344.);
                ui.label(RichText::new("Confirm password").font(bold(19.)));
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
                ui.add_space(14.);
                let (area, _) = ui.allocate_exact_size(vec2(344., 40.), Sense::hover());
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
                    ui.colored_label(RED, "Passwords do not match.");
                }
                ui.add_space(14.);
                let (buttons, _) = ui.allocate_exact_size(vec2(344., 40.), Sense::hover());
                cancel = button(
                    ui,
                    rect(buttons.left(), buttons.top(), 116., 40.),
                    "",
                    "Cancel",
                    Tone::Border,
                )
                .clicked();
                submit = button(
                    ui,
                    rect(buttons.left() + 128., buttons.top(), 216., 40.),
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
        let w = full.width();
        let h = full.height();
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(rect(0., 0., w, 78.), 0, WHITE);
        line(ui, 0., 78., w);
        self.draw_logo(ui, rect(25., 13., 52., 52.));
        label(ui, pos2(83., 38.), "UltraZip", bold(25.), INK);
        for (i, (icon, title)) in [
            (glyph::FILE_PLUS, "Create"),
            (glyph::FOLDER_OPEN, "Extract"),
        ]
        .iter()
        .enumerate()
        {
            let active = self.extracting == (i == 1);
            let r = rect(w / 2. - 124. + i as f32 * 128., 18., 120., 42.);
            if button(
                ui,
                r,
                icon,
                title,
                if active { Tone::Soft } else { Tone::Plain },
            )
            .clicked()
            {
                self.switch(i == 1);
            }
        }
        let tag = rect(w - 167., 22., 139., 34.);
        ui.painter().rect_filled(tag, 17, BG);
        symbol(ui, tag.left_center() + vec2(20., 0.), glyph::CPU, 18., SOFT);
        label(
            ui,
            tag.left_center() + vec2(36., 0.),
            format!("{} threads", ultrazip::threads()),
            bold(13.5),
            SOFT,
        );
        ui.painter()
            .circle_filled(tag.right_center() - vec2(15., 0.), 3.5, GREEN);
        ui.interact(tag, Id::new("hardware"), Sense::hover())
            .on_hover_text(format!(
                "Logical CPU threads available to UltraZip\nCUDA for LZ4 and BETLOG: {}",
                self.gpu.as_deref().unwrap_or("unavailable")
            ));
        let right_w = (w * 0.35).clamp(340., 406.);
        let right = rect(w - right_w - 28., 104., right_w, h - 184.);
        let left = rect(28., 104., right.left() - 48., right.height());
        panel(ui, left);
        panel(ui, right);
        self.source_panel(ui, &ctx, left);
        self.settings(ui, &ctx, right);
    }

    fn source_panel(&mut self, ui: &mut Ui, ctx: &Context, r: Rect) {
        let x = r.left() + 22.;
        let y = r.top() + 36.;
        label(
            ui,
            pos2(x, y),
            if self.extracting {
                "Archive contents"
            } else {
                "Files to archive"
            },
            bold(19.),
            INK,
        );
        if !self.extracting
            && button(
                ui,
                rect(r.right() - 245., y - 18., 106., 36.),
                glyph::FOLDER_PLUS,
                "Folder",
                Tone::Border,
            )
            .clicked()
            && let Some(path) = rfd::FileDialog::new().pick_folder()
        {
            self.add(vec![path]);
        }
        let width = if self.extracting { 151. } else { 108. };
        let (icon, title) = if self.extracting {
            (glyph::FOLDER_OPEN, "Open archive")
        } else {
            (glyph::PLUS, "Add files")
        };
        if button(
            ui,
            rect(r.right() - 22. - width, y - 18., width, 36.),
            icon,
            title,
            Tone::Soft,
        )
        .clicked()
        {
            self.pick(ctx);
        }
        let body = rect(x, r.top() + 73., r.width() - 44., r.height() - 132.);
        let hover = ui.input(|i| !i.raw.hovered_files.is_empty());
        let empty = if self.extracting {
            self.archive.is_none()
        } else {
            self.sources.is_empty()
        };
        if empty || hover {
            self.drop_area(ui, ctx, body, hover);
        } else if self.extracting {
            self.archive_panel(ui, ctx, body);
        } else {
            self.file_list(ui, body);
        }
        let n = if self.extracting {
            self.contents.len()
        } else {
            self.sources.len()
        };
        let description = if self.extracting && !self.selected.is_empty() {
            format!("{} selected", self.selected.len())
        } else if self.extracting && self.loaded {
            format!(
                "{} entries   ·   {}",
                n,
                human(self.contents.iter().filter_map(|e| e.size).sum())
            )
        } else if n == 1 {
            "1 item".into()
        } else {
            format!("{n} items")
        };
        let bottom = r.bottom() - 30.;
        if self.extracting
            && !self.selected.is_empty()
            && button(
                ui,
                rect(r.right() - 222., bottom - 15., 105., 30.),
                glyph::X,
                "Deselect",
                Tone::Plain,
            )
            .clicked()
        {
            self.selected.clear();
        }
        symbol(ui, pos2(x + 9., bottom), glyph::STACK, 18., SOFT);
        label(
            ui,
            pos2(x + 25., bottom),
            description,
            FontId::proportional(13.5),
            SOFT,
        );
        if !empty
            && button(
                ui,
                rect(r.right() - 115., bottom - 15., 96., 30.),
                glyph::TRASH,
                "Clear",
                Tone::Plain,
            )
            .clicked()
        {
            self.reset_status();
            self.destination.clear();
            self.password.zeroize();
            self.visible = false;
            if self.extracting {
                self.archive = None;
                self.auth.required = None;
                self.opened_solid = false;
                self.contents.clear();
                self.selected.clear();
                self.loaded = false;
                self.search.clear();
            } else {
                self.sources.clear();
            }
        }
    }

    fn drop_area(&mut self, ui: &mut Ui, ctx: &Context, r: Rect, hover: bool) {
        let hit = ui
            .interact(r, Id::new("drop"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let active = hover || hit.hovered();
        ui.painter().rect_filled(
            r,
            12,
            if active {
                LILAC
            } else {
                Color32::from_rgb(250, 249, 255)
            },
        );
        let color = if active {
            PURPLE
        } else {
            Color32::from_rgb(196, 187, 243)
        };
        let mut path = Vec::new();
        for (offset, from) in [
            (r.left_top() + vec2(12., 12.), 180.),
            (r.right_top() + vec2(-12., 12.), 270.),
            (r.right_bottom() - vec2(12., 12.), 0.),
            (r.left_bottom() + vec2(12., -12.), 90.),
        ] {
            for i in 0..=12 {
                path.push(offset + Vec2::angled((from + 7.5 * i as f32).to_radians()) * 12.);
            }
        }
        path.push(path[0]);
        ui.painter().extend(Shape::dashed_line(
            &path,
            Stroke::new(1.4_f32, color),
            6.,
            5.,
        ));
        let c = r.center();
        folder_art(ui, c - vec2(0., 45.), self.extracting);
        let title = if hover {
            "Release to add"
        } else if self.extracting {
            "Drop an archive here"
        } else {
            "Drop files or folders here"
        };
        center(ui, c + vec2(0., 56.), title, bold(21.), INK);
        center(
            ui,
            c + vec2(0., 87.),
            "or click to browse your computer",
            FontId::proportional(15.),
            SOFT,
        );
        if hit.clicked() {
            self.pick(ctx);
        }
    }

    fn file_list(&mut self, ui: &mut Ui, r: Rect) {
        line(ui, r.left(), r.top(), r.width());
        let mut remove = None;
        let mut rows = ui.new_child(
            UiBuilder::new()
                .id_salt("sources")
                .max_rect(r.shrink2(vec2(0., 4.))),
        );
        ScrollArea::vertical().show_rows(&mut rows, 55., self.sources.len(), |ui, range| {
            for i in range {
                let (row, _) = ui.allocate_exact_size(vec2(r.width() - 10., 55.), Sense::hover());
                let path = &self.sources[i];
                let icon = if path.is_dir() {
                    glyph::FOLDER
                } else {
                    glyph::FILE_TEXT
                };
                let sub = path.parent().unwrap_or(path).display().to_string();
                self.row(
                    ui,
                    row,
                    icon,
                    &path.file_name().unwrap_or_default().to_string_lossy(),
                    &sub,
                    42.,
                );
                if button(
                    ui,
                    rect(row.right() - 32., row.center().y - 16., 32., 32.),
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
        if let Some(i) = remove {
            self.reset_status();
            self.sources.remove(i);
            if self.sources.is_empty() {
                self.destination.clear();
            }
        }
        line(ui, r.left(), r.bottom(), r.width());
    }

    fn row(&self, ui: &Ui, row: Rect, icon: &str, title: &str, sub: &str, gap: f32) {
        let left = row.left_center();
        ui.painter().rect_filled(
            Rect::from_center_size(left + vec2(18., 0.), vec2(36., 36.)),
            9,
            LILAC,
        );
        let center = left + vec2(18., 0.);
        if betlog_file(title, icon) {
            self.draw_logo(ui, Rect::from_center_size(center, Vec2::splat(26.)));
            if icon == glyph::LOCK_KEY {
                let badge = center + vec2(10., 9.);
                ui.painter().circle_filled(badge, 8., WHITE);
                symbol(ui, badge, glyph::LOCK_KEY, 13., PURPLE);
            }
        } else {
            symbol(ui, center, icon, 20., PURPLE);
        }
        let mut clip = row;
        clip.max.x -= gap;
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        painter.text(
            left + vec2(47., if sub.is_empty() { 0. } else { -10. }),
            Align2::LEFT_CENTER,
            title,
            bold(14.5),
            INK,
        );
        if !sub.is_empty() {
            painter.text(
                left + vec2(47., 11.),
                Align2::LEFT_CENTER,
                sub,
                FontId::proportional(12.5),
                SOFT,
            );
        }
        ui.interact(
            clip,
            ui.auto_id_with(("entry", row.top().to_bits())),
            Sense::hover(),
        )
        .on_hover_text(format!("{title}\n{sub}"));
    }

    fn archive_panel(&mut self, ui: &mut Ui, ctx: &Context, r: Rect) {
        let path = self.archive.as_ref().unwrap();
        let row = rect(r.left(), r.top(), r.width(), 50.);
        self.row(
            ui,
            row,
            glyph::FILE_ZIP,
            &path.file_name().unwrap_or_default().to_string_lossy(),
            &path.parent().unwrap_or(path).display().to_string(),
            50.,
        );
        if button(
            ui,
            rect(row.right() - 38., row.top() + 6., 38., 38.),
            glyph::ARROWS_CLOCKWISE,
            "",
            Tone::Border,
        )
        .on_hover_text("Read contents again")
        .clicked()
        {
            self.start(ctx, Action::List);
        }
        if !self.loaded {
            let c = r.center() + vec2(0., 15.);
            let waiting = self.running.is_some();
            symbol(
                ui,
                c - vec2(0., 48.),
                if waiting {
                    glyph::ARCHIVE
                } else {
                    glyph::LOCK_KEY
                },
                42.,
                PURPLE,
            );
            center(
                ui,
                c,
                if waiting {
                    "Reading archive…"
                } else {
                    "Unable to read contents"
                },
                bold(18.),
                INK,
            );
            if !waiting {
                center(
                    ui,
                    c + vec2(0., 28.),
                    "If encrypted, enter the password and try again.",
                    FontId::proportional(14.),
                    SOFT,
                );
                if button(
                    ui,
                    Rect::from_center_size(c + vec2(0., 78.), vec2(150., 38.)),
                    glyph::ARROWS_CLOCKWISE,
                    "Try again",
                    Tone::Soft,
                )
                .clicked()
                {
                    self.start(ctx, Action::List);
                }
            }
            return;
        }
        field(
            ui,
            "search",
            rect(r.left(), r.top() + 61., r.width(), 37.),
            &mut self.search,
            "Filter by file name",
            glyph::MAGNIFYING_GLASS,
            false,
        );
        let list = Rect::from_min_max(r.min + vec2(0., 110.), r.max);
        let filter = self.search.to_lowercase();
        let filtered = (!filter.is_empty()).then(|| {
            self.contents
                .iter()
                .filter(|e| e.name.to_lowercase().contains(&filter))
                .collect::<Vec<_>>()
        });
        let n = filtered.as_ref().map_or(self.contents.len(), Vec::len);
        if n == 0 {
            center(
                ui,
                list.center(),
                if filter.is_empty() {
                    "Empty archive"
                } else {
                    "No matching entries"
                },
                bold(15.),
                SOFT,
            );
        }
        let mut rows = ui.new_child(UiBuilder::new().max_rect(list).id_salt("archive-list"));
        let mut change = None;
        ScrollArea::vertical().show_rows(&mut rows, 41., n, |ui, range| {
            for i in range {
                let item = filtered
                    .as_ref()
                    .map_or_else(|| &self.contents[i], |v| v[i]);
                let (row, _) = ui.allocate_exact_size(vec2(r.width() - 12., 41.), Sense::hover());
                let icon = if item.directory {
                    glyph::FOLDER
                } else if item.encrypted {
                    glyph::LOCK_KEY
                } else {
                    glyph::FILE
                };
                let mut checked = self.selected.contains(&item.name);
                let mut path = item.name.as_str();
                let mut inherited = false;
                while let Some((parent, _)) = path.rsplit_once('/') {
                    if self.selected.contains(parent) {
                        inherited = true;
                        break;
                    }
                    path = parent;
                }
                checked |= inherited;
                let area =
                    Rect::from_center_size(row.left_center() + vec2(11., 0.), vec2(21., 24.));
                let mut cell = ui.new_child(UiBuilder::new().max_rect(area).id_salt(("select", i)));
                if inherited {
                    cell.disable();
                }
                if cell
                    .place(area, Checkbox::without_text(&mut checked))
                    .changed()
                {
                    change = Some((item.name.clone(), checked));
                }
                self.row(
                    ui,
                    Rect::from_min_max(row.min + vec2(31., 0.), row.max),
                    icon,
                    &item.name,
                    "",
                    100.,
                );
                if !item.directory {
                    ui.painter().text(
                        row.right_center(),
                        Align2::RIGHT_CENTER,
                        item.size.map_or_else(|| "—".into(), human),
                        FontId::proportional(13.),
                        SOFT,
                    );
                }
            }
        });
        if let Some((name, checked)) = change {
            if checked {
                let prefix = format!("{name}/");
                self.selected.retain(|s| !s.starts_with(&prefix));
                self.selected.insert(name);
            } else {
                self.selected.remove(&name);
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui, ctx: &Context, r: Rect) {
        let x = r.left() + 23.;
        let w = r.width() - 46.;
        let y = r.top();
        let create = !self.extracting;
        label(
            ui,
            pos2(x, y + 36.),
            if create {
                "Archive settings"
            } else {
                "Extraction settings"
            },
            bold(19.),
            INK,
        );
        let betlog = if create {
            self.format() == Format::Betlog
        } else {
            self.archive
                .as_deref()
                .and_then(|p| Format::from_path(p).ok())
                == Some(Format::Betlog)
        };
        let solid = if create {
            self.solid
        } else {
            self.opened_solid
        };
        if betlog && solid {
            ui.painter().text(
                pos2(x + w, y + 36.),
                Align2::RIGHT_CENTER,
                "CPU · Solid",
                bold(13.),
                PURPLE,
            );
        } else if betlog {
            let mut menu =
                ui.new_child(UiBuilder::new().max_rect(rect(x + w - 88., y + 21., 88., 30.)));
            menu.spacing_mut().interact_size.y = 30.;
            egui::ComboBox::from_id_salt("betlog-device")
                .width(88.)
                .selected_text(match self.device {
                    Device::Auto => "Auto",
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
        } else {
            symbol(
                ui,
                pos2(r.right() - 33., y + 36.),
                glyph::SLIDERS_HORIZONTAL,
                20.,
                SOFT,
            );
        }
        line(ui, x, y + 65., w);
        let step = ((r.height() - 153.) / 4.).min(99.);
        let mut top = y + 90.;
        let f = self.format();
        if create {
            label(ui, pos2(x, top), "Format", bold(14.), INK);
            let mut choice = f;
            let mut menu = ui.new_child(UiBuilder::new().max_rect(rect(x, top + 17., w, 40.)));
            menu.spacing_mut().interact_size.y = 40.;
            menu.spacing_mut().button_padding = vec2(12., 5.);
            let mut selected = egui::text::LayoutJob::default();
            selected.append(
                &f.suffix().to_uppercase(),
                28.,
                TextFormat::simple(TextStyle::Button.resolve(menu.style()), INK),
            );
            let dropdown = egui::ComboBox::from_id_salt("format")
                .width(w)
                .height(380.)
                .selected_text(selected)
                .show_ui(&mut menu, |ui| {
                    ui.set_min_width(w - 16.);
                    ui.spacing_mut().interact_size.y = 28.;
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
            let center = dropdown.response.rect.left_center() + vec2(22., 0.);
            if betlog {
                self.draw_logo(ui, Rect::from_center_size(center, Vec2::splat(22.)));
            } else {
                symbol(ui, center, glyph::FILE_ZIP, 18., SOFT);
            }
            self.change_format(choice);
            top += step;
            if betlog && self.format() == Format::Betlog {
                let toggle = ui.put(
                    rect(x+w-107., top-12., 107., 24.),
                    Checkbox::new(&mut self.solid, "Solid mode"),
                ).on_hover_text("Use 4 MiB Zstandard groups on the CPU. Opening these archives requires UltraZip 0.6.0 or later.");
                if toggle.changed() {
                    self.device = Device::Auto;
                    self.reset_status();
                    if self.solid {
                        self.status = "Solid archives require UltraZip 0.6.0 or later.".into();
                    }
                }
            }
            label(
                ui,
                pos2(x, top),
                if f.lz4() {
                    "Compression device"
                } else {
                    "Compression level"
                },
                bold(14.),
                INK,
            );
            let group = rect(x, top + 17., w, 40.);
            if f.lz4() {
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
                    group.left_center(),
                    if f == Format::Tar {
                        "TAR stores files without compression."
                    } else {
                        "CAB uses MSZIP compression."
                    },
                    FontId::proportional(14.),
                    SOFT,
                );
            } else {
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
            top += step;
        }
        let encrypted = self.contents.iter().any(|entry| entry.encrypted);
        let possible = !create || f.supports_password();
        label(ui, pos2(x, top), "Password", bold(14.), INK);
        let description = if !possible {
            "Unavailable"
        } else if !create && encrypted {
            "Encrypted"
        } else {
            "Optional"
        };
        if cfg!(windows) && ((create && betlog) || (!create && self.auth.required.is_some())) {
            let enabled = !create || self.auth.enabled;
            if button(
                ui,
                rect(x + w - 161., top - 13., 161., 26.),
                glyph::LOCK_KEY,
                if enabled {
                    "Authenticator on"
                } else {
                    "Authenticator…"
                },
                if enabled { Tone::Soft } else { Tone::Plain },
            )
            .on_hover_text("Manage the optional six-digit code and recovery key")
            .clicked()
            {
                self.manage_authenticator();
            }
        } else {
            ui.painter().text(
                pos2(x + w, top),
                Align2::RIGHT_CENTER,
                description,
                FontId::proportional(12.5),
                SOFT,
            );
        }
        if possible {
            let area = rect(x, top + 17., w, 40.);
            let response = field(
                ui,
                "password",
                area,
                &mut self.password,
                if create {
                    "Set a password"
                } else {
                    "Enter password"
                },
                glyph::LOCK_KEY,
                !self.visible,
            );
            if response.changed() {
                self.reset_status();
            }
            if button(
                ui,
                rect(area.right() - 36., area.top() + 4., 32., 32.),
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
            if !create && response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.start(ctx, Action::List);
            }
        } else {
            label(
                ui,
                pos2(x, top + 36.),
                "Use ZIP, RAR, 7z or BETLOG.",
                FontId::proportional(14.),
                SOFT,
            );
        }
        top += step;
        label(
            ui,
            pos2(x, top),
            if create { "Save as" } else { "Extract to" },
            bold(14.),
            INK,
        );
        let area = rect(x, top + 17., w, 40.);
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
            rect(area.right() - 36., area.top() + 4., 32., 32.),
            glyph::FOLDER_OPEN,
            "",
            Tone::Plain,
        )
        .on_hover_text(if create {
            "Choose archive path"
        } else {
            "Choose parent folder"
        })
        .clicked()
        {
            self.browse();
        }
        if !create {
            top += step;
            label(ui, pos2(x, top), "Archive tools", bold(14.), INK);
            let half = (w - 10.) / 2.;
            if button(
                ui,
                rect(x, top + 17., half, 40.),
                glyph::ARROWS_CLOCKWISE,
                "Read list",
                Tone::Border,
            )
            .clicked()
            {
                self.start(ctx, Action::List);
            }
            if button(
                ui,
                rect(x + half + 10., top + 17., half, 40.),
                glyph::SHIELD_CHECK,
                "Test",
                Tone::Border,
            )
            .clicked()
            {
                self.start(ctx, Action::Test);
            }
            let hint = if !self.selected.is_empty() {
                "Selected folders include all their files."
            } else if encrypted {
                "A password is required for locked files."
            } else {
                "Check entries to extract only those files."
            };
            label(
                ui,
                pos2(x, top + 85.),
                hint,
                FontId::proportional(13.),
                SOFT,
            );
        }
        let (icon, title, action) = if create {
            (glyph::PACKAGE, "Create archive", Action::Create)
        } else if !self.selected.is_empty() {
            (glyph::DOWNLOAD_SIMPLE, "Extract selected", Action::Extract)
        } else {
            (glyph::DOWNLOAD_SIMPLE, "Extract all", Action::Extract)
        };
        if button(
            ui,
            rect(x, r.bottom() - 71., w, 48.),
            icon,
            title,
            Tone::Primary,
        )
        .clicked()
        {
            self.start(ctx, action);
        }
    }

    pub(super) fn footer(&mut self, ui: &mut Ui, r: Rect) {
        let y = r.bottom() - 39.;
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
            label(ui, pos2(30., y), desc, bold(14.), PURPLE);
            ui.place(
                rect(195., y - 7., r.width() - 565., 14.),
                ProgressBar::new(fraction).animate(true).fill(PURPLE),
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
                pos2(r.right() - 150., y),
                Align2::RIGHT_CENTER,
                text,
                FontId::proportional(14.),
                SOFT,
            );
            if button(
                ui,
                rect(r.right() - 126., y - 17., 98., 34.),
                glyph::X,
                "Cancel",
                Tone::Border,
            )
            .clicked()
            {
                active.progress.cancel();
            }
        } else if self.status.is_empty() {
            symbol(ui, pos2(41., y), glyph::CHECK_CIRCLE, 19., GREEN);
            label(ui, pos2(59., y), "Ready", FontId::proportional(14.), SOFT);
            let hardware = self
                .gpu
                .as_ref()
                .map(|gpu| {
                    format!(
                        "{}   {gpu}   ·   CUDA for LZ4 and BETLOG",
                        glyph::GRAPHICS_CARD
                    )
                })
                .unwrap_or_else(|| format!("{}   Multithreaded CPU", glyph::CPU));
            ui.painter().text(
                pos2(r.right() - 30., y),
                Align2::RIGHT_CENTER,
                format!("{hardware}      |      v{}", env!("CARGO_PKG_VERSION")),
                FontId::proportional(13.5),
                SOFT,
            );
        } else {
            let (icon, color) = if self.error {
                (glyph::X_CIRCLE, RED)
            } else {
                (glyph::CHECK_CIRCLE, GREEN)
            };
            symbol(ui, pos2(41., y), icon, 20., color);
            let status = rect(59., y - 19., r.width() - 240., 38.);
            ui.painter().with_clip_rect(status).text(
                status.left_center(),
                Align2::LEFT_CENTER,
                &self.status,
                bold(14.),
                color,
            );
            ui.interact(status, Id::new("status"), Sense::hover())
                .on_hover_text(&self.status);
            if let Some(folder) = &self.completed
                && button(
                    ui,
                    rect(r.right() - 161., y - 17., 133., 34.),
                    glyph::FOLDER_OPEN,
                    "Show folder",
                    Tone::Border,
                )
                .clicked()
                && let Err(e) = folder.canonicalize().and_then(open::that)
            {
                self.fail(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
