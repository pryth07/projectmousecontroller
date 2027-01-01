use super::*;
use crate::{config::HudMode, input_mapper::ControllerSnapshot, radial};
use std::{
    sync::{LazyLock, Mutex},
    time::Instant,
};
use XboxButton::*;
mod intro;
pub(crate) static ACTIVE: AtomicBool = AtomicBool::new(false);
pub(crate) static PULSE: AtomicBool = AtomicBool::new(false);
static PAD: LazyLock<Mutex<ControllerSnapshot>> = LazyLock::new(Default::default);
pub(crate) fn capture(snapshot: &ControllerSnapshot) -> bool {
    let active = ACTIVE.load(Ordering::Relaxed);
    if active {
        PAD.lock().unwrap().clone_from(snapshot);
    }
    active
}
const TITLES: [&str; 7] = [
    "Welcome to Orbit",
    "Connect your controller",
    "Learn the basics",
    "Shortcuts & radial menu",
    "Make it yours",
    "Ready for gaming",
    "You're all set",
];
#[derive(Default)]
pub(super) struct Welcome {
    intro: Option<intro::Intro>,
    logo: Option<egui::TextureHandle>,
    start: Option<Instant>,
    replay: bool,
    wizard: bool,
    step: usize,
    entered: Option<(usize, Instant)>,
    backup: Option<AppSettings>,
    options: crate::games::Options,
    tray: bool,
    startup: bool,
    pad: ControllerSnapshot,
    cursor: Option<Pos2>,
    next: bool,
    back: bool,
    done: [bool; 4],
    slice: Option<usize>,
    message: String,
}
impl Welcome {
    pub(super) fn start(&mut self, wizard: bool) {
        *self = Self {
            wizard,
            replay: !wizard,
            ..Default::default()
        };
        ACTIVE.store(true, Ordering::Relaxed);
    }
    pub(super) fn showing(&self) -> bool {
        ACTIVE.load(Ordering::Relaxed)
    }
    pub(super) fn input(&mut self, input: &mut egui::RawInput) {
        if !self.showing() || input.viewport_id != egui::ViewportId::ROOT {
            return;
        }
        let prev = std::mem::replace(&mut self.pad, PAD.lock().unwrap().clone());
        if !input.focused || !self.wizard {
            return;
        }
        let Some(rect) = input.screen_rect else {
            return;
        };
        let new = |b| self.pad.pressed.contains(&b) && !prev.pressed.contains(&b);
        self.next = new(Start);
        let combo = [LB, RB].iter().all(|b| self.pad.pressed.contains(b));
        self.back = new(B) && !combo;
        let [x, y] = self.pad.left_stick;
        if input
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::PointerMoved(_)))
        {
            self.cursor = None;
        }
        let down = self.pad.pressed.contains(&A);
        if x != 0. || y != 0. || down != prev.pressed.contains(&A) {
            let speed = if self.pad.pressed.contains(&RT) {
                220.
            } else {
                830.
            };
            let pos = rect.shrink(2.).clamp(
                self.cursor.unwrap_or(rect.center())
                    + Vec2::new(x, -y) * speed * input.predicted_dt.clamp(0.001, 0.05),
            );
            self.cursor = Some(pos);
            input.events.push(egui::Event::PointerMoved(pos));
            if down != prev.pressed.contains(&A) && (!combo || !down) {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: down,
                    modifiers: Default::default(),
                });
            }
        }
        if self.pad.right_stick[1] != 0. && !(self.step == 3 && combo) {
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::Y * self.pad.right_stick[1] * 10.,
                modifiers: Default::default(),
            });
        }
    }
}
impl MainApp {
    pub(super) fn welcome_screen(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        let mut w = std::mem::take(&mut self.welcome);
        let c = self.settings.palette();
        ui.ctx().request_repaint_after(Duration::from_millis(16));
        if !w.wizard {
            let intro = w.intro.get_or_insert_with(|| intro::Intro::new(ui.ctx()));
            let t = w
                .start
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f32();
            ui.ctx().request_repaint();
            intro.paint(ui, c, t);
            // Fade the composited image, including the incoming ribbon.
            let fade =
                (1. - intro::ease(t / 0.25)).max(intro::ease((t - 3.89) / (intro::END - 3.89)));
            if fade > 0. {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0, with_alpha(c.base, fade));
            }
            if t < intro::END
                && !ui.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.primary_clicked())
                && !w.pad.pressed.contains(&Start)
            {
                self.welcome = w;
                return;
            }
            if w.replay {
                ACTIVE.store(false, Ordering::Relaxed);
                return;
            }
            w.intro = None;
            w.wizard = true;
        }
        if w.backup.is_none() {
            w.backup = Some(self.settings.clone());
            w.options = crate::games::STATE.lock().unwrap().options.clone();
            #[cfg(windows)]
            {
                w.tray = self.desktop.close_to_tray;
                w.startup = self.desktop.startup;
            }
        }
        let bounds = ui.max_rect().shrink2(Vec2::new(24., 16.));
        let mut skip = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut next = std::mem::take(&mut w.next);
        let mut back = std::mem::take(&mut w.back);
        let head = Rect::from_min_size(bounds.min, Vec2::new(bounds.width(), 32.));
        if ui
            .interact(head, egui::Id::new("wizard-drag"), egui::Sense::drag())
            .drag_started()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(head), |ui| {
            ui.horizontal(|ui| {
                ui.strong("Orbit");
                ui.weak(format!("Setup   /   {} of 7", w.step + 1));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    skip |= ui.motion_button("Skip setup").clicked();
                });
            });
        });
        let segment = (bounds.width() + 6.) / 7.;
        for i in 0..7 {
            let k = ui.ctx().animate_bool_with_time(
                egui::Id::new(("setup-progress", i)),
                i <= w.step,
                0.2,
            );
            ui.painter().rect_filled(
                Rect::from_min_size(
                    bounds.min + Vec2::new(i as f32 * segment, 42.),
                    Vec2::new(segment - 6., 4.),
                ),
                2,
                theme::mix(c.line, c.accent, k),
            );
        }
        let foot = Rect::from_min_size(
            bounds.left_bottom() - Vec2::Y * 36.,
            Vec2::new(bounds.width(), 36.),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(foot), |ui| {
            ui.horizontal(|ui| {
                if w.step > 0 {
                    back |= ui.motion_button("Back").clicked();
                }
                if bounds.width() > 710. {
                    ui.weak(
                        "Left stick to move    A to click    B to go back    Start to continue",
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    next |= ui
                        .add(
                            Click::new(
                                if w.step == 6 {
                                    "Launch Orbit"
                                } else {
                                    "Continue"
                                },
                                true,
                            )
                            .wide(122., 32.),
                        )
                        .clicked();
                });
            });
        });
        let body = Rect::from_min_max(
            head.left_bottom() + Vec2::Y * 28.,
            foot.right_top() - Vec2::Y * 12.,
        );
        if w.entered.is_none_or(|(step, _)| step != w.step) {
            w.entered = Some((w.step, Instant::now()));
        }
        let fade = intro::ease(w.entered.unwrap().1.elapsed().as_secs_f32() / 0.22);
        let mut body = body;
        if body.width() > 875. && body.height() > 350. && matches!(w.step, 0 | 2 | 5 | 6) {
            let art = Rect::from_center_size(
                body.right_center() - Vec2::X * (body.width() * 0.23),
                Vec2::new(body.width() * 0.46, body.height().min(440.)),
            );
            body.max.x = art.left() - 28.;
            body.min.y += (body.height() - 430.).max(0.) * 0.45;
            ui.scope_builder(egui::UiBuilder::new().max_rect(art), |ui| {
                ui.set_clip_rect(art);
                ui.multiply_opacity(fade);
                scenery::coast(ui.painter(), art, c, true);
                if w.step == 2 {
                    let mut live = snapshot.clone();
                    if w.pad.connected {
                        live.left_stick = w.pad.left_stick;
                        live.right_stick = w.pad.right_stick;
                        for b in XboxButton::ALL {
                            live.set_button(b, w.pad.pressed.contains(&b), 1., 0.);
                        }
                    }
                    ui.add_space((art.height() - 288.) / 2.);
                    ui.add_enabled_ui(false, |ui| {
                        self.render_xbox_controller_diagram(
                            ui,
                            ui.available_width(),
                            &live,
                            &Default::default(),
                        )
                    });
                } else if w.step == 5 {
                    let r = Rect::from_center_size(art.center(), Vec2::new(art.width() - 64., 76.));
                    ui.painter().rect_filled(r, 12, with_alpha(c.base, 0.92));
                    for (dy, label, size) in
                        [(-15., "Now Playing", 13.), (10., "Path of Exile 2", 20.)]
                    {
                        ui.painter().text(
                            r.left_center() + Vec2::new(16., dy),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(size),
                            c.text,
                        );
                    }
                    ui.painter().text(
                        r.right_center() - Vec2::X * 14.,
                        Align2::RIGHT_CENTER,
                        if w.options.enabled && w.options.pause {
                            "Mapping Paused"
                        } else {
                            "Mapping Active"
                        },
                        FontId::proportional(12.),
                        c.accent,
                    );
                } else {
                    intro::show_logo(ui, c, &mut w.logo);
                }
            });
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            egui::ScrollArea::vertical()
                .id_salt(("setup", w.step))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.multiply_opacity(fade);
                    ui.add_space(10. + (1. - fade) * 8.);
                    ui.label(egui::RichText::new(TITLES[w.step]).size(28.).strong());
                    ui.add_space(12.);
                    self.setup_page(ui, &mut w, snapshot);
                    if !w.message.is_empty() {
                        ui.colored_label(c.accent, &w.message);
                    }
                });
        });
        if let Some(pos) = w.cursor {
            ui.painter().circle_filled(pos, 6., c.accent);
            ui.painter()
                .circle_stroke(pos, 7., Stroke::new(2_f32, c.text));
        }
        if back {
            w.step = w.step.saturating_sub(1);
        } else if next && w.step < 6 {
            w.step += 1;
        } else if skip || next {
            if skip {
                self.settings = w.backup.take().unwrap();
            } else {
                self.save_to_disk();
                if self.unsaved_changes {
                    w.message =
                        "Could not save settings. Check folder permissions or skip setup.".into();
                    self.welcome = w;
                    return;
                }
                let mut games = crate::games::STATE.lock().unwrap();
                games.options = w.options.clone();
                games.save();
                drop(games);
                #[cfg(windows)]
                {
                    if w.startup != self.desktop.startup {
                        self.desktop.set_startup(w.startup);
                    }
                    if w.tray != self.desktop.close_to_tray {
                        self.desktop.set_tray(w.tray);
                    }
                }
                if let Ok(mut s) = self.overlay_state.write() {
                    s.visible = self.settings.overlay.visible_on_start;
                    s.bump_revision();
                }
                self.active_tab = NavTab::Main;
            }
            if let Err(e) =
                std::fs::write(self.settings_path.with_file_name("onboarding.done"), "1")
            {
                self.status_banner = Some((e.to_string(), true));
            }
            PULSE.store(false, Ordering::Relaxed);
            ACTIVE.store(false, Ordering::Relaxed);
            return;
        }
        self.welcome = w;
    }
    fn setup_page(&mut self, ui: &mut egui::Ui, w: &mut Welcome, snapshot: &OverlayState) {
        let colors = self.settings.palette();
        let pad = &w.pad;
        let held = |b| pad.pressed.contains(&b);
        let mut preview = snapshot.clone();
        if pad.connected {
            preview.left_stick = pad.left_stick;
            preview.right_stick = pad.right_stick;
            for b in XboxButton::ALL {
                preview.set_button(b, held(b), if held(b) { 1. } else { 0. }, 0.);
            }
        }
        match w.step {
            0 => {
                ui.label("Control your desktop with a gamepad. Try the controls here without sending shortcuts to Windows.");
                ui.add_space(18.);
                ui.heading("Theme");
                ui.horizontal_wrapped(|ui| {
                    ui.segment(
                        &mut self.settings.theme,
                        StudioTheme::ViceSunset,
                        "Vice Sunset",
                    );
                    ui.segment(
                        &mut self.settings.theme,
                        StudioTheme::Monochrome,
                        "Monochrome",
                    );
                });
                ui.add_space(16.);
                self.interface_size_picker(ui);
                ui.add_space(20.);
                ui.weak("Changes are saved when you launch Orbit. Skip setup to keep your previous settings.");
            }
            1 => {
                if pad.connected {
                    ui.colored_label(
                        colors.accent,
                        format!(
                            "Connected   ·   {}",
                            snapshot.battery.as_deref().unwrap_or("Checking battery...")
                        ),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.motion_button("Test vibration").clicked() {
                            PULSE.store(true, Ordering::Relaxed);
                        }
                        ui.switch(&mut self.settings.wireless_dongle, "Wireless USB dongle");
                    });
                } else {
                    ui.label(
                        "Simulation mode. Connect an XInput controller or continue without one.",
                    );
                }
                ui.weak("Press buttons and move the sticks to see them on the controller.");
                ui.add_enabled_ui(false, |ui| {
                    self.render_xbox_controller_diagram(
                        ui,
                        ui.available_width(),
                        &preview,
                        &Default::default(),
                    )
                });
            }
            2 => {
                ui.label("Try these four actions in any order, or continue whenever you're ready.");
                ui.add_space(12.);
                for (i, (label, hit)) in [
                    (
                        "Move the cursor with the left stick",
                        pad.left_stick != [0.; 2],
                    ),
                    ("Click with A", held(A)),
                    (
                        "Scroll with the right stick",
                        pad.right_stick[1].abs() > 0.2,
                    ),
                    ("Hold RT for precision", held(RT)),
                ]
                .into_iter()
                .enumerate()
                {
                    if hit && !w.done[i] {
                        w.done[i] = true;
                        PULSE.store(true, Ordering::Relaxed);
                    }
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            if w.done[i] {
                                colors.accent
                            } else {
                                colors.muted
                            },
                            if w.done[i] { "Done" } else { "Try it" },
                        );
                        ui.label(label);
                    });
                }
                ui.add_space(16.);
                ui.weak("Default desktop controls");
                ui.label("RB   Right click     ·     B   Back     ·     LT   Fast cursor     ·     D-pad   Arrow keys");
                ui.label("These desktop actions are disabled during setup.");
            }
            3 => {
                ui.label("Hold LB + RB, aim with the right stick, then release the bumpers. Try this practice wheel without launching any actions.");
                let both = held(LB) && held(RB);
                if both {
                    w.slice = radial::direction(pad.right_stick);
                }
                let size = ui.available_width().min(240.);
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                if let Some(pos) = r.hover_pos().filter(|_| !both) {
                    let delta = pos - rect.center();
                    w.slice = radial::direction([delta.x, -delta.y]);
                }
                let wheel = radial::Wheel {
                    labels: [
                        "Copy", "Paste", "Undo", "Redo", "Search", "Mute", "Tab", "Save",
                    ]
                    .map(String::from),
                    selected: w.slice,
                    ..Default::default()
                };
                radial::paint(ui.painter(), rect, &wheel, colors, radial::Layer::Preview);
                ui.label("LB + RB + A is a separate shortcut. Customize both shortcuts and wheel slices in Radial.");
                ui.weak("Use Shift Layer for a second set of bindings, or assign the virtual keyboard to a shortcut for typing.");
            }
            4 => {
                let cfg = &mut self.settings.overlay;
                ui.switch(&mut cfg.visible_on_start, "Show HUD at launch");
                ui.horizontal_wrapped(|ui| {
                    for (mode, label) in [
                        (HudMode::Full, "Full"),
                        (HudMode::Compact, "Compact"),
                        (HudMode::Adaptive, "Adaptive"),
                    ] {
                        ui.segment(&mut cfg.hud_mode, mode, label);
                    }
                });
                ui.add(egui::Slider::new(&mut cfg.hud_scale, 0.55..=1.5).text("HUD size"));
                ui.add(
                    egui::Slider::new(&mut cfg.background_opacity, 0.0..=100.)
                        .text("Background opacity"),
                );
                ui.switch(&mut cfg.cursor_hover_prompt, "Show link prompts");
                ui.add_space(12.);
                if cfg.visible_on_start {
                    let rows = match cfg.hud_mode {
                        HudMode::Compact => 1,
                        HudMode::Adaptive => 3,
                        _ => 5,
                    };
                    let scale = cfg.hud_scale;
                    egui::Frame::NONE
                        .fill(with_alpha(Color32::BLACK, cfg.background_opacity / 100.))
                        .inner_margin(10)
                        .corner_radius(8)
                        .show(ui, |ui| {
                            for text in [
                                "A      LEFT CLICK",
                                "B      BACK",
                                "RB    RIGHT CLICK",
                                "LT    FAST CURSOR",
                                "RT    PRECISION",
                            ]
                            .into_iter()
                            .take(rows)
                            {
                                ui.label(
                                    egui::RichText::new(text)
                                        .size(14. * scale)
                                        .color(Color32::WHITE),
                                );
                            }
                        });
                }
            }
            5 => {
                ui.label("Orbit can pause desktop input while you play. Alt+Tab restores it when you release the buttons and center both sticks.");
                ui.add_space(12.);
                ui.switch(&mut w.options.enabled, "Detect games automatically");
                ui.switch(&mut w.options.pause, "Pause mapping in games");
                ui.switch(&mut w.options.hide, "Hide overlays in games");
                ui.switch(&mut w.options.artwork, "Download artwork from Discord");
                ui.weak("Game matching stays local. The Discord catalog refreshes weekly.");
                ui.add_space(12.);
                #[cfg(windows)]
                {
                    ui.switch(&mut w.startup, "Run at startup");
                    ui.switch(&mut w.tray, "Close to system tray");
                }
            }
            _ => {
                ui.label("Review your choices. You can change them later in Appearance, Overlay, Games and Settings.");
                ui.add_space(16.);
                let on = |b| if b { "On" } else { "Off" };
                for (key, value) in [
                    (
                        "Controller",
                        if pad.connected {
                            "Connected"
                        } else {
                            "Simulation"
                        },
                    ),
                    ("HUD", on(self.settings.overlay.visible_on_start)),
                    ("Game detection", on(w.options.enabled)),
                    ("Pause mapping in games", on(w.options.pause)),
                    ("Run at startup", on(w.startup)),
                    ("Close to tray", on(w.tray)),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_sized([180., 26.], egui::Label::new(key));
                        ui.colored_label(colors.accent, value);
                    });
                }
                ui.weak("Settings → Back in Orbit lets you replay the intro anytime.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn intro_and_pages_render_and_replay_returns_to_settings() {
        let temp = tempfile::tempdir().unwrap();
        let mut app = MainApp::new(
            AppSettings::default(),
            Arc::new(std::sync::RwLock::new(AppSettings::default())),
            Arc::new(AtomicU64::new(0)),
            OverlayState::new_shared(),
            temp.path().join("settings.json"),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let ctx = egui::Context::default();
        app.active_tab = NavTab::Settings;
        let frame = |app: &mut MainApp, size| {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.settings.palette().apply(ui);
                        app.welcome_screen(ui, &OverlayState::default());
                    });
                },
            );
            assert!(!ctx
                .tessellate(output.shapes, output.pixels_per_point)
                .is_empty());
        };
        app.welcome.replay = true;
        for ms in [100, 550, 900, 1600, 1950, 2450, 3050, 3650, 4250] {
            app.welcome.start = Some(Instant::now() - Duration::from_millis(ms));
            frame(&mut app, Vec2::new(1100., 790.));
        }
        assert_eq!(app.active_tab, NavTab::Settings);
        assert!(!app.welcome.wizard);
        assert!(!temp.path().join("onboarding.done").exists());
        app.welcome.wizard = true;
        for size in [Vec2::new(520., 400.), Vec2::new(1100., 790.)] {
            for i in 0..7 {
                app.welcome.step = i;
                app.welcome.entered = Some((i, Instant::now() - Duration::from_secs(1)));
                frame(&mut app, size);
            }
        }
    }
}
