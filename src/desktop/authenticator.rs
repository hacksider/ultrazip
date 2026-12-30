use super::*;
use qrcode::{Color, QrCode};
use ultrazip::auth::{self, Enrollment, ProfileId};

#[derive(Default)]
pub(super) struct Settings {
    pub enabled: bool,
    pub required: Option<ProfileId>,
    dialog: Option<Dialog>,
}

impl Settings {
    pub fn open(&self) -> bool {
        self.dialog.is_some()
    }
}

enum Screen {
    Choose(Option<ProfileId>),
    Restore,
    Pair {
        enrollment: Enrollment,
        qr: QrCode,
        saved: bool,
        restoring: bool,
    },
    Verify(ProfileId, Box<Job>),
}

struct Dialog {
    screen: Screen,
    input: Zeroizing<String>,
    error: String,
}

impl Dialog {
    fn new(screen: Screen) -> Self {
        Self {
            screen,
            input: Zeroizing::default(),
            error: String::new(),
        }
    }
}

fn draw_qr(ui: &mut Ui, qr: &QrCode) {
    // Paint whole physical pixels, including the four-module quiet zone.
    let pixels = ui.ctx().pixels_per_point();
    let count = qr.width() + 8;
    let cell = (196. * pixels / count as f32).floor().max(1.) / pixels;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(cell * count as f32), Sense::hover());
    let origin = (rect.min.to_vec2() * pixels).round() / pixels;
    ui.painter().rect_filled(rect, 0, Color32::WHITE);
    for y in 0..qr.width() {
        for x in 0..qr.width() {
            if qr[(x, y)] == Color::Dark {
                let p = origin + vec2((x + 4) as f32, (y + 4) as f32) * cell;
                ui.painter().rect_filled(
                    Rect::from_min_size(p.to_pos2(), Vec2::splat(cell)),
                    0,
                    Color32::BLACK,
                );
            }
        }
    }
}

fn entry(ui: &mut Ui, value: &mut String, recovery: bool) -> bool {
    ui.add_space(9.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
    let response = field(
        ui,
        if recovery {
            "auth-recovery"
        } else {
            "auth-code"
        },
        r,
        value,
        if recovery {
            "Paste the recovery key"
        } else {
            "Six-digit code"
        },
        glyph::LOCK_KEY,
        true,
    );
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

fn actions(ui: &mut Ui, title: &str) -> (bool, bool) {
    ui.add_space(8.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
    let cancel = button(
        ui,
        rect(r.left(), r.top(), 112., 30.),
        "",
        "Cancel",
        Tone::Border,
    )
    .clicked();
    let go = button(
        ui,
        rect(r.left() + 124., r.top(), r.width() - 124., 30.),
        "",
        title,
        Tone::Primary,
    )
    .clicked();
    (cancel, go)
}

impl App {
    pub(super) fn manage_authenticator(&mut self) {
        self.visible = false;
        let active = if self.extracting {
            self.auth.required
        } else {
            auth::current().unwrap_or(None)
        };
        self.auth.dialog = Some(Dialog::new(Screen::Choose(active)));
    }

    pub(super) fn challenge(&mut self, ctx: &Context, job: Job) {
        let id = if job.action == Action::Create {
            auth::current().unwrap_or(None)
        } else {
            self.auth.required
        };
        let Some(id) = id else {
            self.fail("Use Authenticator to set up or restore a profile.");
            return;
        };
        self.auth.dialog = Some(Dialog::new(Screen::Verify(id, Box::new(job))));
        ctx.memory_mut(|m| m.request_focus(Id::new("auth-code")));
    }

    fn pair(&self, recovery: Option<&str>) -> anyhow::Result<Dialog> {
        let enrollment = if let Some(text) = recovery {
            Enrollment::recover(text)?
        } else {
            Enrollment::generate()?
        };
        if self.extracting && self.auth.required != Some(enrollment.id()) {
            anyhow::bail!("This key belongs to a different authenticator profile.");
        }
        let qr = QrCode::new(enrollment.provisioning_uri()?.as_bytes())
            .map_err(|_| anyhow::anyhow!("Cannot display the setup QR code"))?;
        Ok(Dialog::new(Screen::Pair {
            enrollment,
            qr,
            saved: recovery.is_some(),
            restoring: recovery.is_some(),
        }))
    }

    pub(super) fn auth_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.auth.dialog.take() else {
            return;
        };
        let mut cancel = false;
        let mut submit = false;
        let mut restore = false;
        let modal = Modal::new(Id::new("authenticator"))
            .frame(Frame::window(&ctx.style()).inner_margin(14).corner_radius(6))
            .show(ctx, |ui| {
                let pair = matches!(dialog.screen, Screen::Pair{..});
                ui.set_width(if pair {560.} else {382.});
                ui.label(RichText::new("Authenticator").font(bold(16.)));
                ui.add_space(8.);
                let mut enter = false;
                let title = match &mut dialog.screen {
                    Screen::Choose(active) => {
                        if self.extracting {
                            ui.label("This archive requires its password, a matching Windows profile and a code from the authenticator app.");
                        } else {
                            ui.label("Require a six-digit code in addition to your password for this BETLOG archive. You’ll need your recovery key if you change PCs or lose your phone.");
                        }
                        if let Some(id) = active {
                            ui.add_space(8.);
                            ui.colored_label(colors(ui).accent, id.label());
                        }
                        ui.add_space(8.);
                        restore = ui.link("Restore from a recovery key").clicked();
                        if self.extracting {"Done"} else if self.auth.enabled {"Use password only"}
                        else if active.is_some() {"Use Authenticator"} else {"Set up Authenticator"}
                    }
                    Screen::Restore => {
                        ui.label("Enter the recovery key you saved during setup. You’ll be able to pair your phone again. This becomes the default profile for new archives.");
                        enter = entry(ui, &mut dialog.input, true);
                        "Continue"
                    }
                    Screen::Pair {enrollment, qr, saved, restoring} => {
                        // Keep code entry and both actions reachable in short windows.
                        ScrollArea::vertical().max_height(ctx.content_rect().height() - 180.).show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                draw_qr(ui,qr);
                                ui.add_space(9.);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(enrollment.id().label()).font(bold(16.)).color(colors(ui).accent));
                                    ui.add_space(6.);
                                    ui.label("Scan this QR code in Google Authenticator or another time-based code app. If you already paired this profile, look up its current code.");
                                    ui.add_space(8.);
                                    ui.label("Manual setup key");
                                    ui.monospace(enrollment.manual_key().as_str());
                                });
                            });
                            if !*restoring {
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Recovery key").font(bold(15.)));
                                    if ui.link("Copy key").on_hover_text("Copies sensitive information to your clipboard").clicked() {
                                        ctx.copy_text(enrollment.recovery_key().to_string());
                                    }
                                });
                                let key = enrollment.recovery_key();
                                ui.monospace(&key[..53]);
                                ui.monospace(&key[54..]);
                                ui.label("This key is shown once. Keep it separate from your archive and password.");
                                ui.checkbox(saved, "I saved my recovery key in a safe place.");
                            }
                        });
                        enter = entry(ui, &mut dialog.input, false);
                        "Verify and enable"
                    }
                    Screen::Verify(id,_) => {
                        ui.label(format!("Enter the current code for UltraZip {}.", id.label()));
                        enter = entry(ui, &mut dialog.input, false);
                        "Continue"
                    }
                };
                if !dialog.error.is_empty() {
                    ui.colored_label(colors(ui).error, &dialog.error);
                }
                (cancel,submit) = actions(ui,title);
                submit |= enter;
            });
        if cancel || modal.should_close() {
            return;
        }
        if restore {
            dialog = Dialog::new(Screen::Restore);
            ctx.memory_mut(|m| m.request_focus(Id::new("auth-recovery")));
        } else if submit {
            let next = match &dialog.screen {
                Screen::Choose(active) => {
                    if self.extracting {
                        return;
                    }
                    if active.is_some() || self.auth.enabled {
                        self.auth.enabled = !self.auth.enabled;
                        self.reset_status();
                        return;
                    }
                    self.pair(None)
                }
                Screen::Restore => self.pair(Some(&dialog.input)),
                Screen::Pair { saved: false, .. } => Err(anyhow::anyhow!(
                    "Save your recovery key before enabling this profile."
                )),
                Screen::Pair { enrollment, .. } => match enrollment.install(&dialog.input) {
                    Ok(()) => {
                        if !self.extracting {
                            self.auth.enabled = true;
                        }
                        self.reset_status();
                        self.status = format!(
                            "{} is ready. Enter the archive password.",
                            enrollment.id().label()
                        );
                        return;
                    }
                    Err(error) => Err(error),
                },
                Screen::Verify(_, _) => {
                    if dialog.input.len() == 6 && dialog.input.bytes().all(|b| b.is_ascii_digit()) {
                        let Screen::Verify(_, mut job) = dialog.screen else {
                            unreachable!()
                        };
                        job.authenticator = Some(dialog.input);
                        self.submit(ctx, *job);
                        return;
                    }
                    Err(anyhow::anyhow!("Enter all six digits."))
                }
            };
            match next {
                Ok(new) => dialog = new,
                Err(error) => {
                    dialog.error = error.to_string();
                    if !matches!(dialog.screen, Screen::Restore) {
                        dialog.input.zeroize();
                    }
                }
            }
            ctx.memory_mut(|m| {
                m.request_focus(Id::new(if matches!(dialog.screen, Screen::Restore) {
                    "auth-recovery"
                } else {
                    "auth-code"
                }))
            });
        }
        self.auth.dialog = Some(dialog);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enrollment_fits_and_requires_recovery_confirmation() {
        let ctx = Context::default();
        ui::setup(&ctx);
        let mut app = App::default();
        let mut dialog = app.pair(None).unwrap();
        dialog.input = Zeroizing::new("invalid".to_owned());
        app.auth.dialog = Some(dialog);
        let screen = Rect::from_min_size(Pos2::ZERO, MIN_SIZE);
        let draw = |app: &mut App, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.auth_dialog(ctx));
        };
        for _ in 0..3 {
            draw(&mut app, vec![]);
        }
        let bounds = ctx
            .memory(|m| m.area_rect(Id::new("authenticator")))
            .unwrap();
        assert!(screen.contains_rect(bounds), "{bounds:?}");
        ctx.memory_mut(|m| m.request_focus(Id::new("auth-code")));
        draw(
            &mut app,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(
            app.auth
                .dialog
                .unwrap()
                .error
                .starts_with("Save your recovery")
        );
        assert!(!app.auth.enabled);
    }

    #[test]
    fn switching_formats_cannot_drop_the_extra_key() {
        let mut app = App::default();
        app.change_format(Format::Betlog);
        app.auth.enabled = true;
        app.change_format(Format::Zip);
        assert!(app.error);
        assert_eq!(app.format(), Format::Betlog);
        app.auth.enabled = false;
        app.change_format(Format::Zip);
        assert_eq!(app.format(), Format::Zip);
    }
}
