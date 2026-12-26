use super::*;
impl Studio {
    pub(super) fn open_dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.guide = false;
        self.recorder = None;
        self.name = match d {
            Dialog::RenameKeyboard => self.board().name.clone(),
            Dialog::RenameLayout => self.board().current().name.clone(),
            Dialog::NewLayout => format!("Layout {}", self.board().layouts.len() + 1),
            _ => format!("Keyboard {}", self.lib.keyboards.len() + 1),
        };
        self.seed = Seed::Blank;
    }
    pub(super) fn show_dialog(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog else { return };

        let frame = Frame::NONE.fill(WHITE).inner_margin(26).corner_radius(16);
        let modal = Modal::new(Id::new("configuration")).frame(frame);
        let response = modal.show(ctx, |ui| self.dialog_contents(ctx, ui, dialog));
        if response.inner || response.should_close() {
            self.dialog = None;
        }
    }
    fn dialog_contents(&mut self, ctx: &Context, ui: &mut Ui, dialog: Dialog) -> bool {
        let mut close = false;
        ui.set_width(398.);
        let (title, button) = match dialog {
            Dialog::Add => ("Add keyboard", "Use template"),
            Dialog::NewLayout => ("New layout", "Create layout"),
            Dialog::RenameKeyboard => ("Rename keyboard", "Save name"),
            Dialog::RenameLayout => ("Rename layout", "Save name"),
            Dialog::DeleteKeyboard => ("Delete this keyboard?", "Delete keyboard"),
            Dialog::DeleteLayout => ("Delete this layout?", "Delete layout"),
            Dialog::Activate => ("Review actions before activating", "Activate layout"),
            Dialog::Reset => ("Reset every action?", "Reset actions"),
        };
        ui.label(heading(title, 22.));
        ui.add_space(6.);
        if dialog == Dialog::Add {
            ui.label("Use a top-down photo to create a 3D keyboard with your real keycaps.");
            if ui
                .add(primary("Take or import a photo").min_size(vec2(ui.available_width(), 42.)))
                .clicked()
            {
                self.revert();
                self.setup = Some(PhotoSetup::new());
                self.message = None;
                close = true;
            }
            ui.add_space(6.);
            divider(ui);
            ui.add_space(6.);
            caption(ui, "Or start with a template");
            ComboBox::from_id_salt("template")
                .width(ui.available_width())
                .selected_text(TEMPLATES[self.template])
                .show_ui(ui, |ui| {
                    for (i, t) in TEMPLATES.iter().enumerate() {
                        ui.selectable_value(&mut self.template, i, *t);
                    }
                });
        }
        let named = matches!(
            dialog,
            Dialog::Add | Dialog::NewLayout | Dialog::RenameKeyboard | Dialog::RenameLayout
        );
        if named {
            ui.label(muted("Name"));
            ui.add(
                TextEdit::singleline(&mut self.name)
                    .char_limit(60)
                    .desired_width(f32::INFINITY),
            );
        }
        match dialog {
            Dialog::NewLayout => {
                ui.radio_value(&mut self.seed, Seed::Blank, "Start with standard keys");
                ui.radio_value(
                    &mut self.seed,
                    Seed::Copy,
                    "Copy actions from the current layout",
                );
                if self
                    .board()
                    .keys
                    .iter()
                    .any(|k| suggestions::function_action(k) != Action::Standard)
                {
                    ui.radio_value(
                        &mut self.seed,
                        Seed::Functions,
                        "Suggest shortcuts for F1 through F12",
                    );
                    if self.seed == Seed::Functions {
                        ui.label(muted("Shortcuts only work after you confirm each physical key and activate this layout."));
                        Grid::new("functions").num_columns(4).show(ui, |ui| {
                            for row in 0..6 {
                                for i in [row, row + 6] {
                                    ui.label(heading(format!("F{}", i + 1), 13.).color(TEAL));
                                    ui.label(suggestions::PRESETS[i].0);
                                }
                                ui.end_row();
                            }
                        });
                    }
                }
            }
            Dialog::DeleteKeyboard => {
                ui.label("This deletes its saved photo, key bindings and all its layouts. This cannot be undone.");
            }
            Dialog::DeleteLayout => {
                ui.label("This permanently deletes the selected layout and its actions.");
            }
            Dialog::Reset => {
                ui.label("All actions in this layout will return to standard. Your key bindings and photo will stay in place.");
            }
            Dialog::Activate => {
                ui.label("These actions run with your permissions when you press their keys. Activate only if you trust them.");
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    for (k, a) in self
                        .board()
                        .keys
                        .iter()
                        .zip(&self.board().current().actions)
                    {
                        if let (
                            Some(code),
                            Action::Shell(s) | Action::AppleScript(s) | Action::Application(s),
                        ) = (k.code, a)
                        {
                            ui.label(heading(
                                format!("{}   ·   {}", crate::code_name(code), a.kind()),
                                14.,
                            ));
                            ui.add(Label::new(RichText::new(s).monospace()).wrap());
                            divider(ui);
                        }
                    }
                });
            }
            _ => {}
        }
        ui.add_space(12.);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut ok = primary(button);
            if matches!(
                dialog,
                Dialog::DeleteKeyboard | Dialog::DeleteLayout | Dialog::Reset
            ) {
                ok = ok.fill(RED);
            }
            if ui
                .add_enabled(!named || !self.name.trim().is_empty(), ok)
                .clicked()
            {
                self.apply_dialog(ctx, dialog);
                close = true;
            }
            if ui.button("Cancel").clicked() {
                close = true;
            }
        });
        close
    }
    fn apply_dialog(&mut self, ctx: &Context, d: Dialog) {
        let name = match d {
            Dialog::NewLayout | Dialog::RenameLayout => distinct_name(
                &self.name,
                self.board()
                    .layouts
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| d == Dialog::NewLayout || *i != self.board().layout)
                    .map(|(_, l)| l.name.as_str()),
            ),
            Dialog::RenameKeyboard => distinct_name(
                &self.name,
                self.lib
                    .keyboards
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.lib.selected)
                    .map(|(_, b)| b.name.as_str()),
            ),
            _ => self.name.trim().to_owned(),
        };
        self.revert();
        match d {
            Dialog::Add => {
                let (keys, aspect) = crate::template(self.template);
                self.add(ctx, name, keys, vec![], aspect);
                return;
            }
            Dialog::NewLayout => {
                let board = self.lib.board_mut();
                let mut layout = Profile::blank(name, board.keys.len());
                match self.seed {
                    Seed::Copy => layout.actions.clone_from(&board.current().actions),
                    Seed::Functions => {
                        layout.actions = board
                            .keys
                            .iter()
                            .map(suggestions::function_action)
                            .collect()
                    }
                    Seed::Blank => {}
                }
                board.layout = board.layouts.len();
                board.layouts.push(layout);
                self.select(self.selected);
            }
            Dialog::RenameKeyboard => self.lib.board_mut().name = name,
            Dialog::RenameLayout => self.lib.board_mut().current_mut().name = name,
            Dialog::DeleteKeyboard => {
                let old = self.lib.keyboards.remove(self.lib.selected);
                self.lib.selected = 0;
                self.load_keyboard(ctx);
                self.save();
                if !self.unsaved {
                    if let Some(path) = old.photo {
                        if let Err(e) = std::fs::remove_file(self.store.0.join(path)) {
                            self.error(format!("Could not delete the photo. {e}"));
                        }
                    }
                }
                return;
            }
            Dialog::DeleteLayout => {
                let b = self.lib.board_mut();
                b.layouts.remove(b.layout);
                b.layout = 0;
                self.select(self.selected);
            }
            Dialog::Reset => {
                self.lib
                    .board_mut()
                    .current_mut()
                    .actions
                    .fill(Action::Standard);
                self.select(self.selected);
            }
            Dialog::Activate => {
                self.activate();
                return;
            }
        }
        self.save();
    }
}
