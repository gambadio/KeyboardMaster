use super::*;

impl Studio {
    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        let k = self.board().keys[self.selected].clone();
        caption(ui, "Selected key");
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(66., 58.), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 10, Color32::from_rgb(5, 74, 70));
            let top = r.shrink2(vec2(1., 3.)).translate(vec2(0., -3.));
            p.rect_filled(top, 10, TEAL);
            let text = k.label.chars().take(9).collect::<String>();
            p.text(
                top.center(),
                Align2::CENTER_CENTER,
                &text,
                bold(match text.chars().count() {
                    0..=3 => 22.,
                    4..=6 => 14.,
                    _ => 10.,
                }),
                WHITE,
            );
            ui.add_space(5.);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                ui.label(heading(
                    k.code
                        .map(|c| format!("{}  ·  {c}", crate::code_name(c)))
                        .unwrap_or_else(|| "Not mapped".to_owned()),
                    16.,
                ));
                ui.label(muted(format!(
                    "Key {} of {}",
                    self.selected + 1,
                    self.board().keys.len()
                )));
            });
        });
        ui.add_space(5.);
        if self.recorder.as_ref().is_some_and(|r| !r.shortcut) {
            if self.guide {
                ui.label(heading("Listening for the highlighted key…", 13.).color(TEAL));
            } else {
                ui.label(heading("Press the physical key now…", 14.).color(TEAL));
                if ui.button("Cancel recording").clicked() {
                    self.recorder = None;
                }
            }
        } else if !self.guide {
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [
                            if k.code.is_some() {
                                176.
                            } else {
                                ui.available_width()
                            },
                            36.,
                        ],
                        Button::new(if k.code.is_none() {
                            "Map this key"
                        } else {
                            "Remap physical key"
                        }),
                    )
                    .clicked()
                {
                    self.revert();
                    self.message = None;
                    self.recorder = Some(Recorder::new(false));
                }
                if k.code.is_some()
                    && ui
                        .add(subtle("Clear"))
                        .on_hover_text("Remove this physical binding from all layouts")
                        .clicked()
                {
                    self.revert();
                    self.lib.board_mut().keys[self.selected].code = None;
                    self.save();
                }
            });
        }
        ui.add_space(10.);
        divider(ui);
        ui.add_space(9.);
        if self.guide {
            ui.label(heading("Guided mapping", 18.));
            ui.label(
                "Press the key shown in teal. Keyloom saves the match and highlights the next key.",
            );
            ui.label(muted("Use Skip for special keys your system handles. Choose Done to edit actions. Your progress is saved."));
            return;
        }
        if k.code.is_some_and(remap::is_modifier) {
            ui.label(heading("System modifier", 17.));
            ui.label(muted(
                "Leave this key at Standard so normal shortcuts and lock keys keep working.",
            ));
            if self.board().current().actions[self.selected] != Action::Standard
                && ui.button("Restore standard").clicked()
            {
                self.draft = Action::Standard;
                self.commit_action();
            }
            return;
        }
        caption(ui, "Action");
        ComboBox::from_id_salt("action")
            .width(ui.available_width())
            .selected_text(self.draft.kind())
            .show_ui(ui, |ui| {
                for choice in [
                    Action::Standard,
                    Action::Shortcut(Shortcut::default()),
                    Action::Application(String::new()),
                    Action::Shell(String::new()),
                    Action::AppleScript(String::new()),
                    Action::Disabled,
                ] {
                    let current = choice.kind() == self.draft.kind();
                    if ui.selectable_label(current, choice.kind()).clicked() && !current {
                        self.draft = choice;
                        self.recorder = None;
                    }
                }
            });
        match &mut self.draft {
            Action::Standard => {
                ui.label(muted("Use the key’s normal behavior."));
            }
            Action::Disabled => {
                ui.label(muted("Ignore this key when pressed alone."));
            }
            Action::Shortcut(s) => {
                let listening = self.recorder.as_ref().is_some_and(|r| r.shortcut);
                if s.code != 0 {
                    ui.label(heading(s.label(), 17.).color(TEAL));
                }
                if ui
                    .button(if listening {
                        "Listening…  Click to cancel"
                    } else {
                        "Record shortcut"
                    })
                    .clicked()
                {
                    self.recorder = if listening {
                        None
                    } else {
                        Some(Recorder::new(true))
                    };
                }
            }
            Action::Application(path) => {
                ui.add(
                    TextEdit::singleline(path)
                        .desired_width(f32::INFINITY)
                        .hint_text(if cfg!(target_os = "macos") {
                            "Full path to a .app bundle"
                        } else {
                            "Full path to executable"
                        }),
                );
                if ui.button("Choose application…").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .set_directory(if cfg!(target_os = "macos") {
                            "/Applications"
                        } else {
                            "/usr/bin"
                        })
                        .pick_file()
                    {
                        *path = file.display().to_string();
                    }
                }
            }
            Action::Shell(_) | Action::AppleScript(_) => {
                let apple = matches!(self.draft, Action::AppleScript(_));
                if let Action::Shell(body) | Action::AppleScript(body) = &mut self.draft {
                    ui.add(
                        TextEdit::multiline(body)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(4)
                            .hint_text(if apple {
                                "AppleScript source"
                            } else {
                                "Shell command"
                            }),
                    );
                }
                ui.label(muted(if apple && cfg!(target_os = "macos") {
                    "Only save scripts you trust. macOS may request Automation access."
                } else if apple {
                    "AppleScript requires a macOS backend. You can save this action here."
                } else if cfg!(target_os = "macos") {
                    "Runs as you in /bin/zsh. Only save commands you trust."
                } else {
                    "Runs as you in /bin/sh. Only save commands you trust."
                }));
            }
        }
        if matches!(self.draft, Action::Standard | Action::Shortcut(_)) {
            ui.add_space(10.);
            caption(ui, "Suggested shortcuts");
            self.suggestions(ui, &k.label);
        }
        ui.add_space(9.);
        divider(ui);
        ui.add_space(8.);
        let saved = &self.board().current().actions[self.selected];
        let changed = *saved != self.draft;
        let custom = *saved != Action::Standard;
        if changed && k.code.is_none() {
            ui.label(muted("Map this key above to use the action."));
        }
        if ui
            .add_enabled(
                changed
                    && self.draft.valid()
                    && self.recorder.is_none()
                    && (k.code.is_some() || self.draft == Action::Standard),
                primary("Save action").min_size(vec2(ui.available_width(), 37.)),
            )
            .clicked()
        {
            self.commit_action();
        }
        if custom && ui.add(subtle("Restore standard action")).clicked() {
            self.draft = Action::Standard;
            self.commit_action();
        }
        if changed && ui.add(subtle("Discard edits")).clicked() {
            self.select(self.selected);
        }
    }
    fn commit_action(&mut self) {
        self.revert();
        self.lib.board_mut().current_mut().actions[self.selected] = self.draft.clone();
        self.note("Action saved. Activate the layout to use it in other apps.");
        self.save();
    }
    fn suggestions(&mut self, ui: &mut Ui, label: &str) {
        #[cfg(target_os = "macos")]
        {
            if let Some(rx) = &self.ranking {
                if let Ok(order) = rx.try_recv() {
                    self.ranking = None;
                    self.preferred = order;
                    if self.preferred.is_empty() {
                        self.note("Apple Intelligence unavailable. Showing built-in suggestions.");
                    }
                }
            } else if ui.add(subtle("Suggest with Apple Intelligence")).clicked() {
                self.ranking = Some(suggestions::intelligent(label.to_owned(), ui.ctx().clone()));
            }
            if self.ranking.is_some() {
                ui.spinner();
            }
        }
        let options = suggestions::ranked(label, &self.preferred);
        let w = (ui.available_width() - 9.) / 2.;
        for pair in options[..6].chunks(2) {
            ui.horizontal(|ui| {
                for &i in pair {
                    let a = suggestions::preset(i);
                    let chosen = self.draft == a;
                    let text = heading(suggestions::PRESETS[i].0, 13.).color(if chosen {
                        TEAL
                    } else {
                        INK
                    });
                    if ui
                        .add_sized(
                            [w, 33.],
                            Button::new(text).fill(if chosen { PALE } else { PAPER }),
                        )
                        .on_hover_text(a.summary())
                        .clicked()
                    {
                        self.draft = a;
                        self.recorder = None;
                    }
                }
            });
        }
        ui.menu_button("All shortcuts…", |ui| {
            for i in options {
                let a = suggestions::preset(i);
                if ui
                    .button(format!("{}     {}", suggestions::PRESETS[i].0, a.summary()))
                    .clicked()
                {
                    self.draft = a;
                    self.recorder = None;
                    ui.close_menu();
                }
            }
        });
    }
}
