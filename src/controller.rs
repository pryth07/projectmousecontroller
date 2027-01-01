use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::config::AppSettings;
use crate::input_mapper::{ControllerSnapshot, InputMapper};
use crate::overlay_state::{SharedOverlayState, XboxButton};
use crate::win_input;

#[cfg(windows)]
use windows::Win32::UI::Input::XboxController::{
    XInputGetState, XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK,
    XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT,
    XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB,
    XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START,
    XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE,
};

pub type SharedSettings = Arc<RwLock<AppSettings>>;

/// Apply circular radial deadzone to raw XInput thumbstick axes `(-32768..=32767)`.
pub fn apply_radial_deadzone(raw_x: i16, raw_y: i16, deadzone: f32) -> [f32; 2] {
    let fx = (raw_x as f32 / 32767.0).clamp(-1.0, 1.0);
    let fy = (raw_y as f32 / 32767.0).clamp(-1.0, 1.0);
    let mag = (fx * fx + fy * fy).sqrt();
    if mag <= deadzone || mag < 1e-5 {
        return [0.0, 0.0];
    }
    let normalized_mag = ((mag - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
    let scale = normalized_mag / mag;
    [fx * scale, fy * scale]
}

#[cfg(windows)]
pub fn read_xinput_snapshot(controller_index: u32, settings: &AppSettings) -> ControllerSnapshot {
    let mut state = XINPUT_STATE::default();
    let res = unsafe { XInputGetState(controller_index, &mut state) };
    if res != 0 {
        return ControllerSnapshot::default();
    }

    let gp = state.Gamepad;
    let btns = gp.wButtons;
    let mut pressed = HashSet::new();

    if btns.contains(XINPUT_GAMEPAD_A) {
        pressed.insert(XboxButton::A);
    }
    if btns.contains(XINPUT_GAMEPAD_B) {
        pressed.insert(XboxButton::B);
    }
    if btns.contains(XINPUT_GAMEPAD_X) {
        pressed.insert(XboxButton::X);
    }
    if btns.contains(XINPUT_GAMEPAD_Y) {
        pressed.insert(XboxButton::Y);
    }
    if btns.contains(XINPUT_GAMEPAD_LEFT_SHOULDER) {
        pressed.insert(XboxButton::LB);
    }
    if btns.contains(XINPUT_GAMEPAD_RIGHT_SHOULDER) {
        pressed.insert(XboxButton::RB);
    }
    if btns.contains(XINPUT_GAMEPAD_DPAD_UP) {
        pressed.insert(XboxButton::DPadUp);
    }
    if btns.contains(XINPUT_GAMEPAD_DPAD_DOWN) {
        pressed.insert(XboxButton::DPadDown);
    }
    if btns.contains(XINPUT_GAMEPAD_DPAD_LEFT) {
        pressed.insert(XboxButton::DPadLeft);
    }
    if btns.contains(XINPUT_GAMEPAD_DPAD_RIGHT) {
        pressed.insert(XboxButton::DPadRight);
    }
    if btns.contains(XINPUT_GAMEPAD_START) {
        pressed.insert(XboxButton::Start);
    }
    if btns.contains(XINPUT_GAMEPAD_BACK) {
        pressed.insert(XboxButton::Select);
    }
    if btns.contains(XINPUT_GAMEPAD_LEFT_THUMB) {
        pressed.insert(XboxButton::LS);
    }
    if btns.contains(XINPUT_GAMEPAD_RIGHT_THUMB) {
        pressed.insert(XboxButton::RS);
    }

    let lt = (gp.bLeftTrigger as f32 / 255.0).clamp(0.0, 1.0);
    let rt = (gp.bRightTrigger as f32 / 255.0).clamp(0.0, 1.0);

    if lt >= settings.cursor.trigger_threshold {
        pressed.insert(XboxButton::LT);
    }
    if rt >= settings.cursor.trigger_threshold {
        pressed.insert(XboxButton::RT);
    }

    let left_stick = apply_radial_deadzone(
        gp.sThumbLX,
        gp.sThumbLY,
        settings.cursor.left_stick_deadzone,
    );
    let right_stick = apply_radial_deadzone(
        gp.sThumbRX,
        gp.sThumbRY,
        settings.scroll.right_stick_deadzone,
    );

    ControllerSnapshot {
        connected: true,
        pressed,
        lt,
        rt,
        left_stick,
        right_stick,
    }
}

#[cfg(not(windows))]
pub fn read_xinput_snapshot(_controller_index: u32, _settings: &AppSettings) -> ControllerSnapshot {
    ControllerSnapshot::default()
}

/// Checks whether a controller is currently connected at `preferred_index` (or any slot 0..4).
pub fn find_connected_controller(preferred_index: u32, settings: &AppSettings) -> Option<u32> {
    if read_xinput_snapshot(preferred_index, settings).connected {
        return Some(preferred_index);
    }
    for idx in 0..4 {
        if idx != preferred_index && read_xinput_snapshot(idx, settings).connected {
            return Some(idx);
        }
    }
    None
}

#[cfg(windows)]
fn windows_battery() -> Option<String> {
    use windows::Gaming::Input::Gamepad;
    // Gamepad order is not the XInput slot order. Never guess between pads.
    // The first WinRT query can race device enumeration. This runs off the input thread.
    let mut pads = Gamepad::Gamepads().ok()?;
    for _ in 0..8 {
        if pads.Size().ok()? != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
        pads = Gamepad::Gamepads().ok()?;
    }
    if pads.Size().ok()? != 1 {
        return None;
    }
    let pad = pads.GetAt(0).ok()?;
    if let Ok(report) = pad.TryGetBatteryReport() {
        if report.Status().ok() == Some(windows::System::Power::BatteryStatus::NotPresent) {
            return None;
        }
        if let (Ok(left), Ok(full)) = (
            report.RemainingCapacityInMilliwattHours(),
            report.FullChargeCapacityInMilliwattHours(),
        ) {
            if let (Ok(left), Ok(full)) = (left.Value(), full.Value()) {
                if full > 0 && (0..=full).contains(&left) {
                    return Some(format!("Battery {:.0}%", 100. * left as f64 / full as f64));
                }
            }
        }
    }
    pad.IsWireless().ok()?.then(|| "Wireless".into())
}

fn battery(slot: u32) -> String {
    #[cfg(windows)]
    {
        use windows::Win32::System::WinRT::*;
        use windows::Win32::UI::Input::XboxController::*;
        let mut info = XINPUT_BATTERY_INFORMATION::default();
        if unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut info) } == 0 {
            if matches!(info.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH) {
                return battery_label(info).into();
            }
        }
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok() {
            let result = windows_battery();
            unsafe {
                RoUninitialize();
            }
            if let Some(label) = result {
                return label;
            }
        }
    }
    "Battery unavailable".into()
}

fn set_rumble(slot: u32, on: bool) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::XboxController::{XInputSetState, XINPUT_VIBRATION};
        let motors = XINPUT_VIBRATION {
            wLeftMotorSpeed: if on { 22000 } else { 0 },
            wRightMotorSpeed: if on { 14000 } else { 0 },
        };
        unsafe {
            XInputSetState(slot, &motors);
        }
    }
}

/// Spawns the real XInput polling thread with hot-reload support when `settings_revision` changes.
pub fn spawn_xinput_backend(
    shared_settings: SharedSettings,
    settings_revision: Arc<AtomicU64>,
    overlay: SharedOverlayState,
    running: Arc<AtomicBool>,
    live_active: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut current_settings = shared_settings
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let mut last_seen_rev = settings_revision.load(Ordering::Relaxed);
        let mut mapper = InputMapper::new(current_settings.clone(), true);
        mapper.sync_labels_to_overlay(&overlay);

        let mut last_tick = Instant::now();
        let mut active_slot = current_settings.controller_index;
        let mut was_connected = false;
        let mut power_tick = None;
        let mut battery_check: Option<(u32, Instant)> = None;
        let (battery_tx, battery_rx) = std::sync::mpsc::channel();
        let mut wheel_open = false;
        let mut suspended = false;
        let mut pulse: Option<(u32, Instant)> = None;

        while running.load(Ordering::Relaxed) {
            let rev = settings_revision.load(Ordering::Relaxed);
            if rev != last_seen_rev {
                last_seen_rev = rev;
                if let Ok(guard) = shared_settings.read() {
                    current_settings = guard.clone();
                    active_slot = current_settings.controller_index;
                    mapper.reload_settings(current_settings.clone(), &overlay);
                }
            }

            let poll_hz = current_settings.poll_rate_hz.clamp(30, 1000);
            let tick_dur = Duration::from_secs_f64(1.0 / poll_hz as f64);

            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f32();
            last_tick = now;

            let mut snap = read_xinput_snapshot(active_slot, &current_settings);
            if !snap.connected {
                if let Some(found) =
                    find_connected_controller(current_settings.controller_index, &current_settings)
                {
                    active_slot = found;
                    snap = read_xinput_snapshot(active_slot, &current_settings);
                }
            }

            let tutorial = crate::main_app::welcome::capture(&snap);
            let slot = snap.connected.then_some(active_slot);
            if power_tick.is_none_or(|(old, last): (Option<u32>, Instant)| {
                old != slot || now.duration_since(last) >= Duration::from_millis(250)
            }) {
                if let Ok(mut state) = overlay.write() {
                    let level = state.battery.clone();
                    state.power.tick(slot, now, level.as_deref());
                }
                power_tick = Some((slot, now));
            }
            if let Some((slot, until)) = pulse {
                if !snap.connected || slot != active_slot || now >= until {
                    set_rumble(slot, false);
                    pulse = None;
                }
            }
            if snap.connected {
                if battery_check.is_none_or(|(slot, time)| {
                    slot != active_slot || time.elapsed() >= Duration::from_secs(15)
                }) {
                    let tx = battery_tx.clone();
                    let token = (active_slot, now);
                    if battery_check.is_some_and(|(old, _)| old != active_slot) {
                        if let Ok(mut state) = overlay.write() {
                            state.battery = None;
                        }
                    }
                    battery_check = Some(token);
                    std::thread::spawn(move || {
                        let _ = tx.send((token, battery(token.0)));
                    });
                }
                while let Ok((token, level)) = battery_rx.try_recv() {
                    if battery_check == Some(token) {
                        if let Ok(mut state) = overlay.write() {
                            state.battery = Some(level);
                        }
                    }
                }
                live_active.store(true, Ordering::Relaxed);
                was_connected = true;
                let paused = tutorial || crate::games::PAUSE.load(Ordering::Relaxed);
                if paused && !suspended {
                    mapper.update(&ControllerSnapshot::default(), dt, &overlay);
                    if let Ok(mut state) = overlay.write() {
                        state.controller_connected = true;
                        state.is_simulation = false;
                        state.bump_revision();
                    }
                    if let Some((slot, _)) = pulse.take() {
                        set_rumble(slot, false);
                    }
                }
                suspended = paused || (suspended && !neutral(&snap));
                crate::games::WAITING.store(suspended && !paused, Ordering::Relaxed);
                if !suspended {
                    mapper.update(&snap, dt, &overlay);
                }
                if (mapper.wheel_open() && !wheel_open) || (tutorial && crate::main_app::welcome::PULSE.swap(false, Ordering::Relaxed)) {
                    set_rumble(active_slot, true);
                    pulse = Some((active_slot, Instant::now() + Duration::from_millis(200)));
                }
                wheel_open = mapper.wheel_open();
            } else {
                suspended = false;
                crate::games::WAITING.store(false, Ordering::Relaxed);
                wheel_open = false;
                live_active.store(false, Ordering::Relaxed);
                if was_connected {
                    battery_check = None;
                    if let Ok(mut state) = overlay.write() {
                        state.battery = None;
                    }
                    was_connected = false;
                    mapper.update(&snap, dt, &overlay);
                }
                std::thread::sleep(Duration::from_millis(150));
                last_tick = Instant::now();
                continue;
            }

            let elapsed = now.elapsed();
            if elapsed < tick_dur {
                let wait = tick_dur - elapsed;
                std::thread::sleep(pulse.map_or(wait, |(_, until)| {
                    wait.min(until.saturating_duration_since(Instant::now()))
                }));
            }
        }
        if let Some((slot, _)) = pulse {
            set_rumble(slot, false);
        }
    })
}

fn neutral(s: &ControllerSnapshot) -> bool {
    s.pressed.is_empty() && s.left_stick == [0.; 2] && s.right_stick == [0.; 2]
}

/// Polls Windows cursor shape (`IDC_HAND`) and coordinates so the near-cursor Click/Drag prompt
/// works immediately whenever the user hovers a link or clickable element.
pub fn spawn_cursor_hover_monitor(
    overlay: SharedOverlayState,
    running: Arc<AtomicBool>,
    demo_force_hover: Arc<AtomicBool>,
    ctx: Arc<std::sync::OnceLock<egui::Context>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut last_hover = false;
        let mut last_pos = [0i32; 2];

        while running.load(Ordering::Relaxed) {
            let info = win_input::get_cursor_hover_info();
            let hovering = !crate::main_app::welcome::ACTIVE.load(Ordering::Relaxed)
                && !crate::games::HIDE.load(Ordering::Relaxed)
                && ((info.is_link_hand && !crate::games::PAUSE.load(Ordering::Relaxed))
                    || demo_force_hover.load(Ordering::Relaxed));

            if hovering != last_hover || (hovering && info.screen_pos != last_pos) {
                let changed = hovering != last_hover;
                last_hover = hovering;
                last_pos = info.screen_pos;
                if let Ok(mut state) = overlay.write() {
                    state.cursor_hovering_link = hovering;
                    state.cursor_screen_pos = info.screen_pos;
                    state.bump_revision();
                }
                // Wake the renderer even with the editor minimized. Showing the HWND
                // here would expose its previous bitmap before the next render pass.
                if changed {
                    if let Some(ctx) = ctx.get() {
                        ctx.request_repaint_of(crate::overlay_app::hover_viewport_id());
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(25));
        }
    })
}

#[cfg(windows)]
fn battery_label(
    info: windows::Win32::UI::Input::XboxController::XINPUT_BATTERY_INFORMATION,
) -> &'static str {
    use windows::Win32::UI::Input::XboxController::*;
    match info.BatteryType {
        BATTERY_TYPE_WIRED => "Battery unavailable",
        BATTERY_TYPE_UNKNOWN | BATTERY_TYPE_DISCONNECTED => "Battery unavailable",
        _ => match info.BatteryLevel {
            BATTERY_LEVEL_FULL => "Battery full",
            BATTERY_LEVEL_MEDIUM => "Battery medium",
            BATTERY_LEVEL_LOW => "Battery low",
            BATTERY_LEVEL_EMPTY => "Battery empty",
            _ => "Battery unavailable",
        },
    }
}

#[cfg(all(test, windows))]
#[test]
fn battery_reports_levels_only_for_wireless() {
    use windows::Win32::UI::Input::XboxController::*;
    for (kind, level, expected) in [
        (
            BATTERY_TYPE_WIRED,
            BATTERY_LEVEL_EMPTY,
            "Battery unavailable",
        ),
        (
            BATTERY_TYPE_UNKNOWN,
            BATTERY_LEVEL_FULL,
            "Battery unavailable",
        ),
        (BATTERY_TYPE_ALKALINE, BATTERY_LEVEL_LOW, "Battery low"),
        (BATTERY_TYPE_NIMH, BATTERY_LEVEL_MEDIUM, "Battery medium"),
    ] {
        assert_eq!(
            battery_label(XINPUT_BATTERY_INFORMATION {
                BatteryType: kind,
                BatteryLevel: level
            }),
            expected
        );
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "Requires a connected controller"]
fn probe_connected_battery() {
    let slot =
        find_connected_controller(0, &AppSettings::default()).expect("No controller detected");
    let report = battery(slot);
    println!("Battery report: {report}");
    assert_ne!(report, "Wired");
}
