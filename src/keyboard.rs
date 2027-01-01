use crate::{
    input_mapper::ControllerSnapshot,
    main_app::Palette,
    overlay_state::{SharedOverlayState, XboxButton},
    win_input,
};
use egui::{Align2, FontId, Pos2, Rect, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub size: f32,
    pub opacity: f32,
    pub vertical: f32,
    pub repeat_ms: u32,
    pub hints: bool,
    pub feedback: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            size: 100.,
            opacity: 88.,
            vertical: 96.,
            repeat_ms: 75,
            hints: true,
            feedback: true,
        }
    }
}
impl Options {
    pub fn alpha(self) -> u8 {
        (self.opacity.clamp(0., 100.) * 255. / 100.).round() as u8
    }
}
const ROWS: [&[&str]; 5] = [
    &[
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "0",
        "-",
        "=",
        "Backspace",
    ],
    &[
        "Tab", "q", "w", "e", "r", "t", "y", "u", "i", "o", "p", "[", "]", "\\",
    ],
    &[
        "Shift", "a", "s", "d", "f", "g", "h", "j", "k", "l", ";", "'", "Enter",
    ],
    &[
        "\x60", "z", "x", "c", "v", "b", "n", "m", ",", ".", "/", "Left", "Right",
    ],
    &["Esc", "@", "Space", "_", ":", "Close"],
];
fn weight(key: &str) -> f32 {
    match key {
        "Backspace" => 2.6,
        "Enter" => 2.1,
        "Tab" => 1.45,
        "Shift" | "Close" => 1.75,
        "Space" => 7.5,
        "Esc" => 1.5,
        _ => 1.,
    }
}
fn span(row: usize, col: usize) -> (f32, f32) {
    let keys = ROWS[row];
    let sum = |keys: &[&str]| keys.iter().map(|k| weight(k)).sum::<f32>();
    let total = sum(keys);
    (sum(&keys[..col]) / total, weight(keys[col]) / total)
}
fn center(row: usize, col: usize) -> f32 {
    let (x, w) = span(row, col);
    x + w / 2.
}
fn character(key: &str, shift: bool) -> char {
    let ch = key.as_bytes()[0] as char;
    if !shift {
        return ch;
    }
    let normal = "1234567890-=[]\\;'\x60,./";
    let shifted = "!@#$%^&*()_+{}|:\"~<>?";
    normal
        .find(ch)
        .map(|i| shifted.as_bytes()[i] as char)
        .unwrap_or_else(|| ch.to_ascii_uppercase())
}
#[derive(Clone, Debug, Default)]
pub struct Keyboard {
    row: usize,
    col: usize,
    shift: bool,
    direction: (i32, i32),
    delay: f32,
    repeating: bool,
    repeat_left: f32,
    press: Option<(&'static str, std::time::Instant)>,
}
impl Keyboard {
    fn move_cursor(&mut self, dir: (i32, i32)) {
        if dir.1 != 0 {
            let x = center(self.row, self.col);
            self.row = (self.row as i32 + dir.1).rem_euclid(ROWS.len() as i32) as usize;
            self.col = (0..ROWS[self.row].len())
                .min_by(|&a, &b| {
                    (center(self.row, a) - x)
                        .abs()
                        .total_cmp(&(center(self.row, b) - x).abs())
                })
                .unwrap();
        } else {
            self.col = (self.col as i32 + dir.0).rem_euclid(ROWS[self.row].len() as i32) as usize;
        }
    }
    fn backspace(&mut self, held: bool, dt: f32, interval: u32) -> bool {
        if !held {
            self.repeating = false;
            return false;
        }
        if !self.repeating {
            self.repeating = true;
            self.repeat_left = 0.38;
            return true;
        }
        self.repeat_left -= dt;
        if self.repeat_left > 0. {
            return false;
        }
        self.repeat_left = interval.clamp(35, 200) as f32 / 1000.;
        true
    }
    pub fn update(
        &mut self,
        s: &ControllerSnapshot,
        prev: &HashSet<XboxButton>,
        dt: f32,
        send: bool,
        opt: Options,
    ) -> bool {
        use XboxButton::*;
        let down = |b| s.pressed.contains(&b);
        let tap = |b| down(b) && !prev.contains(&b);
        if tap(B) {
            return true;
        }
        let [x, y] = s.left_stick;
        let dir = if down(DPadUp) {
            (0, -1)
        } else if down(DPadDown) {
            (0, 1)
        } else if down(DPadLeft) {
            (-1, 0)
        } else if down(DPadRight) {
            (1, 0)
        } else if x.abs().max(y.abs()) < 0.5 {
            (0, 0)
        } else if x.abs() > y.abs() {
            (x.signum() as i32, 0)
        } else {
            (0, -y.signum() as i32)
        };
        self.delay -= dt;
        if dir != (0, 0) && (dir != self.direction || self.delay <= 0.) {
            self.move_cursor(dir);
            self.delay = if dir != self.direction { 0.36 } else { 0.105 };
        }
        self.direction = dir;

        let selected = ROWS[self.row][self.col];
        let deleting =
            down(X) || (down(A) && selected == "Backspace" && (tap(A) || self.repeating));
        let key = if self.backspace(deleting, dt, opt.repeat_ms) {
            Some("Backspace")
        } else if tap(A) && selected != "Backspace" {
            Some(selected)
        } else {
            [
                (Y, "Shift"),
                (RB, "Space"),
                (Start, "Enter"),
                (LB, "Tab"),
                (LT, "Left"),
                (RT, "Right"),
            ]
            .into_iter()
            .find(|(btn, _)| tap(*btn))
            .map(|(_, key)| key)
        };
        if let Some(key) = key {
            self.press = Some((key, std::time::Instant::now()));
            match key {
                "Close" => return true,
                "Shift" => self.shift = !self.shift,
                _ if send && key.len() == 1 => {
                    win_input::type_character(character(key, self.shift))
                }
                _ if send => {
                    if let Some(spec) = win_input::parse_key_name(key) {
                        win_input::tap_keys(&[spec]);
                    }
                }
                _ => {}
            }
        }
        false
    }

    pub fn paint(&self, ui: &egui::Ui, rect: Rect, pal: Palette, opt: Options, preview: bool) {
        let p = ui.painter_at(rect);
        let scale = rect.width() / 860.;
        if preview {
            p.rect_filled(rect, 16, pal.base.gamma_multiply(opt.alpha() as f32 / 255.));
        }
        let text = |x, y, label: &str, size, color, align| {
            p.text(
                rect.min + Vec2::new(x, y) * scale,
                align,
                label,
                FontId::proportional(size * scale),
                color,
            );
        };
        text(20., 22., "Keyboard", 17., pal.text, Align2::LEFT_CENTER);
        if opt.hints {
            text(
                840.,
                22.,
                "D-pad / LS   Move      A   Type      B   Close",
                14.,
                pal.text,
                Align2::RIGHT_CENTER,
            );
        }
        for (row, keys) in ROWS.iter().enumerate() {
            for (col, &key) in keys.iter().enumerate() {
                let active = (row, col) == (self.row, self.col);
                let (x, w) = span(row, col);
                let pulse = if opt.feedback {
                    self.press
                        .filter(|(k, _)| *k == key)
                        .map_or(0., |(_, start)| {
                            (1. - start.elapsed().as_secs_f32() / 0.16).max(0.).powi(2)
                        })
                } else {
                    0.
                };
                let r = Rect::from_min_size(
                    rect.min + Vec2::new(18. + 830. * x, 45. + 53. * row as f32) * scale,
                    Vec2::new(830. * w - 6., 47.) * scale,
                )
                .shrink(2.5 * scale * pulse);
                let special = key.len() > 1;
                let fill = if active {
                    pal.accent
                } else if special {
                    pal.raised
                } else {
                    pal.panel
                };
                let ink = if active { pal.ink } else { pal.text };
                let radius = (8. * scale).round() as u8;
                p.rect_filled(r.translate(Vec2::Y * scale * 1.5), radius, pal.line);
                p.rect_filled(
                    r,
                    radius,
                    crate::button_renderer::lerp_color_alpha(
                        fill,
                        if active { pal.ink } else { pal.accent },
                        pulse * 0.48,
                        1.,
                    ),
                );
                if key == "Shift" && self.shift {
                    p.circle_filled(r.left_center() + Vec2::X * 9. * scale, 3. * scale, ink);
                }
                let hint = match key {
                    "Shift" => "Y",
                    "Backspace" => "X",
                    "Space" => "RB",
                    "Tab" => "LB",
                    "Enter" => "Start",
                    "Left" => "LT",
                    "Right" => "RT",
                    "Close" => "B",
                    _ => "",
                };
                let label = if special {
                    key.to_string()
                } else {
                    character(key, self.shift).to_string()
                };
                let show = opt.hints && !hint.is_empty();
                p.text(
                    r.center() - Vec2::Y * (if show { 7. * scale } else { 0. }),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(if special { 15. * scale } else { 20. * scale }),
                    ink,
                );
                if show {
                    p.text(
                        r.center() + Vec2::Y * 11. * scale,
                        Align2::CENTER_CENTER,
                        hint,
                        FontId::proportional(11. * scale),
                        if active { pal.ink } else { pal.muted },
                    );
                }
            }
        }
    }
}
pub fn viewport(ctx: &egui::Context, state: SharedOverlayState, pal: Palette, opt: Options) {
    const TITLE: &str = "Orbit Typing Panel";
    let id = ViewportId::from_hash_of("controller_keyboard");
    let open = state.read().is_ok_and(|s| s.keyboard.is_some());
    #[cfg(windows)]
    if !open {
        win_input::hide_keyboard_background();
    }
    let [x, y, w, h] =
        win_input::pointer_work_area(crate::overlay_app::cursor_screen_pos_px().unwrap_or([0, 0]));
    let ppp = crate::main_app::desktop_ppp(ctx);
    let size = Vec2::new(860., 322.)
        * ((w as f32 / ppp - 30.) / 860.)
            .min((h as f32 / ppp - 40.) / 322.)
            .clamp(0.25, opt.size.clamp(50., 180.) / 100.);
    let pos = Pos2::new(
        (x as f32 + w as f32 * 0.5) / ppp - size.x * 0.5,
        y as f32 / ppp + (h as f32 / ppp - size.y) * opt.vertical.clamp(0., 100.) / 100.,
    );
    let ready = win_input::prepare_radial_window(TITLE);
    let builder = ViewportBuilder::default()
        .with_title(TITLE)
        .with_decorations(false)
        .with_transparent(true)
        .with_active(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_inner_size(size)
        .with_position(pos)
        .with_visible(open && ready);
    ctx.show_viewport_deferred(id, builder, move |vp, _| {
        let keyboard = state.read().ok().and_then(|s| s.keyboard.clone());
        let show = keyboard.is_some() && win_input::prepare_radial_window(TITLE);
        let changed = vp.data_mut(|d| {
            let key = egui::Id::new("keyboard_visible");
            let old = d.get_temp::<bool>(key);
            d.insert_temp(key, show);
            old != Some(show)
        });
        if changed {
            vp.send_viewport_cmd(ViewportCommand::Visible(show));
            win_input::sync_overlay_window_win32(TITLE, show, true);
        }
        #[cfg(windows)]
        if !show {
            win_input::hide_keyboard_background();
        }
        if let Some(k) = keyboard {
            #[cfg(windows)]
            win_input::show_keyboard_background(TITLE, pal.base, opt.alpha());
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(vp, |ui| k.paint(ui, ui.max_rect(), pal, opt, false));
            vp.request_repaint_after(std::time::Duration::from_millis(16));
        }
    });
    if open {
        ctx.request_repaint_of(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_settings_round_trip_and_render() {
        let mut cfg = crate::config::AppSettings::default();
        cfg.overlay.keyboard = Options {
            size: 150.,
            opacity: 0.,
            vertical: 25.,
            repeat_ms: 50,
            ..Default::default()
        };
        let data = serde_json::to_string(&cfg).unwrap();
        let restored: crate::config::AppSettings = serde_json::from_str(&data).unwrap();
        assert_eq!(restored.overlay.keyboard, cfg.overlay.keyboard);
        let ctx = egui::Context::default();
        let out = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let k = Keyboard {
                    press: Some(("Backspace", std::time::Instant::now())),
                    ..Default::default()
                };
                k.paint(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(860., 322.)),
                    cfg.palette(),
                    cfg.overlay.keyboard,
                    true,
                );
            });
        });
        assert!(!ctx.tessellate(out.shapes, out.pixels_per_point).is_empty());
    }
    #[test]
    fn repeat_respects_interval_and_stops_on_release() {
        let mut k = Keyboard::default();
        assert!(k.backspace(true, 0., 100));
        assert!(!k.backspace(true, 0.35, 100));
        assert!(k.backspace(true, 0.04, 100));
        assert!(!k.backspace(true, 0.08, 100));
        assert!(k.backspace(true, 0.03, 100));
        assert!(!k.backspace(false, 2., 100));
        assert!(k.backspace(true, 0., 100));
    }
    #[test]
    fn keyboard_moves_once_and_toggles_case() {
        let mut k = Keyboard {
            col: 1,
            ..Default::default()
        };
        let mut snap = ControllerSnapshot::default();
        snap.pressed.extend([XboxButton::DPadDown, XboxButton::Y]);
        k.update(&snap, &HashSet::new(), 0.01, false, Options::default());
        k.update(&snap, &snap.pressed, 0.01, false, Options::default());
        assert_eq!(character(ROWS[k.row][k.col], k.shift), 'Q');
        snap.pressed.clear();
        snap.left_stick = [-1., 0.];
        k.update(&snap, &HashSet::new(), 0.01, false, Options::default());
        assert_eq!(ROWS[k.row][k.col], "Tab");
    }
    #[test]
    fn keyboard_owns_buttons_until_close_and_release() {
        use crate::{
            config::{AppSettings, BindingConfig},
            input_mapper::InputMapper,
            overlay_state::OverlayState,
        };
        use XboxButton::*;
        let mut cfg = AppSettings::default();
        cfg.bindings
            .insert("LB+RB+X".into(), BindingConfig::Keyboard { label: None });
        let mut mapper = InputMapper::new(cfg, false);
        let state = OverlayState::new_shared();
        let mut snap = ControllerSnapshot {
            connected: true,
            ..Default::default()
        };
        for btns in [
            vec![LB, RB],
            vec![LB, RB, X],
            vec![],
            vec![DPadDown],
            vec![DPadRight],
            vec![A],
        ] {
            snap.pressed = btns.into_iter().collect();
            mapper.update(&snap, 0.01, &state);
        }
        let k = state.read().unwrap().keyboard.clone().unwrap();
        assert_eq!(character(ROWS[k.row][k.col], k.shift), 'q');
        assert!(!mapper.wheel_open());
        snap.pressed = [B].into_iter().collect();
        mapper.update(&snap, 0.01, &state);
        assert!(state.read().unwrap().keyboard.is_none());
        snap.pressed.clear();
        mapper.update(&snap, 0.01, &state);
        snap.pressed.insert(A);
        mapper.update(&snap, 0.01, &state);
        assert_eq!(state.read().unwrap().last_action_text, "Left Click");
    }
}
