use super::*;
use crate::games::{self, Game, Rule, STATE};
use std::sync::mpsc::{channel, Receiver};
use theme::mix;

#[derive(Default)]
pub(super) struct Panel {
    art_key: Option<(Game, bool)>,
    art: Option<egui::TextureHandle>,
    loading: Option<Receiver<egui::ColorImage>>,
    picker: Option<Receiver<Result<Option<PathBuf>, String>>>,
}
impl Panel {
    fn art(&mut self, ctx: &egui::Context, key: Option<(Game, bool)>) {
        if key != self.art_key {
            self.art_key = key.clone();
            self.art = None;
            self.loading = None;
            if let Some((game, online)) = key {
                let (tx, rx) = channel();
                self.loading = Some(rx);
                std::thread::spawn(move || {
                    if let Some(img) = games::load(&game, online) {
                        let _ = tx.send(img);
                    }
                });
            }
        }
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(img) => {
                    self.art = Some(ctx.load_texture("game-art", img, Default::default()));
                    self.loading = None
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
                _ => (),
            }
        }
    }
}
fn overrides(ui: &mut egui::Ui, rule: &mut Rule) -> bool {
    let mut dirty = false;
    for (label, value) in [
        ("Pause mapping", &mut rule.pause),
        ("Hide HUD", &mut rule.hide),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized([105., 24.], egui::Label::new(label));
            for (v, text) in [(None, "Default"), (Some(true), "On"), (Some(false), "Off")] {
                dirty |= ui.segment(value, v, text).changed();
            }
        });
    }
    dirty
}
impl MainApp {
    pub(super) fn game_banner(&mut self, ui: &mut egui::Ui, s: &OverlayState, r: Rect) {
        let c = self.settings.palette();
        let mut state = STATE.lock().unwrap();
        let session = state.session.as_ref();
        let game = session.map(|s| s.game.clone());
        let duration = session.map_or(0, |s| s.since.elapsed().as_secs());
        let focused = session.is_some_and(|s| s.focused);
        self.games
            .art(ui.ctx(), game.clone().map(|g| (g, state.options.artwork)));
        let title = game.as_ref().map_or("Desktop Mode", |g| &g.name);
        let sub = if state.options.enabled {
            "Now Playing"
        } else {
            "Detection off"
        };
        let pill = Rect::from_center_size(r.right_center() - Vec2::X * 66., Vec2::new(118., 28.));
        let left = Rect::from_min_max(r.min, Pos2::new(pill.left() - 3., r.bottom()));
        let info = ui
            .interact(left, ui.id().with("game-info"), egui::Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let toggle = ui
            .interact(pill, ui.id().with("mapping"), egui::Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let p = ui.painter();
        p.rect_filled(r, 10, mix(c.panel, c.accent, 0.09));
        if let Some(art) = &self.games.art {
            egui::Image::new((art.id(), r.size()))
                .corner_radius(10)
                .tint(Color32::from_white_alpha(158))
                .paint_at(ui, r);
        }
        let mut mesh = egui::Mesh::default();
        for (pos, a) in [
            (r.left_top(), 0.99),
            (r.right_top(), 0.04),
            (r.right_bottom(), 0.04),
            (r.left_bottom(), 0.99),
        ] {
            mesh.colored_vertex(pos, with_alpha(c.panel, a));
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(Shape::mesh(mesh));
        let text = p.with_clip_rect(left);
        text.text(
            left.min + Vec2::new(10., 4.),
            Align2::LEFT_TOP,
            sub,
            FontId::proportional(11.),
            c.muted,
        );
        let mut job = egui::text::LayoutJob::simple_singleline(
            title.to_owned(),
            FontId::proportional(14.),
            c.text,
        );
        job.wrap.max_width = left.width() - 12.;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        text.galley(left.min + Vec2::new(10., 18.), p.layout_job(job), c.text);
        let paused = state.policy().0;
        let waiting = games::WAITING.load(Ordering::Relaxed);
        let (label, color) = if state.disabled {
            ("Mapping Disabled", Color32::from_rgb(255, 110, 126))
        } else if !s.controller_connected || s.is_simulation {
            ("Disconnected", c.muted)
        } else if paused {
            ("Mapping Paused", Color32::from_rgb(255, 188, 92))
        } else if waiting {
            ("Center controls", c.muted)
        } else {
            ("Mapping Active", Color32::from_rgb(93, 222, 165))
        };
        let color = if self.settings.theme == StudioTheme::Monochrome {
            c.text
        } else {
            color
        };
        let h = components::motion(&toggle, "mapping", toggle.hovered());
        p.rect_filled(pill, 15, mix(c.base, color, 0.08 + h * 0.12));
        p.rect_stroke(
            pill,
            15,
            Stroke::new(1_f32, with_alpha(color, 0.34 + h * 0.5)),
            egui::StrokeKind::Inside,
        );
        let icon = pill.left_center() + Vec2::X * 13.;
        if paused || waiting {
            for dx in [-2., 2.] {
                p.line_segment(
                    [icon + Vec2::new(dx, -4.), icon + Vec2::new(dx, 4.)],
                    Stroke::new(2_f32, color),
                );
            }
        } else if label == "Disconnected" {
            p.circle_stroke(icon, 3., Stroke::new(1.3_f32, color));
        } else {
            p.add(Shape::convex_polygon(
                vec![
                    icon + Vec2::new(-3., -4.),
                    icon + Vec2::new(4., 0.),
                    icon + Vec2::new(-3., 4.),
                ],
                color,
                Stroke::NONE,
            ));
        }
        p.text(
            pill.center() + Vec2::X * 6.,
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.5),
            c.text,
        );
        if toggle
            .on_hover_text(if state.disabled {
                "Enable mapping"
            } else if paused {
                "Enable mapping for this game"
            } else {
                "Disable mapping until clicked again"
            })
            .clicked()
        {
            if paused && !state.disabled {
                if let Some(g) = &game {
                    let rule = state.options.rules.entry(g.path.clone()).or_default();
                    rule.name = g.name.clone();
                    rule.pause = Some(false);
                    state.save();
                }
            } else {
                state.disabled = !state.disabled;
                state.publish();
            }
        }
        egui::Popup::from_toggle_button_response(&info)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(340.)
            .show(|ui| {
                c.apply(ui);
                ui.strong(title);
                if let Some(g) = &game {
                    ui.weak(format!(
                        "{}  ·  {}h {:02}m {:02}s",
                        if focused { "In focus" } else { "In background" },
                        duration / 3600,
                        duration / 60 % 60,
                        duration % 60
                    ));
                    let mut rule = state
                        .options
                        .rules
                        .get(&g.path)
                        .cloned()
                        .unwrap_or_default();
                    if overrides(ui, &mut rule) {
                        if rule.name.is_empty() {
                            rule.name = g.name.clone()
                        }
                        state.options.rules.insert(g.path.clone(), rule);
                        state.save();
                    }
                } else {
                    ui.weak("Focus a game to see session details.");
                }
                if ui.motion_button("Game settings").clicked() {
                    self.active_tab = NavTab::Games;
                    ui.close();
                }
            });
    }
    pub(super) fn render_games(&mut self, ui: &mut egui::Ui) {
        let c = self.settings.palette();
        let mut state = STATE.lock().unwrap();
        let mut dirty = false;
        if let Some(result) = self.games.picker.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.games.picker = None;
            match result {
                Ok(Some(path)) => {
                    let name = path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    let rule = state
                        .options
                        .rules
                        .entry(games::key(&path.to_string_lossy()))
                        .or_default();
                    if rule.name.is_empty() {
                        rule.name = name;
                    }
                    rule.excluded = false;
                    dirty = true;
                }
                Err(e) => state.error = Some(e),
                _ => (),
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Game detection");
            ui.weak(format!(
                "{} Discord games · {} Steam manifests",
                state.discord_count, state.count
            ));
            if ui
                .add_enabled(
                    !state.downloading,
                    Click::new(
                        if state.downloading {
                            "Refreshing..."
                        } else {
                            "Refresh game database"
                        },
                        false,
                    ),
                )
                .clicked()
            {
                state.rescan = true;
                state.refresh = true;
                self.games.art_key = None;
            }
        });
        ui.add_space(6.);
        if state.offline {
            ui.weak("Refresh failed. Using local data. Orbit will retry automatically.");
        }
        let options = &mut state.options;
        dirty |= ui
            .switch(&mut options.enabled, "Detect games automatically")
            .changed();
        ui.weak("Match foreground games locally. The Discord catalog refreshes weekly while detection is enabled.");
        dirty |= ui
            .switch(&mut options.fullscreen, "Also detect fullscreen apps")
            .changed();
        ui.weak("May include video players. Exclude them below if needed.");
        ui.add_space(12.);
        ui.heading("While a game is in focus");
        dirty |= ui
            .switch(&mut options.pause, "Pause desktop mapping")
            .changed();
        dirty |= ui
            .switch(&mut options.hide, "Hide HUD and link prompts")
            .changed();
        ui.weak(
            "Alt+Tab restores desktop controls after you release buttons and center both sticks.",
        );
        ui.add_space(12.);
        ui.heading("Banner artwork");
        dirty |= ui
            .switch(&mut options.artwork, "Download artwork from Discord")
            .changed();
        ui.weak("Orbit caches images for offline use. Local Steam artwork is also supported.");
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            ui.heading("Game rules");
            if ui
                .add_enabled(
                    self.games.picker.is_none(),
                    Click::new("Add executable", false),
                )
                .clicked()
            {
                let (tx, rx) = channel();
                self.games.picker = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(super::profiles::choose(false, true));
                });
            }
            if let Some(g) = state.session.as_ref().map(|s| s.game.clone()) {
                if !state.options.rules.contains_key(&g.path)
                    && ui.motion_button("Add current game").clicked()
                {
                    state.options.rules.insert(
                        g.path,
                        Rule {
                            name: g.name,
                            ..Default::default()
                        },
                    );
                    dirty = true;
                }
            }
        });
        ui.weak("Rules are saved automatically on this PC. Excluded apps never trigger detection.");
        let mut remove = None;
        for (path, rule) in &mut state.options.rules {
            ui.push_id(path, |ui| {
                ui.add_space(8.);
                egui::Frame::NONE
                    .fill(c.panel)
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            dirty |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut rule.name)
                                        .hint_text("Game name")
                                        .desired_width(190.),
                                )
                                .changed();
                            dirty |= ui.switch(&mut rule.excluded, "Exclude").changed();
                            if ui.motion_button("Remove").clicked() {
                                remove = Some(path.clone());
                            }
                        });
                        ui.weak(path);
                        if !rule.excluded {
                            dirty |= overrides(ui, rule);
                        }
                    });
            });
        }
        if let Some(path) = remove {
            state.options.rules.remove(&path);
            dirty = true;
        }
        if dirty {
            state.save();
        }
        if let Some(error) = &state.error {
            ui.colored_label(c.accent, error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn banner_actions_are_independent() {
        let mut app = MainApp::new(
            AppSettings::default(),
            Arc::new(std::sync::RwLock::new(AppSettings::default())),
            Arc::new(AtomicU64::new(0)),
            OverlayState::new_shared(),
            PathBuf::new(),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let ctx = egui::Context::default();
        let mut frame = |click: Option<Pos2>| {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 400.))),
                ..Default::default()
            };
            if let Some(pos) = click {
                input.events.push(egui::Event::PointerMoved(pos));
                for pressed in [true, false] {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
            }
            ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        app.settings.palette().apply(ui);
                        app.render_shell(ui, &OverlayState::default(), false);
                    });
            })
        };
        frame(None);
        let button = Some(Pos2::new(330., 24.));
        frame(button);
        let disabled = STATE.lock().unwrap().disabled;
        frame(button);
        assert!(disabled);
        assert!(!STATE.lock().unwrap().disabled);
        frame(Some(Pos2::new(180., 24.)));
        frame(None);
        let output = frame(None);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "Game settings" => {
                    Some(t.pos + t.galley.size() / 2.)
                }
                _ => None,
            })
            .expect("game details");
        frame(Some(pos));
        assert_eq!(app.active_tab, NavTab::Games);
    }
}
