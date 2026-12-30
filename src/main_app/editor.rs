use super::*;

impl MainApp {
    pub(super) fn render_action_editor(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.palette();
        let wheel = matches!(self.selected_target, EditorTarget::Wheel(_));
        let radial = wheel || matches!(self.selected_target, EditorTarget::Slot(_));
        let key = self.selected_target.trigger_key();
        let focus_multiplier = self.settings.cursor.focus_multiplier;
        let fast_multiplier = self.settings.cursor.fast_multiplier;
        let target_title = self.selected_target.display_name();
        let is_combo = matches!(self.selected_target, EditorTarget::Combo(_));

        egui::Frame::NONE
            .fill(colors.panel)
            .stroke(Stroke::new(1.0_f32, colors.line))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Top inspector header: badge + title + HUD Label + Hold Ring + Unbind (wrapped cleanly!)
                ui.horizontal_wrapped(|ui| {
                    if let EditorTarget::Button(btn) = self.selected_target {
                        let (badge_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                        draw_xbox_button(
                            ui.painter(),
                            btn,
                            badge_rect,
                            &ButtonDrawParams {
                                active_double_ring: true,
                                ..Default::default()
                            },
                        );
                        ui.add_space(4.0);
                    }

                    ui.label(
                        egui::RichText::new(target_title)
                            .color(colors.text)
                            .strong()
                            .size(13.5),
                    );

                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("HUD Label:")
                            .color(colors.muted)
                            .size(12.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.custom_label_buf).desired_width(140.0),
                    );
                    if !wheel {
                        ui.switch(&mut self.custom_hold_ring, "Hold ring");
                    }

                    if ui
                        .motion_button(if wheel { "Apply Label" } else { "Apply label" })
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(binding) = self
                            .settings
                            .editor_map(self.edit_shift, wheel)
                            .get_mut(&key)
                        {
                            let lbl = (!self.custom_label_buf.trim().is_empty())
                                .then(|| self.custom_label_buf.trim().to_string());
                            match binding {
                                BindingConfig::Mouse {
                                    label,
                                    show_hold_ring,
                                    ..
                                }
                                | BindingConfig::Key {
                                    label,
                                    show_hold_ring,
                                    ..
                                }
                                | BindingConfig::HoldModifierTap {
                                    label,
                                    show_hold_ring,
                                    ..
                                }
                                | BindingConfig::Macro {
                                    label,
                                    show_hold_ring,
                                    ..
                                } => {
                                    *label = lbl;
                                    *show_hold_ring = Some(self.custom_hold_ring);
                                }
                                BindingConfig::CursorSpeed { label, .. }
                                | BindingConfig::Keyboard { label }
                                | BindingConfig::ToggleOverlay { label } => {
                                    *label = lbl;
                                }
                            }
                            self.apply_live_settings();
                        }
                    }

                    if ui
                        .motion_button(if is_combo { "Delete Combo" } else { "Unbind" })
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.settings
                            .editor_map(self.edit_shift, wheel)
                            .remove(&key);
                        self.apply_live_settings();
                        if is_combo {
                            self.select_target(EditorTarget::Button(XboxButton::A));
                        } else {
                            self.load_target_into_editor();
                        }
                    }
                });

                ui.add_space(8.0);

                // Segmented Mode Selector
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Action")
                            .color(colors.muted)
                            .strong()
                            .size(11.5),
                    );
                    ui.add_space(6.0);
                    for (mode, label) in [
                        (ActionEditorMode::Mouse, "Mouse"),
                        (ActionEditorMode::Key, "Key / Shortcut"),
                        (ActionEditorMode::Macro, "Macro"),
                        (
                            ActionEditorMode::System,
                            if radial { "System" } else { "Speed / System" },
                        ),
                    ] {
                        if ui.choice(label, self.editor_mode == mode).clicked() {
                            self.editor_mode = mode;
                        }
                    }
                });

                ui.add_space(8.0);

                // Focused Editor Content
                egui::Frame::NONE
                    .fill(colors.base)
                    .stroke(Stroke::new(1.0_f32, colors.line))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.editor_mode {
                            ActionEditorMode::Mouse => {
                                ui.horizontal_wrapped(|ui| {
                                    for kind in MouseButtonKind::ALL {
                                        ui.radio_value(
                                            &mut self.mouse_kind,
                                            kind,
                                            kind.default_label(),
                                        );
                                    }
                                    ui.add_space(10.0);
                                    if !wheel {
                                        ui.switch(&mut self.mouse_hold, "Hold while pressed");
                                    }
                                    ui.add_space(10.0);
                                    if ui
                                        .choice("Apply Mouse", true)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.settings.editor_map(self.edit_shift, wheel).insert(
                                            key.clone(),
                                            BindingConfig::Mouse {
                                                button: self.mouse_kind,
                                                hold: !wheel && self.mouse_hold,
                                                label: Some(
                                                    self.mouse_kind.default_label().to_string(),
                                                ),
                                                hold_duration_ms: None,
                                                show_hold_ring: Some(self.custom_hold_ring),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                });
                            }
                            ActionEditorMode::Key => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.switch(&mut self.combo_ctrl, "Ctrl");
                                    ui.switch(&mut self.combo_alt, "Alt");
                                    ui.switch(&mut self.combo_shift, "Shift");
                                    ui.switch(&mut self.combo_win, "Win");
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Key:").color(colors.muted).size(12.0),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.combo_main_key)
                                            .desired_width(96.0),
                                    );
                                    ui.add_space(6.0);
                                    if wheel {
                                        self.combo_hold_mode = 0;
                                    } else {
                                        egui::ComboBox::from_id_salt("combo_mode")
                                            .selected_text(match self.combo_hold_mode {
                                                0 => "Tap",
                                                1 => "Hold",
                                                _ => "Hold Mod + Tap Key",
                                            })
                                            .width(148.0)
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut self.combo_hold_mode,
                                                    0,
                                                    "Tap",
                                                );
                                                ui.selectable_value(
                                                    &mut self.combo_hold_mode,
                                                    1,
                                                    "Hold",
                                                );
                                                ui.selectable_value(
                                                    &mut self.combo_hold_mode,
                                                    2,
                                                    "Hold Mod + Tap Key",
                                                );
                                            });
                                    }
                                    ui.add_space(8.0);
                                    if ui
                                        .choice("Apply Key", true)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let mut mods = Vec::new();
                                        if self.combo_ctrl {
                                            mods.push("Ctrl".to_string());
                                        }
                                        if self.combo_alt {
                                            mods.push("Alt".to_string());
                                        }
                                        if self.combo_shift {
                                            mods.push("Shift".to_string());
                                        }
                                        if self.combo_win {
                                            mods.push("Win".to_string());
                                        }
                                        let main_k = self.combo_main_key.trim().to_string();

                                        let new_binding = if self.combo_hold_mode == 2
                                            && !mods.is_empty()
                                            && !main_k.is_empty()
                                        {
                                            let lbl =
                                                format!("{} (Hold) + {}", mods.join("+"), main_k);
                                            BindingConfig::HoldModifierTap {
                                                hold_keys: mods,
                                                tap_keys: vec![main_k],
                                                label: Some(lbl),
                                                hold_duration_ms: None,
                                                show_hold_ring: Some(true),
                                            }
                                        } else {
                                            if !main_k.is_empty() {
                                                mods.push(main_k);
                                            }
                                            if mods.is_empty() {
                                                mods.push("Esc".to_string());
                                            }
                                            let hold = self.combo_hold_mode == 1;
                                            let lbl = if hold {
                                                format!("{} (Hold)", mods.join(" + "))
                                            } else {
                                                mods.join(" + ")
                                            };
                                            BindingConfig::Key {
                                                keys: mods,
                                                hold,
                                                label: Some(lbl),
                                                hold_duration_ms: None,
                                                show_hold_ring: Some(self.custom_hold_ring),
                                            }
                                        };
                                        self.settings
                                            .editor_map(self.edit_shift, wheel)
                                            .insert(key.clone(), new_binding);
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                });
                            }
                            ActionEditorMode::Macro => {
                                ui.horizontal_wrapped(|ui| {
                                    if self.settings.macros.is_empty() {
                                        ui.label(
                                            egui::RichText::new("No macros defined yet.")
                                                .color(colors.muted),
                                        );
                                    } else {
                                        egui::ComboBox::from_id_salt("bind_macro_select")
                                            .selected_text(&self.selected_macro_to_bind)
                                            .width(180.0)
                                            .show_ui(ui, |ui| {
                                                for m in &self.settings.macros {
                                                    ui.selectable_value(
                                                        &mut self.selected_macro_to_bind,
                                                        m.name.clone(),
                                                        &m.name,
                                                    );
                                                }
                                            });
                                        if ui
                                            .choice("Assign Macro", true)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            let name = self.selected_macro_to_bind.clone();
                                            self.settings
                                                .editor_map(self.edit_shift, wheel)
                                                .insert(
                                                    key.clone(),
                                                    BindingConfig::Macro {
                                                        macro_name: name.clone(),
                                                        label: Some(format!("Macro: {}", name)),
                                                        hold_duration_ms: None,
                                                        show_hold_ring: Some(true),
                                                    },
                                                );
                                            self.apply_live_settings();
                                            self.load_target_into_editor();
                                        }
                                    }
                                    ui.add_space(10.0);
                                    if ui
                                        .motion_button("Open Macro Studio")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.active_tab = NavTab::Macro;
                                    }
                                });
                            }
                            ActionEditorMode::System => {
                                ui.horizontal_wrapped(|ui| {
                                    if !radial
                                        && ui
                                            .motion_button("Focus Mode (0.5x)")
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                    {
                                        self.settings.editor_map(self.edit_shift, wheel).insert(
                                            key.clone(),
                                            BindingConfig::CursorSpeed {
                                                mode: SpeedKind::Focus,
                                                multiplier: focus_multiplier,
                                                label: Some(format!(
                                                    "Focus ({:.1}x)",
                                                    focus_multiplier
                                                )),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                    if !radial
                                        && ui
                                            .motion_button("Fast Cursor (2.0x)")
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                    {
                                        self.settings.editor_map(self.edit_shift, wheel).insert(
                                            key.clone(),
                                            BindingConfig::CursorSpeed {
                                                mode: SpeedKind::Fast,
                                                multiplier: fast_multiplier,
                                                label: Some(format!(
                                                    "Fast ({:.1}x)",
                                                    fast_multiplier
                                                )),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                    if ui.motion_button("Virtual keyboard").clicked() {
                                        self.settings.editor_map(self.edit_shift, wheel).insert(
                                            key.clone(),
                                            BindingConfig::Keyboard { label: None },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                    if ui
                                        .motion_button("Toggle Overlay")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.settings.editor_map(self.edit_shift, wheel).insert(
                                            key.clone(),
                                            BindingConfig::ToggleOverlay {
                                                label: Some("Toggle Overlay".to_string()),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                });
                            }
                        }
                    });
            });
    }
}
