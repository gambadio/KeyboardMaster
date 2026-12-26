use super::*;

fn short(text: &str, limit: usize) -> String {
    if text.chars().count() > limit {
        format!("{}…", text.chars().take(limit - 1).collect::<String>())
    } else {
        text.to_owned()
    }
}

impl Studio {
    pub(super) fn top_bar(&mut self, ctx: &Context) {
        TopBottomPanel::top("brand")
            .frame(
                Frame::NONE
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(24, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.image((self.logo.id(), vec2(44., 44.)));
                    ui.label(heading("Keyloom", 22.));
                    ui.add_space(12.);
                    ui.separator();
                    ui.add_space(10.);
                    if self.setup.is_some() {
                        ui.label(heading("New keyboard from photo", 16.));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                self.setup = None;
                            }
                        });
                        return;
                    }
                    let mut target = self.lib.selected;
                    ComboBox::from_id_salt("keyboard")
                        .width(190.)
                        .selected_text(heading(short(&self.board().name, 20), 14.))
                        .show_ui(ui, |ui| {
                            for (i, k) in self.lib.keyboards.iter().enumerate() {
                                ui.selectable_value(&mut target, i, short(&k.name, 32));
                            }
                            ui.separator();
                            if ui.button("Rename keyboard…").clicked() {
                                self.open_dialog(Dialog::RenameKeyboard);
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    self.lib.keyboards.len() > 1,
                                    Button::new("Delete keyboard…"),
                                )
                                .clicked()
                            {
                                self.open_dialog(Dialog::DeleteKeyboard);
                                ui.close_menu();
                            }
                        });
                    if target != self.lib.selected {
                        self.lib.selected = target;
                        self.load_keyboard(ctx);
                        self.save();
                    }
                    if ui.add(subtle("+ Add keyboard")).clicked() {
                        self.open_dialog(Dialog::Add);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button("Revert to standard")
                            .on_hover_text("Stop all remapping and keep your layouts")
                            .clicked()
                        {
                            self.revert();
                            self.note("Standard keyboard restored. All custom layouts are saved.");
                        }
                        ui.add_space(6.);
                        ui.label(
                            heading(if self.active { "Active" } else { "Standard" }, 13.)
                                .color(if self.active { TEAL } else { MUTED }),
                        );
                        dot(
                            ui,
                            if self.active {
                                TEAL
                            } else {
                                Color32::from_rgb(148, 166, 161)
                            },
                        );
                    });
                });
            });
    }
    pub(super) fn footer(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("status")
            .frame(
                Frame::NONE
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(24, 5)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.);
                    if self.unsaved && ui.add(subtle("Retry save")).clicked() {
                        self.save();
                    }
                    if let Some((text, failed)) = self.message.clone() {
                        let color = if failed { RED } else { TEAL };
                        if ui.small_button("×").clicked() {
                            self.message = None;
                        }
                        ui.add(Label::new(RichText::new(text).size(13.).color(color)).wrap());
                    } else {
                        dot(ui, TEAL);
                        ui.label(muted(if self.unsaved {
                            "Unsaved changes"
                        } else {
                            "Saved locally"
                        }));
                        if self.setup.is_none() {
                            ui.separator();
                            ui.label(muted(format!(
                                "{} keys    ·    {} custom actions",
                                self.board().keys.len(),
                                self.board()
                                    .current()
                                    .actions
                                    .iter()
                                    .filter(|a| **a != Action::Standard)
                                    .count()
                            )));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(muted(if self.active {
                                RESET_CHORD
                            } else if self.tray.is_some() {
                                if cfg!(target_os = "macos") {
                                    "Close to keep Keyloom in the menu bar"
                                } else {
                                    "Close to keep Keyloom in the tray"
                                }
                            } else {
                                "Minimize to keep Keyloom running"
                            }));
                        });
                    }
                });
            });
    }
    pub(super) fn workspace(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                caption(ui, "Layout");
                ui.horizontal(|ui| {
                    let mut target = self.board().layout;
                    let name = short(&self.board().current().name, 15);
                    ui.scope(|ui| {
                        ui.style_mut().visuals.widgets.inactive.weak_bg_fill = PAPER;
                        ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                        ui.spacing_mut().button_padding = vec2(0., 2.);
                        ComboBox::from_id_salt("layout")
                            .width(120.)
                            .selected_text(heading(name, 26.))
                            .show_ui(ui, |ui| {
                                ui.spacing_mut().button_padding = vec2(10., 5.);
                                for (i, l) in self.board().layouts.iter().enumerate() {
                                    ui.selectable_value(&mut target, i, short(&l.name, 32));
                                }
                                ui.separator();
                                if ui.button("Rename layout…").clicked() {
                                    self.open_dialog(Dialog::RenameLayout);
                                    ui.close_menu();
                                }
                                if ui.button("Reset all actions…").clicked() {
                                    self.open_dialog(Dialog::Reset);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        self.board().layouts.len() > 1,
                                        Button::new("Delete layout…"),
                                    )
                                    .clicked()
                                {
                                    self.open_dialog(Dialog::DeleteLayout);
                                    ui.close_menu();
                                }
                            });
                    });
                    if target != self.board().layout {
                        self.revert();
                        self.lib.board_mut().layout = target;
                        self.select(self.selected);
                        self.save();
                    }
                    ui.add_space(6.);
                    if ui.button("+ New layout").clicked() {
                        self.open_dialog(Dialog::NewLayout);
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.active {
                    ui.label(heading("Active in other apps", 14.).color(TEAL));
                } else if ui.add(primary("Activate layout")).clicked() {
                    if self
                        .board()
                        .mappings()
                        .values()
                        .any(|a| a.script() || matches!(a, Action::Application(_)))
                    {
                        self.open_dialog(Dialog::Activate);
                    } else {
                        self.activate();
                    }
                }
            });
        });
        ui.add_space(12.);
        let height = (ui.available_height() - 154.).max(205.);
        let marked: HashSet<_> = self
            .board()
            .current()
            .actions
            .iter()
            .enumerate()
            .filter(|(_, a)| **a != Action::Standard)
            .map(|(i, _)| i)
            .collect();
        let texture = self
            .photo
            .as_ref()
            .filter(|_| self.photos_on)
            .map(|p| p.id());
        if let Some(i) = board::show(
            ui,
            vec2(ui.available_width(), height),
            &self.board().keys,
            self.board().aspect,
            texture,
            Some(self.selected),
            &marked,
            self.tilt,
        ) {
            self.select(i);
            if self.guide {
                self.recorder = Some(Recorder::new(false));
            }
        }
        ui.horizontal(|ui| {
            dot(ui, TEAL);
            ui.label(muted("Selected"));
            ui.add_space(6.);
            dot(ui, Color32::from_rgb(243, 162, 39));
            ui.label(muted("Custom action"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    Slider::new(&mut self.tilt, 0.0..=50.)
                        .show_value(false)
                        .step_by(1.),
                )
                .on_hover_text("Tilt the 3D keyboard");
                ui.label(muted(format!("Tilt  {:.0}°", self.tilt)));
                if self.photo.is_some() {
                    ui.separator();
                    ui.checkbox(&mut self.photos_on, "Photo");
                }
            });
        });
        ui.add_space(8.);
        Frame::NONE
            .fill(if self.guide { PALE } else { WHITE })
            .corner_radius(12)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(18)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let count = self.board().confirmed();
                let total = self.board().keys.len();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(48., 48.), Sense::hover());
                    let p = ui.painter();
                    p.circle_stroke(r.center(), 20., Stroke::new(4.0_f32, LINE));
                    let f = count as f32 / total as f32;
                    if count > 0 {
                        let points = (0..=60)
                            .map(|i| {
                                r.center()
                                    + Vec2::angled(
                                        std::f32::consts::TAU * (f * i as f32 / 60. - 0.25),
                                    ) * 20.
                            })
                            .collect();
                        p.add(Shape::line(points, Stroke::new(4.0_f32, TEAL)));
                    }
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("{:.0}%", f * 100.),
                        bold(11.),
                        TEAL,
                    );
                    ui.add_space(4.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        let title = if self.guide {
                            format!(
                                "Press {} on your keyboard",
                                short(&self.board().keys[self.selected].label, 12)
                            )
                        } else if count == total {
                            "All keys mapped".into()
                        } else if count == 0 {
                            "Map your keyboard".into()
                        } else {
                            format!("{count} of {total} keys mapped")
                        };
                        ui.label(heading(title, 16.));
                        ui.label(muted(if self.guide {
                            "Click another key to jump ahead."
                        } else if count == total {
                            "Select any key to change its action."
                        } else {
                            "Follow the highlight and press each physical key."
                        }));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.guide {
                            if ui.button("Done").clicked() {
                                self.guide = false;
                                self.recorder = None;
                            }
                            if ui.add(subtle("Skip")).clicked() {
                                self.advance();
                            }
                        } else if ui
                            .add(primary(if count == 0 {
                                "Start mapping"
                            } else if count == total {
                                "Check keys"
                            } else {
                                "Resume mapping"
                            }))
                            .clicked()
                        {
                            self.start_guide();
                        }
                    });
                });
            });
    }
}
