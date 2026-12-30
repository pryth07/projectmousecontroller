use super::*;

impl MainApp {
    pub(super) fn render_main_tab(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        let colors = self.settings.palette();

        ui.horizontal_wrapped(|ui| {
            ui.heading("Desktop mapping");
            ui.add_space(16.0);
            let mut changed = ui
                .switch(&mut self.settings.shift_enabled, "Shift Layer")
                .changed();
            let old_layer = self.edit_shift;
            if self.settings.shift_enabled {
                if changed && self.settings.shift_bindings.is_empty() {
                    self.settings.shift_bindings = self.settings.bindings.clone();
                    self.edit_shift = true;
                }
                ui.label("Hold");
                changed |= button_picker(ui, "shift_key", &mut self.settings.shift_button);
                ui.separator();
                ui.label("Edit");
                ui.segment(&mut self.edit_shift, false, "Base");
                ui.segment(&mut self.edit_shift, true, "Shift");
                ui.colored_label(
                    colors.accent,
                    if snapshot.shifted {
                        "SHIFT ACTIVE"
                    } else {
                        "BASE ACTIVE"
                    },
                );
            } else {
                self.edit_shift = false;
                ui.label(
                    egui::RichText::new("Hold a button for a second set of mappings")
                        .color(colors.muted)
                        .size(12.0),
                );
            }
            if changed {
                self.apply_live_settings();
            }
            if changed || old_layer != self.edit_shift {
                self.load_target_into_editor();
            }
        });

        // Duplicate Assignment Warning Banner
        let duplicates = self
            .settings
            .for_layer(self.edit_shift)
            .find_duplicate_bindings();
        let active_warnings: Vec<_> = duplicates
            .iter()
            .filter(|d| !d.is_ignored)
            .cloned()
            .collect();
        let ignored_count = duplicates.len().saturating_sub(active_warnings.len());

        if !active_warnings.is_empty() {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for warn in &active_warnings {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Duplicate mapping: \"{}\" is assigned to {}",
                                    warn.action_label,
                                    warn.triggers.join(", ")
                                ))
                                .color(colors.accent)
                                .size(12.0),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .choice("Ignore", true)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        if !self
                                            .settings
                                            .ignored_duplicate_warnings
                                            .contains(&warn.signature)
                                        {
                                            self.settings
                                                .ignored_duplicate_warnings
                                                .push(warn.signature.clone());
                                            self.apply_live_settings();
                                        }
                                    }
                                },
                            );
                        });
                    }
                });
            ui.add_space(6.0);
        } else if ignored_count > 0 {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} duplicate warning(s) ignored.", ignored_count))
                        .color(colors.muted)
                        .size(11.5),
                );
                if ui
                    .small_button("Show Warnings")
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.settings.ignored_duplicate_warnings.clear();
                    self.apply_live_settings();
                }
            });
            ui.add_space(4.0);
        }

        let warned_triggers: std::collections::HashSet<String> = active_warnings
            .iter()
            .flat_map(|w| w.triggers.iter().cloned())
            .collect();

        self.mapping_stage(ui, snapshot, &warned_triggers);
        ui.add_space(10.0);
        // Multi-button Combos / Chords strip
        egui::Frame::NONE
            .fill(colors.panel)
            .stroke(Stroke::new(1.0_f32, colors.line))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Combos")
                            .color(colors.muted)
                            .strong()
                            .size(11.5),
                    );
                    ui.add_space(6.0);

                    let combo_keys: Vec<String> = self
                        .editor_bindings()
                        .keys()
                        .filter(|k| k.contains('+') && !crate::radial::KEYS.contains(&k.as_str()))
                        .cloned()
                        .collect();

                    for key in combo_keys {
                        let is_selected = self.selected_target == EditorTarget::Combo(key.clone());
                        let label = self
                            .editor_bindings()
                            .get(&key)
                            .map(|b| b.display_label())
                            .unwrap_or_default();
                        let txt = format!("{}  :  {}", key, label.to_ascii_uppercase());
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(txt)
                                        .color(if is_selected { colors.ink } else { colors.text })
                                        .strong()
                                        .size(11.0),
                                )
                                .fill(if is_selected {
                                    colors.text
                                } else {
                                    colors.raised
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if is_selected {
                                        colors.text
                                    } else {
                                        colors.line
                                    },
                                )),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.select_target(EditorTarget::Combo(key));
                        }
                    }

                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_combo_text)
                            .desired_width(90.0)
                            .hint_text("e.g. LB+X"),
                    );
                    if ui
                        .motion_button("+ Add combo")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        let key = self.new_combo_text.trim().to_string();
                        if crate::radial::KEYS.contains(&key.as_str()) {
                            self.active_tab = NavTab::Radial;
                            let i = crate::radial::KEYS.iter().position(|k| *k == key).unwrap();
                            self.select_target(EditorTarget::Slot(i));
                        } else if key.contains('+') && !self.editor_bindings().contains_key(&key) {
                            self.settings.editor_map(self.edit_shift, false).insert(
                                key.clone(),
                                BindingConfig::Key {
                                    keys: vec!["Ctrl".to_string(), "C".to_string()],
                                    hold: false,
                                    label: Some("Ctrl + C".to_string()),
                                    hold_duration_ms: None,
                                    show_hold_ring: Some(false),
                                },
                            );
                            self.apply_live_settings();
                            self.select_target(EditorTarget::Combo(key));
                        }
                    }
                });
            });

        ui.add_space(8.0);

        if self.settings.shift_enabled
            && self.selected_target == EditorTarget::Button(self.settings.shift_button)
        {
            ui.label("Reserved for Shift while enabled. Choose another Hold button to edit this binding.");
        } else {
            self.render_action_editor(ui);
        }
    }
}

impl MainApp {
    fn mapping_stage(
        &mut self,
        ui: &mut egui::Ui,
        s: &OverlayState,
        warnings: &std::collections::HashSet<String>,
    ) {
        use XboxButton::*;
        let colors = self.settings.palette();
        let width = ui.available_width();
        let stacked = width < 720.;
        let (area, _) = ui.allocate_exact_size(
            Vec2::new(width, if stacked { 604. } else { 316. }),
            egui::Sense::hover(),
        );
        let scene = Rect::from_min_size(area.min, Vec2::new(width, 316.));
        scenery::coast(ui.painter(), scene, colors, true);
        let diagram_width = if stacked {
            width.min(420.)
        } else {
            width * 0.45
        };
        let diagram = Rect::from_center_size(scene.center(), Vec2::new(diagram_width, 288.));
        let shadow = diagram.center_bottom() - Vec2::Y * 8.;
        ui.painter().add(Shape::ellipse_filled(
            shadow,
            Vec2::new(diagram_width * 0.33, 6.),
            Color32::from_black_alpha(65),
        ));
        ui.scope_builder(egui::UiBuilder::new().max_rect(diagram), |ui| {
            self.render_xbox_controller_diagram(ui, diagram_width, s, warnings);
        });
        for (left, buttons) in [
            (
                true,
                [Select, LB, LT, DPadUp, DPadDown, DPadLeft, DPadRight, LS],
            ),
            (false, [Start, RB, RT, Y, X, B, A, RS]),
        ] {
            let w = if stacked {
                width * 0.5 - 10.
            } else {
                width * 0.26
            };
            let x = if left {
                area.left() + 8.
            } else {
                area.right() - w - 8.
            };
            let y = if stacked {
                scene.bottom() + 4.
            } else {
                scene.top() + 15.
            };
            for (i, btn) in buttons.into_iter().enumerate() {
                let rect = Rect::from_min_size(Pos2::new(x, y + i as f32 * 36.), Vec2::new(w, 34.));
                let resp = ui
                    .interact(rect, ui.id().with(btn), egui::Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if resp.clicked() {
                    self.select_target(EditorTarget::Button(btn));
                }
                let state = s.button_state(btn);
                let selected = self.selected_target == EditorTarget::Button(btn);
                let hover = components::motion(&resp, "hot", resp.hovered() || resp.has_focus());
                let active = components::motion(&resp, "active", selected || state.is_pressed);
                let down = components::motion(
                    &resp,
                    "pressed",
                    state.is_pressed || resp.is_pointer_button_down_on(),
                );
                let p = ui.painter_at(rect);
                p.rect_filled(
                    rect.shrink(down),
                    9,
                    with_alpha(colors.accent, active * 0.23 + hover * 0.16),
                );
                let center = Pos2::new(
                    if left {
                        rect.right() - 22.
                    } else {
                        rect.left() + 22.
                    },
                    rect.center().y,
                );
                let col = if warnings.contains(btn.short_name()) {
                    colors.sky[3]
                } else {
                    colors.text
                };
                let label = self.action_label_for(btn.short_name());
                let mut font = 14.;
                let mut galley = p.layout_no_wrap(label.clone(), FontId::proportional(font), col);
                if galley.size().x > w - 54. {
                    font = (font * (w - 54.) / galley.size().x).max(11.);
                    galley = p.layout_no_wrap(label, FontId::proportional(font), col);
                }
                let start = if left {
                    center.x - 24. - galley.size().x
                } else {
                    center.x + 24.
                };
                p.galley(
                    Pos2::new(start, center.y - galley.size().y * 0.5),
                    galley,
                    col,
                );
                draw_xbox_button(
                    &p,
                    btn,
                    Rect::from_center_size(center, Vec2::splat(25. + hover * 1.5)),
                    &ButtonDrawParams {
                        press_anim: down,
                        fill: theme::mix(colors.text, colors.accent, active),
                        hold_progress: state.hold_progress,
                        show_hold_ring: state.show_hold_ring,
                        analog_value: state.analog_value,
                        ..Default::default()
                    },
                );
            }
        }
    }
}
