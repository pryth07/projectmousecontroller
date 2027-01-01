use super::theme::mix;
use super::*;
use egui::{Id, Sense, Ui};

const TABS: [(NavTab, &str); 7] = [
    (NavTab::Main, "Controls"),
    (NavTab::Radial, "Radial"),
    (NavTab::Macro, "Macros"),
    (NavTab::Overlay, "Overlay"),
    (NavTab::Games, "Games"),
    (NavTab::Settings, "Settings"),
    (NavTab::Appearance, "Appearance"),
];

#[derive(Clone, Copy)]
struct Glide {
    from: Rect,
    target: Rect,
    start: f64,
}
impl Glide {
    fn current(self, time: f64) -> (Rect, f32) {
        let t = ((time - self.start) / 0.235).clamp(0., 1.) as f32;
        let k = 1. - (1. - t).powi(3);
        (
            Rect::from_min_max(
                self.from.min.lerp(self.target.min, k),
                self.from.max.lerp(self.target.max, k),
            ),
            k,
        )
    }
}

impl MainApp {
    pub(super) fn render_shell(&mut self, ui: &mut Ui, s: &OverlayState, maximized: bool) {
        let colors = self.settings.palette();
        let bounds = ui.max_rect();
        let compact = bounds.width() < 1210.;
        let header_h = if compact { 98. } else { 70. };
        let head = Rect::from_min_size(bounds.min, Vec2::new(bounds.width(), header_h));
        let title = Pos2::new(
            head.left() + 24.,
            head.top() + if compact { 24. } else { 35. },
        );
        let drag = ui.interact(head, Id::new("studio-title"), Sense::click_and_drag());
        if drag.double_clicked() {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let p = ui.painter().clone();
        let pixels = (36.0 * ui.ctx().pixels_per_point()).round().max(1.) as u32;
        if self
            .logo
            .as_ref()
            .is_some_and(|logo| logo.size()[0] != pixels as usize)
        {
            self.logo = None;
        }
        let logo = self.logo.get_or_insert_with(|| {
            let scaled = crate::icon::raster(pixels);
            let image = egui::ColorImage::from_rgba_premultiplied([pixels as usize; 2], &scaled);
            ui.ctx()
                .load_texture("orbit-logo", image, egui::TextureOptions::LINEAR)
        });
        let logo_rect = Rect::from_center_size(title + Vec2::X * 17., Vec2::splat(36.));
        egui::Image::new((logo.id(), logo_rect.size()))
            .paint_at(ui, logo_rect);
        p.text(
            title + Vec2::X * 45.,
            Align2::LEFT_CENTER,
            crate::APP_NAME,
            FontId::proportional(21.),
            colors.text,
        );
        #[cfg(windows)]
        let tray = self.desktop.tray_ready();
        #[cfg(not(windows))]
        let tray = false;
        for i in 0..3 {
            let c = Pos2::new(head.right() - 27. - 34. * i as f32, title.y);
            let r = ui.interact(
                Rect::from_center_size(c, Vec2::splat(30.)),
                Id::new(("window", i)),
                Sense::click(),
            );
            let h = components::motion(&r, "window", r.hovered());
            let stroke = Stroke::new(1.35_f32, mix(colors.muted, colors.text, h));
            p.rect_filled(
                r.rect,
                8,
                with_alpha(if i == 0 { colors.accent } else { colors.text }, h * 0.2),
            );
            let a = Vec2::splat(4.6);
            match i {
                0 => {
                    for d in [a, Vec2::new(a.x, -a.y)] {
                        p.line_segment([c - d, c + d], stroke);
                    }
                }
                1 => {
                    p.rect_stroke(
                        Rect::from_center_size(c, a * 2.),
                        2,
                        stroke,
                        StrokeKind::Middle,
                    );
                }
                _ => {
                    p.line_segment([c - Vec2::X * 5., c + Vec2::X * 5.], stroke);
                }
            }
            if r.on_hover_text([if tray { "Close to system tray" } else { "Close" }, "Maximize / restore", "Minimize"][i])
                .clicked()
            {
                #[cfg(windows)]
                if i == 0 && self.desktop.hide() {
                    continue;
                }
                ui.ctx().send_viewport_cmd(
                    [
                        ViewportCommand::Close,
                        ViewportCommand::Maximized(!maximized),
                        ViewportCommand::Minimized(true),
                    ][i]
                        .clone(),
                );
            }
        }
        let width = (bounds.width() - 258.).min(310.);
        let banner = Rect::from_min_size(Pos2::new(head.left() + 132., title.y - 21.), Vec2::new(width, 42.));
        self.game_banner(ui, s, banner);
        let nav_w = (bounds.width() - if compact { 22. } else { 580. }).min(690.);
        let nav_c = if compact {
            Pos2::new(bounds.center().x, head.bottom() - 25.)
        } else {
            Pos2::new(bounds.center().x + 164., title.y)
        };
        let track = Rect::from_center_size(nav_c, Vec2::new(nav_w, 41.));
        p.rect(
            track,
            22,
            colors.panel,
            Stroke::new(1_f32, colors.line),
            StrokeKind::Inside,
        );
        let mut left = track.left() + 4.;
        let mut target = track;
        let mut labels = Vec::new();
        for ((tab, label), weight) in TABS.into_iter().zip([1., 0.82, 0.94, 0.96, 0.90, 0.98, 1.30]) {
            let width = (track.width() - 8.) * weight / 6.9;
            let rect =
                Rect::from_min_size(Pos2::new(left, track.top() + 4.), Vec2::new(width, 33.));
            left += width;
            let r = ui
                .interact(rect, Id::new(("nav", label)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if r.clicked() {
                if tab == NavTab::Main
                    && matches!(
                        self.selected_target,
                        EditorTarget::Slot(_) | EditorTarget::Wheel(_)
                    )
                {
                    self.select_target(EditorTarget::Button(XboxButton::A));
                }
                self.active_tab = tab;
            }
            let h = components::motion(&r, "nav", r.hovered() || r.has_focus());
            p.rect_filled(rect, 18, with_alpha(colors.text, h * 0.08));
            labels.push((tab, rect, label, h));
        }
        for &(tab, rect, _, _) in &labels {
            if tab == self.active_tab {
                target = rect;
            }
        }
        let time = ui.input(|i| i.time);
        let key = Id::new("navigation-motion");
        let mut glide = ui.data(|d| d.get_temp::<Glide>(key)).unwrap_or(Glide {
            from: target,
            target,
            start: time - 1.,
        });
        if glide.target != target {
            glide = Glide {
                from: glide.current(time).0,
                target,
                start: time,
            };
        }
        ui.data_mut(|d| d.insert_temp(key, glide));
        let (pill, progress) = glide.current(time);
        if progress < 1. {
            ui.ctx().request_repaint();
        }
        p.rect_filled(pill, 18, colors.accent);
        for (_, rect, label, h) in labels {
            let inside = ((pill.width() * 0.5 - (pill.center().x - rect.center().x).abs()) / 14.)
                .clamp(0., 1.);
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(if nav_w < 520. { 12. } else { 13.5 }),
                mix(mix(colors.muted, colors.text, h), colors.ink, inside),
            );
        }
        p.hline(
            head.x_range(),
            head.bottom(),
            Stroke::new(1_f32, colors.line),
        );
        let foot = Rect::from_min_max(Pos2::new(bounds.left(), bounds.bottom() - 53.), bounds.max);
        let content = Rect::from_min_max(head.left_bottom(), foot.right_top());
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            ui.set_clip_rect(content);
            egui::ScrollArea::vertical()
                .id_salt(("page", self.active_tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.multiply_opacity(0.45 + 0.55 * progress);
                    ui.add_space(16. + (1. - progress) * 7.);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(if compact { 14 } else { 24 }, 0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            match self.active_tab {
                                NavTab::Main => self.render_main_tab(ui, s),
                                NavTab::Radial => self.render_radial_tab(ui),
                                NavTab::Macro => self.render_macro_tab(ui),
                                NavTab::Overlay => self.render_overlay_tab(ui, s),
                                NavTab::Games => self.render_games(ui),
                                NavTab::Settings => self.render_settings_tab(ui),
                                NavTab::Appearance => self.render_appearance(ui),
                            }
                            ui.add_space(18.);
                        });
                });
        });
        p.hline(foot.x_range(), foot.top(), Stroke::new(1_f32, colors.line));
        let narrow = bounds.width() < 680.;
        let version_width = if narrow { 101. } else { 143. };
        let version_rect = Rect::from_center_size(
            foot.left_center() + Vec2::X * (12. + version_width / 2.),
            Vec2::new(version_width, 41.),
        );
        self.updates.footer(ui, version_rect, colors, narrow);
        let dot = foot.left_center() + Vec2::X * (version_width + 29.);
        let (status, color) = if !s.controller_connected {
            ("Disconnected", colors.muted)
        } else if s.is_simulation {
            ("Simulation", colors.accent)
        } else {
            (
                if self.settings.wireless_dongle {
                    "Wireless 2.4 GHz"
                } else {
                    "Connected"
                },
                if self.settings.theme == StudioTheme::Monochrome {
                    colors.text
                } else {
                    Color32::from_rgb(91, 224, 206)
                },
            )
        };
        p.circle_filled(dot, 4., color);
        p.text(
            dot + Vec2::X * 12.,
            Align2::LEFT_CENTER,
            status,
            FontId::proportional(13.),
            colors.text,
        );
        let reading = s.power.label(s.battery.as_deref());
        let battery = reading
            .as_deref()
            .filter(|_| s.controller_connected && !s.is_simulation);
        if let Some(level) = battery {
            let percent = level
                .strip_prefix("Battery ")
                .map(|s| s.trim_start_matches('~'))
                .and_then(|s| s.strip_suffix('%'))
                .and_then(|s| s.parse::<u8>().ok());
            let low = matches!(level, "Battery low" | "Battery empty")
                || percent.is_some_and(|p| p <= 20);
            let color = if low { colors.accent } else { colors.text };
            let origin = dot + Vec2::X * 126.;
            let cell = Rect::from_center_size(origin + Vec2::X * 10., Vec2::new(21., 12.));
            p.rect_stroke(cell, 3, Stroke::new(1_f32, color), StrokeKind::Inside);
            p.rect_filled(
                Rect::from_center_size(origin + Vec2::X * 22., Vec2::new(2., 6.)),
                1,
                color,
            );
            let bars = match level {
                "Battery full" => 3,
                "Battery medium" => 2,
                "Battery low" => 1,
                _ if percent.is_some() => match percent.unwrap_or_default() {
                    0 => 0,
                    1..=33 => 1,
                    34..=66 => 2,
                    _ => 3,
                },
                _ => 0,
            };
            for i in 0..bars {
                p.rect_filled(
                    Rect::from_center_size(
                        origin + Vec2::X * (5. + i as f32 * 5.),
                        Vec2::new(4., 7.),
                    ),
                    1,
                    color,
                );
            }
            if level == "Wireless" || level == "Battery unavailable" {
                p.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    "?",
                    FontId::proportional(11.),
                    color,
                );
            }
            if bounds.width() > 760. {
                p.text(
                    origin + Vec2::X * 30.,
                    Align2::LEFT_CENTER,
                    level,
                    FontId::proportional(12.),
                    color,
                );
            }
            ui.interact(cell.expand(4.), Id::new("battery"), egui::Sense::hover())
                .on_hover_text(if s.power.estimated() {
                    "Estimated from connected time. Calibrate in Settings."
                } else if percent.is_some() {
                    "Reported by Windows Gaming Input. USB receivers may report a fixed value."
                } else {
                    level
                });
        }
        let message = if let Some((msg, _)) = &self.status_banner {
            msg.clone()
        } else {
            format!(
                "{} Hz     /     {:.0} px/s",
                self.settings.poll_rate_hz, s.effective_cursor_speed
            )
        };
        if bounds.width() > if battery.is_some() { 815. } else { 695. } {
            let area = Rect::from_min_max(
                foot.min + Vec2::X * if battery.is_some() { 462. } else { 315. },
                foot.max - Vec2::X * 315.,
            );
            p.with_clip_rect(area).text(
                area.left_center(),
                Align2::LEFT_CENTER,
                message,
                FontId::proportional(12.5),
                colors.muted,
            );
        }
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(foot.shrink2(Vec2::new(24., 7.)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                let label = if self.unsaved_changes {
                    "Save changes *"
                } else {
                    "Save settings"
                };
                if ui.add(Click::new(label, true).wide(132., 33.)).clicked() {
                    self.save_to_disk();
                }
                if ui.motion_button(if narrow { "Reset" } else { "Reset defaults" }).clicked() {
                    self.edit_shift = false;
                    self.theme_editor = None;
                    self.settings = AppSettings {
                        custom_themes: std::mem::take(&mut self.settings.custom_themes),
                        ..Default::default()
                    };
                    self.apply_live_settings();
                    self.load_target_into_editor();
                    self.status_banner =
                        Some(("Defaults restored. Save to keep them.".into(), false));
                }
            },
        );
        if !maximized {
            let grip = Rect::from_min_size(foot.max - Vec2::splat(17.), Vec2::splat(17.));
            let resize = ui
                .interact(grip, Id::new("resize"), Sense::drag())
                .on_hover_cursor(CursorIcon::ResizeNwSe);
            if resize.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(
                    egui::ResizeDirection::SouthEast,
                ));
            }
            for d in [5., 9.] {
                let c = foot.max - Vec2::splat(5.);
                p.line_segment(
                    [c - Vec2::X * d, c - Vec2::Y * d],
                    Stroke::new(1_f32, colors.muted),
                );
            }
        }
    }
}
