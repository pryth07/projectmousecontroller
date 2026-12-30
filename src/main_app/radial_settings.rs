use super::*;

impl MainApp {
    pub(super) fn render_radial_tab(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.palette();
        use crate::radial::{self, KEYS, NAMES};
        ui.heading("Radial menu");
        let mut slot = match self.selected_target {
            EditorTarget::Slot(i) | EditorTarget::Wheel(i) => i,
            _ => 0,
        };
        let mut wheel = matches!(self.selected_target, EditorTarget::Wheel(_));
        let old_layer = self.edit_shift;
        ui.horizontal_wrapped(|ui| {
            ui.segment(&mut wheel, false, "Combo Buttons");
            ui.segment(&mut wheel, true, "Analog Wheel");
            if !wheel && self.settings.shift_enabled {
                ui.separator();
                ui.label("Edit");
                ui.segment(&mut self.edit_shift, false, "Base");
                ui.segment(&mut self.edit_shift, true, "Shift");
            }
        });
        ui.add_space(10.0);
        if wheel {
            let labels = NAMES.map(|name| {
                self.settings
                    .wheel_actions
                    .get(name)
                    .map(BindingConfig::display_label)
                    .unwrap_or_default()
            });
            ui.horizontal(|ui| {
                let side = (ui.available_width() * 0.42).clamp(214.0, 320.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
                // Preview against a contrasting desktop so opacity is visible even on Base.
                ui.painter().rect_filled(rect, 16, theme::mix(colors.base, colors.muted, 0.32));
                if let Some(i) = resp.hover_pos().and_then(|pos| radial::hit(rect, pos, slot)) {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    if resp.clicked() { slot = i; }
                }
                radial::paint(ui.painter(), rect, &radial::Wheel {
                    labels, selected: Some(slot), transparency: self.settings.radial_transparency, ..Default::default()
                }, colors, radial::Layer::Preview);
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 10.0).max(160.0));
                    let mut changed = ui.switch(&mut self.settings.radial_enabled, "Enable Analog Wheel").changed();
                    ui.label("Hold LB + RB and aim with the right stick.");
                    ui.label("Release a bumper to run. Center the stick to cancel.");
                    ui.add_space(10.0);
                    let mut opacity = 100.0 - self.settings.radial_transparency;
                    if ui.add(egui::Slider::new(&mut opacity, 0.0..=100.0)
                        .suffix("%").text("Background opacity")).changed() {
                        self.settings.radial_transparency = 100.0 - opacity;
                        changed = true;
                    }
                    changed |= ui.add(egui::Slider::new(&mut self.settings.radial_size_percent, 25.0..=200.0)
                        .suffix("%").text("Wheel size")).changed();
                    if changed { self.apply_live_settings(); }
                    ui.add_space(12.0);
                    ui.colored_label(colors.accent, NAMES[slot]);
                    ui.label(self.settings.wheel_actions.get(NAMES[slot])
                        .map(BindingConfig::display_label).unwrap_or_else(|| "Empty slot".into()));
                    ui.weak("Click a slice to edit it. Wheel actions run once and are shared across layers.");
                });
            });
        } else {
            ui.label(
                "Hold LB + RB, then press a button. Assigned shortcuts appear on the main HUD.",
            );
            if self.settings.shift_enabled
                && matches!(self.settings.shift_button, XboxButton::LB | XboxButton::RB)
            {
                ui.colored_label(
                    colors.accent,
                    "A bumper is assigned to Shift. Edit Shift to change the active shortcuts.",
                );
            }
            ui.add_space(8.0);
            let bindings = if self.edit_shift {
                &self.settings.shift_bindings
            } else {
                &self.settings.bindings
            };
            let width = (ui.available_width() - 12.0) * 0.5;
            for pair in [[4, 2], [6, 0], [7, 1], [5, 3]] {
                ui.horizontal(|ui| {
                    for i in pair {
                        let label = bindings
                            .get(KEYS[i])
                            .map(BindingConfig::display_label)
                            .unwrap_or_else(|| "Empty".into());
                        let text = format!("{}     {}", KEYS[i], label);
                        if ui
                            .add(Click::new(&text, slot == i).wide(width, 42.0))
                            .clicked()
                        {
                            slot = i;
                        }
                    }
                });
            }
        }
        let target = if wheel {
            EditorTarget::Wheel(slot)
        } else {
            EditorTarget::Slot(slot)
        };
        if self.selected_target != target || self.edit_shift != old_layer {
            self.select_target(target);
        }
        ui.add_space(10.0);
        self.render_action_editor(ui);
    }
}
