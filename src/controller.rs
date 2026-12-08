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

            if snap.connected {
                live_active.store(true, Ordering::Relaxed);
                was_connected = true;
                mapper.update(&snap, dt, &overlay);
            } else {
                live_active.store(false, Ordering::Relaxed);
                if was_connected {
                    was_connected = false;
                    mapper.update(&snap, dt, &overlay);
                }
                std::thread::sleep(Duration::from_millis(150));
                last_tick = Instant::now();
                continue;
            }

            let elapsed = now.elapsed();
            if elapsed < tick_dur {
                std::thread::sleep(tick_dur - elapsed);
            }
        }
    })
}

/// Polls Windows cursor shape (`IDC_HAND`) and coordinates so the near-cursor Click/Drag prompt
/// works immediately whenever the user hovers a link or clickable element.
pub fn spawn_cursor_hover_monitor(
    overlay: SharedOverlayState,
    running: Arc<AtomicBool>,
    demo_force_hover: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut last_hover = false;
        let mut last_pos = [0i32; 2];
        let mut last_popup_shown = false;

        while running.load(Ordering::Relaxed) {
            let info = win_input::get_cursor_hover_info();
            let hovering = info.is_link_hand || demo_force_hover.load(Ordering::Relaxed);

            let mut popup_should_show = last_popup_shown;
            let mut drag_unlocked = false;

            if hovering != last_hover || (hovering && info.screen_pos != last_pos) {
                last_hover = hovering;
                last_pos = info.screen_pos;
                if let Ok(mut state) = overlay.write() {
                    state.cursor_hovering_link = hovering;
                    state.cursor_screen_pos = info.screen_pos;
                    state.bump_revision();
                    drag_unlocked = state.overlay_drag_unlocked;
                    popup_should_show =
                        (state.hover_prompt_enabled && hovering) || drag_unlocked;
                }
            } else if let Ok(state) = overlay.read() {
                drag_unlocked = state.overlay_drag_unlocked;
                popup_should_show =
                    (state.hover_prompt_enabled && state.cursor_hovering_link) || drag_unlocked;
            }

            // Wake/hide the native overlay HWND directly so it works even when MainApp is minimized.
            if popup_should_show != last_popup_shown {
                last_popup_shown = popup_should_show;
                win_input::sync_overlay_window_win32(
                    crate::overlay_app::HOVER_WINDOW_TITLE,
                    popup_should_show,
                    !drag_unlocked,
                );
            }

            std::thread::sleep(Duration::from_millis(25));
        }
    })
}
