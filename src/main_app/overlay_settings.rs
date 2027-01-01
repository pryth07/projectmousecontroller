use super::*;

impl MainApp {
    pub(super) fn render_overlay_tab(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        let colors = self.settings.palette();
        ui.heading("Overlay");
        ui.horizontal(|ui| {
            ui.segment(&mut self.keyboard_tab, false, "Controller HUD");
            ui.segment(&mut self.keyboard_tab, true, "Virtual keyboard");
        });
        if self.keyboard_tab {
            self.keyboard_panel(ui, snapshot);
            return;
        }
        ui.add_space(8.0);
        let avail_w = ui.available_width();
        let two_cols = avail_w >= 660.0;
        let left_w = if two_cols {
            (avail_w * 0.56).max(300.0)
        } else {
            avail_w
        };
        let right_w = if two_cols {
            (avail_w - left_w - 12.0).max(220.0)
        } else {
            avail_w
        };

        let render_controls = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((left_w - 28.0).max(220.0));
                        ui.label(
                            egui::RichText::new("Controller HUD & link prompt")
                                .color(colors.text)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(6.0);

                        let hover_status = if snapshot.cursor_hovering_link {
                            (
                                "Cursor Link Detection: LINK DETECTED (IDC_HAND)",
                                colors.text,
                            )
                        } else {
                            ("Cursor Link Detection: Normal Pointer", colors.muted)
                        };
                        ui.label(
                            egui::RichText::new(hover_status.0)
                                .color(hover_status.1)
                                .size(12.0),
                        );
                        ui.add_space(8.0);

                        let mut changed = false;

                        use crate::config::HudMode;
                        ui.label(egui::RichText::new("Smart overlay").strong());
                        let cfg = &mut app.settings.overlay;
                        ui.horizontal_wrapped(|ui| {
                            for (mode, label) in [
                                (HudMode::Full, "Full"),
                                (HudMode::Compact, "Compact"),
                                (HudMode::Adaptive, "Adaptive"),
                                (HudMode::AutoHide, "Auto Hide"),
                                (HudMode::OnDemand, "On Demand"),
                            ] {
                                changed |= ui.segment(&mut cfg.hud_mode, mode, label).changed();
                            }
                        });
                        match cfg.hud_mode {
                            HudMode::Full => {
                                ui.weak("Show all controls and combos.");
                            }
                            HudMode::Compact => {
                                ui.weak("Show pressed buttons and active combos only.");
                            }
                            HudMode::Adaptive => {
                                ui.weak("Show mapped buttons and combos matching held buttons.");
                            }
                            HudMode::AutoHide => {
                                changed |= ui
                                    .add(
                                        egui::Slider::new(&mut cfg.idle_seconds, 1.0..=30.0)
                                            .suffix(" s")
                                            .text("Hide after idle"),
                                    )
                                    .changed();
                            }
                            HudMode::OnDemand => {
                                ui.horizontal(|ui| {
                                    ui.label("Show while holding");
                                    changed |= button_picker(ui, "hud_key", &mut cfg.demand_button);
                                });
                                ui.weak("The button still runs its mapped action.");
                            }
                        }
                        ui.separator();
                        let mut visible = snapshot.visible;
                        if ui
                            .switch(&mut visible, "Show Main Controller HUD")
                            .changed()
                        {
                            if let Ok(mut s) = app.overlay_state.write() {
                                s.visible = visible;
                                s.bump_revision();
                            }
                            app.settings.overlay.visible_on_start = visible;
                            changed = true;
                        }

                        changed |= ui
                            .switch(
                                &mut app.settings.overlay.cursor_hover_prompt,
                                "Show prompt over clickable links",
                            )
                            .changed();

                        let mut drag_unlock = snapshot.overlay_drag_unlocked;
                        let esc_relock =
                            drag_unlock && ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if ui
                            .switch(
                                &mut drag_unlock,
                                "Unlock Overlays to Drag Directly on Desktop (Esc to Lock)",
                            )
                            .changed()
                            || esc_relock
                        {
                            if esc_relock {
                                drag_unlock = false;
                            }
                            if let Ok(mut s) = app.overlay_state.write() {
                                s.overlay_drag_unlocked = drag_unlock;
                                s.bump_revision();
                            }
                            if !drag_unlock {
                                changed = true;
                            }
                        }

                        ui.horizontal_wrapped(|ui| {
                            let mut preview_hover = app.demo_force_hover.load(Ordering::Relaxed);
                            if ui
                                .switch(&mut preview_hover, "Preview Link Pop-up")
                                .changed()
                            {
                                app.demo_force_hover.store(preview_hover, Ordering::Relaxed);
                            }

                            let mut preview_hold = snapshot.demo_hold_left_click;
                            if ui.switch(&mut preview_hold, "Simulate Holding A").changed() {
                                if let Ok(mut s) = app.overlay_state.write() {
                                    s.demo_hold_left_click = preview_hold;
                                    s.bump_revision();
                                }
                            }
                        });

                        ui.separator();
                        ui.label(
                            egui::RichText::new("HUD position & size")
                                .color(colors.muted)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(4.0);

                        changed |= ui
                            .add(
                                egui::Slider::new(&mut app.settings.overlay.hud_scale, 0.55..=1.50)
                                    .step_by(0.05)
                                    .fixed_decimals(2)
                                    .suffix("x")
                                    .text("Main HUD Size"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.background_opacity,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Background Opacity"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.horizontal_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("HUD Horizontal (X)"),
                            )
                            .changed();

                        let mut vertical = OverlayRenderer::hud_vertical_percent(
                            &app.settings.overlay,
                            OverlayRenderer::live_hud_size(&app.settings.overlay, snapshot),
                            crate::main_app::desktop_ppp(ui.ctx()),
                        ).round();
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut vertical,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("HUD Vertical (Y)"),
                            )
                            .changed()
                        {
                            app.settings.overlay.vertical_pos = vertical;
                            app.settings.overlay.hud_use_work_area = false;
                            changed = true;
                        }
                        if ui.selectable_label(
                            app.settings.overlay.hud_use_work_area && app.settings.overlay.vertical_pos == 100.,
                            "Auto · Above taskbar",
                        ).on_hover_text("Follow the Windows work area. Move Vertical to 100% to cover the taskbar.").clicked() {
                            app.settings.overlay.hud_use_work_area = true;
                            app.settings.overlay.vertical_pos = 100.;
                            changed = true;
                        }

                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Bottom-Left").clicked() {
                                app.settings.overlay.hud_use_work_area = false;
                                app.settings.overlay.horizontal_pos = 0.0;
                                app.settings.overlay.vertical_pos = 100.0;
                                changed = true;
                            }
                            if ui.small_button("Top-Left").clicked() {
                                app.settings.overlay.hud_use_work_area = false;
                                app.settings.overlay.horizontal_pos = 0.0;
                                app.settings.overlay.vertical_pos = 0.0;
                                changed = true;
                            }
                            if ui.small_button("Top-Right").clicked() {
                                app.settings.overlay.hud_use_work_area = false;
                                app.settings.overlay.horizontal_pos = 100.0;
                                app.settings.overlay.vertical_pos = 0.0;
                                changed = true;
                            }
                            if ui.small_button("Bottom-Right").clicked() {
                                app.settings.overlay.hud_use_work_area = false;
                                app.settings.overlay.horizontal_pos = 100.0;
                                app.settings.overlay.vertical_pos = 100.0;
                                changed = true;
                            }
                        });

                        ui.separator();
                        ui.label(
                            egui::RichText::new("Link prompt position & size")
                                .color(colors.muted)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(4.0);

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_scale,
                                    0.55..=1.60,
                                )
                                .step_by(0.05)
                                .fixed_decimals(2)
                                .suffix("x")
                                .text("Pop-up Size"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_background_opacity,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Pop-up Background Opacity"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_horizontal_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Pop-up Horizontal (X)"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_vertical_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Pop-up Vertical (Y)"),
                            )
                            .changed();

                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Pop-up Bottom-Right").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 100.0;
                                app.settings.overlay.hover_vertical_pos = 100.0;
                                changed = true;
                            }
                            if ui.small_button("Pop-up Bottom-Left").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 0.0;
                                app.settings.overlay.hover_vertical_pos = 100.0;
                                changed = true;
                            }
                            if ui.small_button("Pop-up Top-Right").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 100.0;
                                app.settings.overlay.hover_vertical_pos = 0.0;
                                changed = true;
                            }
                            if ui.small_button("Pop-up Top-Left").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 0.0;
                                app.settings.overlay.hover_vertical_pos = 0.0;
                                changed = true;
                            }
                        });

                        let mut hold_ms = app.settings.overlay.hold_ring_duration_ms as f32;
                        if ui
                            .add(
                                egui::Slider::new(&mut hold_ms, 300.0..=4000.0)
                                    .step_by(50.0)
                                    .suffix(" ms")
                                    .text("Hold Loading Duration"),
                            )
                            .changed()
                        {
                            app.settings.overlay.hold_ring_duration_ms = hold_ms.round() as u64;
                            changed = true;
                        }

                        if ui
                            .small_button("Reset Pop-up Default (Transparent, Bottom-Right)")
                            .clicked()
                        {
                            app.settings.overlay.hover_horizontal_pos = 100.0;
                            app.settings.overlay.hover_vertical_pos = 100.0;
                            app.settings.overlay.hover_scale = crate::config::OverlaySettings::default().hover_scale;
                            app.settings.overlay.hover_background_opacity = 0.0;
                            changed = true;
                        }

                        if changed {
                            app.apply_live_settings();
                        }
                    });
                });
        };

        let render_preview = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((right_w - 28.0).max(190.0));
                        ui.label(
                            egui::RichText::new("Screen position")
                                .color(colors.muted)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(6.0);

                        let canvas_w = ui.available_width().max(180.0);
                        let canvas_h = (canvas_w * 0.56).clamp(130.0, 210.0);
                        let (canvas_rect, canvas_resp) = ui.allocate_exact_size(
                            Vec2::new(canvas_w, canvas_h),
                            egui::Sense::click_and_drag(),
                        );
                        let painter = ui.painter_at(canvas_rect);
                        painter.rect(
                            canvas_rect,
                            CornerRadius::same(6),
                            colors.base,
                            Stroke::new(1.0_f32, colors.line),
                            StrokeKind::Middle,
                        );

                        // Map real overlay sizes proportionally onto the 16:9 mini-screen
                        let [ww, wh] = crate::win_input::primary_screen_size();
                        let [_, top, _, work_h] = crate::win_input::get_work_area();
                        let bottom = canvas_rect.top() + canvas_rect.height() * (top + work_h) as f32 / wh.max(1) as f32;
                        if bottom < canvas_rect.bottom() {
                            painter.rect_filled(Rect::from_min_max(
                                Pos2::new(canvas_rect.left(), bottom), canvas_rect.right_bottom(),
                            ), 3, colors.raised);
                        }
                        let sx = canvas_rect.width() / ww.max(640) as f32;
                        let sy = canvas_rect.height() / wh.max(480) as f32;

                        let hud_real =
                            OverlayRenderer::live_hud_size(&app.settings.overlay, snapshot);
                        let hover_real = OverlayRenderer::compute_hover_size(&app.settings.overlay);

                        let hud_mini_sz = Vec2::new(
                            (hud_real.x * sx).clamp(24.0, canvas_rect.width() * 0.45),
                            (hud_real.y * sy).clamp(38.0, canvas_rect.height() * 0.85),
                        );
                        // Keep the LINK handle readable without clamping every small scale
                        // to the same dimensions.
                        let hover_mini_sz = Vec2::new(
                            24.0 + (hover_real.x - 102.) * sx,
                            12.0 + (hover_real.y - 24.) * sy,
                        );

                        let pad = 6.0;
                        let hud_avail_w = canvas_rect.width() - hud_mini_sz.x;
                        let hud_avail_h = canvas_rect.height() - hud_mini_sz.y;
                        let vertical = OverlayRenderer::hud_vertical_percent(
                            &app.settings.overlay, hud_real, crate::main_app::desktop_ppp(ui.ctx()),
                        );
                        let hud_box = Rect::from_min_size(
                            Pos2::new(
                                canvas_rect.left()
                                    + (app.settings.overlay.horizontal_pos / 100.0) * hud_avail_w,
                                canvas_rect.top() + (vertical / 100.0) * hud_avail_h,
                            ),
                            hud_mini_sz,
                        );

                        let hov_avail_w =
                            (canvas_rect.width() - hover_mini_sz.x - pad * 2.0).max(1.0);
                        let hov_avail_h =
                            (bottom - canvas_rect.top() - hover_mini_sz.y - pad * 2.0).max(1.0);
                        let hover_box = Rect::from_min_size(
                            Pos2::new(
                                canvas_rect.left()
                                    + pad
                                    + (app.settings.overlay.hover_horizontal_pos / 100.0)
                                        * hov_avail_w,
                                canvas_rect.top()
                                    + pad
                                    + (app.settings.overlay.hover_vertical_pos / 100.0)
                                        * hov_avail_h,
                            ),
                            hover_mini_sz,
                        );

                        // Handle dragging HUD or Pop-up box inside mini-canvas
                        let drag_target_id = ui.id().with("mini_canvas_drag_target");
                        if canvas_resp.drag_started() {
                            if let Some(p) = canvas_resp.interact_pointer_pos() {
                                let target = if hover_box.expand(6.0).contains(p) {
                                    1u8
                                } else if hud_box.expand(6.0).contains(p) {
                                    2u8
                                } else {
                                    0u8
                                };
                                ui.data_mut(|d| d.insert_temp(drag_target_id, target));
                            }
                        }
                        if canvas_resp.dragged() {
                            let target = ui.data(|d| d.get_temp::<u8>(drag_target_id)).unwrap_or(0);
                            if let Some(p) = canvas_resp.interact_pointer_pos() {
                                if target == 1 {
                                    let nx =
                                        ((p.x - hover_mini_sz.x * 0.5 - canvas_rect.left() - pad)
                                            / hov_avail_w)
                                            .clamp(0.0, 1.0)
                                            * 100.0;
                                    let ny =
                                        ((p.y - hover_mini_sz.y * 0.5 - canvas_rect.top() - pad)
                                            / hov_avail_h)
                                            .clamp(0.0, 1.0)
                                            * 100.0;
                                    app.settings.overlay.hover_horizontal_pos = nx.round();
                                    app.settings.overlay.hover_vertical_pos = ny.round();
                                    app.apply_live_settings();
                                } else if target == 2 {
                                    let nx =
                                        ((p.x - hud_mini_sz.x * 0.5 - canvas_rect.left())
                                            / hud_avail_w)
                                            .clamp(0.0, 1.0)
                                            * 100.0;
                                    let ny =
                                        ((p.y - hud_mini_sz.y * 0.5 - canvas_rect.top())
                                            / hud_avail_h)
                                            .clamp(0.0, 1.0)
                                            * 100.0;
                                    app.settings.overlay.horizontal_pos = nx.round();
                                    app.settings.overlay.hud_use_work_area = false;
                                    app.settings.overlay.vertical_pos = ny.round();
                                    app.apply_live_settings();
                                }
                            }
                        }

                        if canvas_resp.hovered() {
                            if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                                if hover_box.expand(6.0).contains(p)
                                    || hud_box.expand(6.0).contains(p)
                                {
                                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                                }
                            }
                        }

                        // Draw Main HUD mini block
                        painter.rect(
                            hud_box,
                            CornerRadius::same(4),
                            with_alpha(colors.raised, 0.9),
                            Stroke::new(1.2_f32, colors.text),
                            StrokeKind::Middle,
                        );
                        painter.text(
                            hud_box.center(),
                            Align2::CENTER_CENTER,
                            "HUD",
                            FontId::proportional(9.5),
                            colors.text,
                        );

                        // Draw Link Pop-up mini block
                        painter.rect(
                            hover_box,
                            CornerRadius::same(4),
                            colors.text,
                            Stroke::new(1.0_f32, colors.ink),
                            StrokeKind::Middle,
                        );
                        painter.text(
                            hover_box.center(),
                            Align2::CENTER_CENTER,
                            "LINK",
                            FontId::proportional(8.5),
                            colors.ink,
                        );

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Link prompt preview")
                                .color(colors.muted)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(6.0);

                        let (pv_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 88.0),
                            egui::Sense::hover(),
                        );
                        let pv_painter = ui.painter_at(pv_rect);
                        pv_painter.rect(
                            pv_rect,
                            CornerRadius::same(6),
                            colors.base,
                            Stroke::new(1.0_f32, colors.line),
                            StrokeKind::Middle,
                        );

                        let left_btn = snapshot
                            .hover_link_buttons
                            .left_click
                            .unwrap_or(XboxButton::A);
                        let (is_holding, hold_prog) = app.overlay_renderer.current_hover_progress();
                        let cfg = &app.settings.overlay;
                        let size = OverlayRenderer::compute_hover_size(cfg);
                        let fit = ((pv_rect.width() - 12.) / size.x).min(1.);
                        crate::overlay_app::paint_link_prompt(
                            &pv_painter, Rect::from_center_size(pv_rect.center(), size * fit),
                            left_btn, cfg.hover_scale.clamp(0.55, 1.60) * fit,
                            cfg.hover_background_opacity, if is_holding { 1. } else { 0. },
                            is_holding, hold_prog, snapshot.overlay_drag_unlocked,
                        );
                    });
                });
        };

        if two_cols {
            ui.horizontal(|ui| {
                render_controls(self, ui);
                ui.add_space(12.0);
                render_preview(self, ui);
            });
        } else {
            render_controls(self, ui);
            ui.add_space(10.0);
            render_preview(self, ui);
        }
    }
}

impl MainApp {
    fn keyboard_panel(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        let pal = self.settings.palette();
        let before = self.settings.overlay.keyboard;
        let cfg = &mut self.settings.overlay.keyboard;
        ui.add_space(8.);
        let width = ui.available_width();
        let scene = Vec2::new(width, (width * 0.36).clamp(180., 350.));
        let (area, _) = ui.allocate_exact_size(scene, egui::Sense::hover());
        ui.painter()
            .rect_filled(area, 14, theme::mix(pal.base, pal.muted, 0.38));
        let scale = ((width - 16.) / 860.).min((area.height() - 16.) / 322.)
            * cfg.size.clamp(50., 180.)
            / 180.;
        let size = Vec2::new(860., 322.) * scale;
        let pos = Pos2::new(
            area.center().x - size.x / 2.,
            area.top() + 8. + (area.height() - size.y - 16.) * cfg.vertical.clamp(0., 100.) / 100.,
        );
        snapshot.keyboard.clone().unwrap_or_default().paint(
            ui,
            Rect::from_min_size(pos, size),
            pal,
            *cfg,
            true,
        );
        ui.add_space(10.);
        egui::Frame::NONE.fill(pal.panel).corner_radius(14).inner_margin(14).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui|{
                ui.vertical(|ui|{
                    ui.set_width(300.);
                    ui.strong("Layout");
                    ui.add(egui::Slider::new(&mut cfg.size,50.0..=180.).suffix("%").text("Size"));
                    ui.add(egui::Slider::new(&mut cfg.opacity,0.0..=100.).suffix("%").text("Background opacity"));
                    ui.add(egui::Slider::new(&mut cfg.vertical,0.0..=100.).suffix("%").text("Vertical position"));
                });
                ui.vertical(|ui|{
                    ui.set_width(320.);
                    ui.strong("Typing");
                    ui.switch(&mut cfg.hints,"Show controller shortcuts");
                    ui.switch(&mut cfg.feedback,"Key press animation");
                    ui.add(egui::Slider::new(&mut cfg.repeat_ms,35..=200).suffix(" ms").text("Backspace interval"));
                });
            });
            ui.add_space(6.);
            ui.label("Hold X or select Backspace and hold A to repeat. Lower intervals delete faster.");
            if ui.motion_button("Reset keyboard").clicked(){*cfg=Default::default();}
        });
        if before != *cfg {
            self.apply_live_settings();
            self.status_banner = None;
        }
    }
}
