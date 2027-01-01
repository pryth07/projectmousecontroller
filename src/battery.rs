use crate::overlay_state::SharedOverlayState;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const FILE: &str = "battery-history.json";
const LOW: f64 = 15.;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Cycle {
    pub seconds: f64,
    pub hours: f64,
    pub calibrated: bool,
    pub marked: bool,
    pub confirmed_full: bool,
    warned: bool,
}
impl Default for Cycle {
    fn default() -> Self {
        Self {
            seconds: 0.,
            hours: 26.,
            calibrated: false,
            marked: false,
            confirmed_full: false,
            warned: false,
        }
    }
}
impl Cycle {
    pub fn percent(&self) -> f64 {
        (100. * (1. - self.seconds / (self.hours * 3600.))).clamp(0., 100.)
    }
    pub fn display(&self) -> String {
        format!("Battery ~{:.0}%", self.percent())
    }
    pub fn reset(&mut self) {
        self.seconds = 0.;
        self.confirmed_full = true;
        self.marked = false;
        self.warned = false;
    }
    pub fn calibrate(&mut self) {
        if !self.confirmed_full || self.marked || self.seconds <= 0. {
            return;
        }
        self.hours = self.seconds / (3600. * (1. - LOW / 100.));
        self.calibrated = true;
        self.marked = true;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct History {
    pub estimated: bool,
    pub notify: bool,
    pub slot: usize,
    pub cycles: [Cycle; 4],
}
impl Default for History {
    fn default() -> Self {
        Self {
            estimated: true,
            notify: true,
            slot: 0,
            cycles: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Monitor {
    pub history: History,
    last: Option<Instant>,
    notice: Option<(Instant, String)>,
    windows_warned: bool,
    pub error: Option<String>,
}

impl Monitor {
    pub fn load() -> Self {
        let mut m = Self::default();
        match fs::read(FILE) {
            Ok(bytes) => match serde_json::from_slice::<History>(&bytes) {
                Ok(h) if h.slot < 4 && h.cycles.iter().all(|c| c.hours > 0. && c.seconds >= 0.) => {
                    m.history = h
                }
                _ => m.error = Some("Could not load battery history.".into()),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => m.error = Some(e.to_string()),
        }
        m
    }
    pub fn connected(&self) -> bool {
        self.last.is_some()
    }
    pub fn estimated(&self) -> bool {
        self.history.estimated
    }
    pub fn cycle(&self) -> &Cycle {
        &self.history.cycles[self.history.slot]
    }
    pub fn label(&self, windows: Option<&str>) -> Option<String> {
        if !self.connected() {
            return None;
        }
        if self.estimated() {
            Some(self.cycle().display())
        } else {
            windows.map(str::to_owned)
        }
    }
    pub fn set(&mut self, h: History) {
        if h.slot != self.history.slot {
            return;
        }
        self.history = h;
        self.notice = None;
        self.last = self.last.map(|_| Instant::now());
    }
    // Only consecutive successful hardware polls can advance the timer.
    // Skip suspend/resume gaps and never use the UI's simulated connection flag.
    pub fn tick(&mut self, slot: Option<u32>, now: Instant, windows: Option<&str>) {
        let Some(slot) = slot.filter(|i| *i < 4) else {
            self.last = None;
            self.notice = None;
            self.windows_warned = false;
            return;
        };
        let slot = slot as usize;
        let switched = self.history.slot != slot;
        if switched {
            self.history.slot = slot;
            self.notice = None;
            self.windows_warned = false;
        }
        let cycle = &mut self.history.cycles[slot];
        if let Some(last) = self.last.replace(now) {
            let elapsed = now.saturating_duration_since(last);
            if !switched && elapsed <= Duration::from_secs(2) {
                cycle.seconds += elapsed.as_secs_f64();
            }
        }
        let windows_low = windows.is_some_and(|s| {
            matches!(s, "Battery low" | "Battery empty")
                || s.strip_prefix("Battery ")
                    .and_then(|s| s.strip_suffix('%'))
                    .and_then(|s| s.parse::<u8>().ok())
                    .is_some_and(|v| v <= 15)
        });
        if !windows_low {
            self.windows_warned = false;
        }
        if !self.history.notify {
            return;
        }
        let message = if self.history.estimated && !cycle.warned && cycle.percent() <= LOW + 1e-8 {
            cycle.warned = true;
            Some(format!("Estimated charge ~{:.0}%", cycle.percent()))
        } else if !self.history.estimated && windows_low && !self.windows_warned && !switched {
            self.windows_warned = true;
            windows.map(str::to_owned)
        } else {
            None
        };
        if let Some(msg) = message {
            self.notice = Some((now, msg));
        }
    }
    fn alert(&self) -> Option<String> {
        self.notice
            .as_ref()
            .filter(|(when, _)| when.elapsed() < Duration::from_secs(8))
            .map(|(_, text)| text.clone())
    }
}

// Never block XInput on storage. Flush on changes, disconnect and exit.
pub fn writer(shared: SharedOverlayState, running: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut saved = shared.read().unwrap().power.history.clone();
        let mut last_save = Instant::now();
        let mut connected = false;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let stop = !running.load(Ordering::Relaxed);
            let Ok(state) = shared.read() else {
                break;
            };
            let current = state.power.history.clone();
            let disconnected = connected && !state.power.connected();
            connected = state.power.connected();
            drop(state);
            let mut comparable = current.clone();
            for (now, old) in comparable.cycles.iter_mut().zip(saved.cycles.iter()) {
                if now.seconds >= old.seconds {
                    now.seconds = old.seconds;
                }
            }
            if current != saved
                && (stop
                    || disconnected
                    || comparable != saved
                    || last_save.elapsed() >= Duration::from_secs(30))
            {
                let result = fs::write(
                    "battery-history.json.tmp",
                    serde_json::to_vec_pretty(&current).unwrap(),
                )
                .and_then(|_| fs::rename("battery-history.json.tmp", FILE));
                if result.is_ok() {
                    saved = current;
                }
                if let Ok(mut state) = shared.write() {
                    state.power.error = result.err().map(|e| e.to_string());
                }
                last_save = Instant::now();
            }
            if stop {
                break;
            }
        }
    })
}

pub fn notification(
    ctx: &egui::Context,
    shared: SharedOverlayState,
    pal: crate::main_app::Palette,
) {
    use crate::win_input;
    use egui::{Align2, FontId, Pos2, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
    const TITLE: &str = "Orbit Battery Alert";
    let id = ViewportId::from_hash_of("low_battery_alert");
    let alert = shared.read().ok().and_then(|s| s.power.alert());
    if alert.is_none() {
        return;
    }
    let [x, y, w, h] =
        win_input::pointer_work_area(crate::overlay_app::cursor_screen_pos_px().unwrap_or([0, 0]));
    let ppp = crate::main_app::desktop_ppp(ctx);
    let pos = Pos2::new((x + w) as f32 / ppp - 332., (y + h) as f32 / ppp - 104.);
    let builder = ViewportBuilder::default()
        .with_title(TITLE)
        .with_position(pos)
        .with_inner_size(Vec2::new(312., 84.))
        .with_decorations(false)
        .with_transparent(true)
        .with_active(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_visible(true);
    ctx.show_viewport_deferred(id, builder, move |vp, _| {
        let msg = shared.read().ok().and_then(|s| s.power.alert());
        let Some(msg) = msg else {
            vp.send_viewport_cmd(ViewportCommand::Visible(false));
            win_input::sync_overlay_window_win32(TITLE, false, true);
            return;
        };
        if win_input::prepare_radial_window(TITLE) {
            win_input::sync_overlay_window_win32(TITLE, true, true);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(vp, |ui| {
                let rect = ui.max_rect();
                let p = ui.painter();
                p.rect_filled(rect, 14, pal.panel);
                p.text(
                    rect.min + Vec2::new(18., 28.),
                    Align2::LEFT_CENTER,
                    "Controller battery low",
                    FontId::proportional(18.),
                    pal.accent,
                );
                p.text(
                    rect.min + Vec2::new(18., 55.),
                    Align2::LEFT_CENTER,
                    msg,
                    FontId::proportional(14.),
                    pal.text,
                );
            });
        vp.request_repaint_after(Duration::from_millis(250));
    });
    ctx.request_repaint_after(Duration::from_millis(250));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_only_consecutive_connected_polls_in_same_slot() {
        let start = Instant::now();
        let mut m = Monitor::default();
        for (sec, slot) in [
            (0, None),
            (1, Some(0)),
            (2, Some(0)),
            (3, None),
            (900, None),
            (901, Some(0)),
            (902, Some(0)),
            (5000, Some(0)),
            (5001, Some(1)),
            (5002, Some(1)),
        ] {
            m.tick(slot, start + Duration::from_secs(sec), None);
        }
        assert_eq!(m.history.cycles[0].seconds, 2.);
        assert_eq!(m.history.cycles[1].seconds, 1.);
        m.tick(None, start + Duration::from_secs(5003), None);
        assert_eq!(m.label(Some("Battery 100%")), None);
    }
    #[test]
    fn initial_runtime_is_26_hours() {
        let mut cycle = Cycle::default();
        cycle.seconds = 13. * 3600.;
        assert_eq!(cycle.percent(), 50.);
    }

    #[test]
    fn calibration_persists_and_reset_rearms_alert() {
        let mut m = Monitor::default();
        let now = Instant::now();
        let c = &mut m.history.cycles[0];
        c.reset();
        c.seconds = 8.5 * 3600.;
        c.calibrate();
        assert_eq!(c.hours, 10.);
        assert_eq!(c.display(), "Battery ~15%");
        m.tick(Some(0), now, Some("Battery 100%"));
        assert!(m.alert().is_some());
        let json = serde_json::to_string(&m.history).unwrap();
        let mut restored = Monitor {
            history: serde_json::from_str(&json).unwrap(),
            ..Default::default()
        };
        restored.tick(Some(0), now, None);
        assert!(restored.alert().is_none());
        restored.history.cycles[0].reset();
        assert_eq!(restored.cycle().hours, 10.);
        assert_eq!(restored.cycle().percent(), 100.);
        restored.history.cycles[0].seconds = 30600.;
        restored.tick(Some(0), now, None);
        assert!(restored.alert().is_some());
    }
    #[test]
    fn windows_mode_keeps_elapsed_time_and_suppresses_duplicate_notifications() {
        let mut m = Monitor::default();
        m.history.estimated = false;
        let now = Instant::now();
        m.tick(Some(0), now, Some("Battery 100%"));
        assert!(m.alert().is_none());
        assert_eq!(
            m.label(Some("Battery 100%")).as_deref(),
            Some("Battery 100%")
        );
        m.tick(Some(0), now + Duration::from_secs(1), Some("Battery 15%"));
        assert!(m.notice.is_some());
        m.notice = None;
        m.tick(Some(0), now + Duration::from_secs(2), Some("Battery 14%"));
        assert!(m.notice.is_none());
        assert_eq!(m.cycle().seconds, 2.);
        m.history.estimated = true;
        assert_eq!(
            m.label(Some("Battery 14%")).as_deref(),
            Some("Battery ~100%")
        );
    }
}
