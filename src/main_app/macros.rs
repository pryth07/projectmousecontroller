use super::*;

impl MainApp {
    pub(super) fn render_macro_tab(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.palette();
        ui.heading("Macro studio");
        ui.add_space(8.0);

        let avail_w = ui.available_width();
        let two_cols = avail_w >= 640.0;
        let list_w = if two_cols {
            (avail_w * 0.28).clamp(180.0, 240.0)
        } else {
            avail_w
        };
        let editor_w = if two_cols {
            (avail_w - list_w - 12.0).max(260.0)
        } else {
            avail_w
        };

        let render_list = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((list_w - 24.0).max(140.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Macro List")
                                    .color(colors.text)
                                    .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .motion_button("+ New")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let n = app.settings.macros.len() + 1;
                                        app.settings.macros.push(MacroDefinition {
                                            name: format!("Macro_{}", n),
                                            ..Default::default()
                                        });
                                        app.selected_macro_idx = app.settings.macros.len() - 1;
                                        app.apply_live_settings();
                                    }
                                },
                            );
                        });
                        ui.separator();

                        let mut delete_idx = None;
                        for (idx, m) in app.settings.macros.iter().enumerate() {
                            let active = idx == app.selected_macro_idx;
                            ui.horizontal(|ui| {
                                let resp = ui
                                    .selectable_label(
                                        active,
                                        egui::RichText::new(&m.name).color(if active {
                                            colors.ink
                                        } else {
                                            colors.text
                                        }),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if resp.clicked() {
                                    app.selected_macro_idx = idx;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if app.settings.macros.len() > 1
                                            && ui
                                                .small_button("Del")
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                        {
                                            delete_idx = Some(idx);
                                        }
                                    },
                                );
                            });
                        }
                        if let Some(idx) = delete_idx {
                            app.settings.macros.remove(idx);
                            app.selected_macro_idx = app
                                .selected_macro_idx
                                .min(app.settings.macros.len().saturating_sub(1));
                            app.apply_live_settings();
                        }
                    });
                });
        };

        let render_editor = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((editor_w - 28.0).max(220.0));
                        if let Some(macro_def) = app.settings.macros.get_mut(app.selected_macro_idx) {
                            let mut changed = false;

                            ui.horizontal_wrapped(|ui| {
                                ui.label("Name:");
                                if ui.text_edit_singleline(&mut macro_def.name).changed() {
                                    changed = true;
                                }
                                ui.add_space(8.0);
                                if ui
                                    .switch(&mut macro_def.hold_to_loop, "Hold to Loop")
                                    .changed()
                                {
                                    changed = true;
                                }
                                ui.add_space(6.0);
                                ui.label("Loop:");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut macro_def.loop_count)
                                            .range(1..=99),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });

                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Key:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.new_macro_step_key)
                                        .desired_width(76.0),
                                );
                                if ui.motion_button("+ Key Tap").clicked()
                                    && !app.new_macro_step_key.trim().is_empty()
                                {
                                    macro_def.steps.push(MacroStep::KeyTap {
                                        key: app.new_macro_step_key.trim().to_string(),
                                    });
                                    changed = true;
                                }
                                if ui.motion_button("+ Key Down").clicked()
                                    && !app.new_macro_step_key.trim().is_empty()
                                {
                                    macro_def.steps.push(MacroStep::KeyDown {
                                        key: app.new_macro_step_key.trim().to_string(),
                                    });
                                    changed = true;
                                }
                                if ui.motion_button("+ Key Up").clicked()
                                    && !app.new_macro_step_key.trim().is_empty()
                                {
                                    macro_def.steps.push(MacroStep::KeyUp {
                                        key: app.new_macro_step_key.trim().to_string(),
                                    });
                                    changed = true;
                                }
                                ui.add_space(6.0);
                                ui.add(
                                    egui::DragValue::new(&mut app.new_macro_step_delay)
                                        .range(1..=5000)
                                        .suffix(" ms"),
                                );
                                if ui.motion_button("+ Delay").clicked() {
                                    macro_def.steps.push(MacroStep::DelayMs {
                                        ms: app.new_macro_step_delay,
                                    });
                                    changed = true;
                                }
                            });

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                egui::ComboBox::from_id_salt("macro_mouse_step")
                                    .selected_text(app.new_macro_step_mouse.default_label())
                                    .show_ui(ui, |ui| {
                                        for k in MouseButtonKind::ALL {
                                            ui.selectable_value(
                                                &mut app.new_macro_step_mouse,
                                                k,
                                                k.default_label(),
                                            );
                                        }
                                    });
                                if ui.motion_button("+ Mouse Click").clicked() {
                                    macro_def.steps.push(MacroStep::MouseClick {
                                        button: app.new_macro_step_mouse,
                                    });
                                    changed = true;
                                }
                                if ui.motion_button("Clear Steps").clicked() {
                                    macro_def.steps.clear();
                                    changed = true;
                                }
                            });

                            ui.separator();

                            if macro_def.steps.is_empty() {
                                ui.add_space(16.0);
                                ui.label(
                                    egui::RichText::new(
                                        "No steps configured yet. Add a key, mouse click, or delay above.",
                                    )
                                    .color(colors.muted),
                                );
                            } else {
                                let mut remove_step = None;
                                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                    for (i, step) in macro_def.steps.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!("{:>2}.", i + 1))
                                                    .color(colors.muted),
                                            );
                                            let desc = match step {
                                                MacroStep::KeyTap { key } => {
                                                    format!("Key Tap: {}", key)
                                                }
                                                MacroStep::KeyDown { key } => {
                                                    format!("Key Down: {}", key)
                                                }
                                                MacroStep::KeyUp { key } => {
                                                    format!("Key Up: {}", key)
                                                }
                                                MacroStep::MouseClick { button } => {
                                                    format!(
                                                        "Mouse Click: {}",
                                                        button.default_label()
                                                    )
                                                }
                                                MacroStep::DelayMs { ms } => {
                                                    format!("Delay: {} ms", ms)
                                                }
                                            };
                                            ui.label(desc);
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .small_button("X")
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .clicked()
                                                    {
                                                        remove_step = Some(i);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                });
                                if let Some(idx) = remove_step {
                                    macro_def.steps.remove(idx);
                                    changed = true;
                                }
                            }

                            if changed {
                                app.apply_live_settings();
                            }
                        }
                    });
                });
        };

        if two_cols {
            ui.horizontal(|ui| {
                render_list(self, ui);
                ui.add_space(12.0);
                render_editor(self, ui);
            });
        } else {
            render_list(self, ui);
            ui.add_space(10.0);
            render_editor(self, ui);
        }
    }
}
