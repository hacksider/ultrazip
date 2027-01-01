use super::*;

pub(super) enum Protection {
    Names,
    // Listing this archive does not validate a password. Remember a member
    // that can be checked without extracting anything to disk.
    Contents(String),
}

pub(super) struct Prompt {
    pub action: Action,
    input: Zeroizing<String>,
    error: Option<&'static str>,
    focus: bool,
}

impl App {
    pub(super) fn busy(&self) -> bool {
        #[cfg(windows)]
        if self.dragging.is_some() || self.resolving_drop.is_some() || self.preferences.is_some() {
            return true;
        }
        self.running.is_some()
            || self.auth.open()
            || self.confirmation.is_some()
            || self.unlock.is_some()
    }

    pub(super) fn ask_password(&mut self, ctx: &Context, action: Action, retry: bool) {
        self.password.zeroize();
        self.session_password.zeroize();
        self.visible = false;
        self.reset_status();
        self.unlock = Some(Prompt {
            action,
            input: Zeroizing::default(),
            error: retry.then_some("Incorrect password or damaged archive. Try again."),
            focus: true,
        });
        ctx.request_repaint();
    }

    pub(super) fn password_dialog(&mut self, ctx: &Context) {
        let Some(mut prompt) = self.unlock.take() else {
            return;
        };
        let title = match prompt.action {
            Action::List => "Open archive",
            Action::Mount => "Mount as drive",
            Action::Extract => "Extract",
            Action::Test => "Test archive",
            Action::Create => unreachable!(),
        };
        let mut cancel = false;
        let mut submit = false;
        let modal = Modal::new(Id::new("unlock-archive"))
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(16)
                    .corner_radius(6),
            )
            .show(ctx, |ui| {
                ui.set_width(344.);
                ui.label(RichText::new("Enter password").font(bold(16.)));
                if let Some(name) = self.archive.as_deref().and_then(Path::file_name) {
                    let name = name.to_string_lossy();
                    ui.add(Label::new(name.as_ref()).truncate())
                        .on_hover_text(name.as_ref());
                }
                ui.add_space(6.);
                let (area, _) = ui.allocate_exact_size(vec2(344., 30.), Sense::hover());
                // The first modal layout pass is invisible and can surrender focus.
                if prompt.focus {
                    ctx.memory_mut(|m| m.request_focus(Id::new("unlock-password")));
                    prompt.focus = ui.is_sizing_pass();
                }
                let edit = field(
                    ui,
                    "unlock-password",
                    area,
                    &mut prompt.input,
                    "Archive password",
                    glyph::LOCK_KEY,
                    true,
                );
                if edit.changed() {
                    prompt.error = None;
                }
                if let Some(message) = prompt.error {
                    ui.colored_label(colors(ui).error, message);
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
                    glyph::LOCK_OPEN,
                    title,
                    Tone::Primary,
                )
                .clicked()
                    || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            });
        if cancel || modal.should_close() {
            self.status = "Password entry cancelled.".into();
            return;
        }
        if submit {
            if !prompt.input.is_empty() {
                self.password = prompt.input;
                self.start(ctx, prompt.action);
                return;
            }
            prompt.error = Some("Enter the archive password to continue.");
            prompt.focus = true;
        }
        self.unlock = Some(prompt);
    }
}
