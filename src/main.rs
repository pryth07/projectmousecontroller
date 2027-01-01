#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod games;
mod icon;
mod updater;
static RESTART: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
mod battery;
mod keyboard;
mod button_renderer;
mod config;
mod controller;
mod input_mapper;
mod main_app;
mod overlay_app;
mod overlay_state;
mod radial;
mod win_input;
#[cfg(windows)]
mod desktop;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use config::AppSettings;
use controller::SharedSettings;
use input_mapper::InputMapper;
use main_app::MainApp;
use overlay_app::OverlayApp;
use overlay_state::{OverlayState, SharedOverlayState, SpeedMode, XboxButton};

const APP_NAME: &str = "Orbit";

fn main() {
    if win_input::warn_if_already_running() {
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--startup") {
        // Windows Run entries do not inherit the portable app's directory.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let _ = std::env::set_current_dir(dir);
            }
        }
    }
    let initial_force_demo = args.iter().any(|a| a == "--demo" || a == "-d");
    let overlay_only = args.iter().any(|a| a == "--overlay-only");

    let settings_path = PathBuf::from("settings.json");
    if !overlay_only && !args.iter().any(|a| a == "--startup") && !settings_path.with_file_name("onboarding.done").exists() {
        main_app::welcome::ACTIVE.store(true, Ordering::Relaxed);
    }
    let settings = match AppSettings::load_or_create(&settings_path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Error loading settings.json: {}. Using built-in defaults.", err);
            AppSettings::default()
        }
    };

    let shared_settings: SharedSettings = Arc::new(RwLock::new(settings.clone()));
    let settings_revision = Arc::new(AtomicU64::new(1));

    let overlay_state = OverlayState::new_shared();
    {
        if let Ok(mut s) = overlay_state.write() {
            s.visible = settings.overlay.visible_on_start;
            s.power=battery::Monitor::load();
        }
        let mapper = InputMapper::new(settings.clone(), false);
        mapper.sync_labels_to_overlay(&overlay_state);
    }

    let running = Arc::new(AtomicBool::new(true));
    let live_active = Arc::new(AtomicBool::new(false));
    let force_demo = Arc::new(AtomicBool::new(initial_force_demo));
    let demo_force_hover = Arc::new(AtomicBool::new(false));

    games::start(running.clone());
    let battery_writer=battery::writer(overlay_state.clone(),running.clone());
    let xinput_handle = controller::spawn_xinput_backend(
        Arc::clone(&shared_settings),
        Arc::clone(&settings_revision),
        Arc::clone(&overlay_state),
        Arc::clone(&running),
        Arc::clone(&live_active),
    );

    let hover_ctx = Arc::new(std::sync::OnceLock::new());
    let hover_handle = controller::spawn_cursor_hover_monitor(
        Arc::clone(&overlay_state),
        Arc::clone(&running),
        Arc::clone(&demo_force_hover),
        Arc::clone(&hover_ctx),
    );

    let sim_running = Arc::clone(&running);
    let sim_live_active = Arc::clone(&live_active);
    let sim_force_demo = Arc::clone(&force_demo);
    let sim_overlay = Arc::clone(&overlay_state);
    let sim_settings = Arc::clone(&shared_settings);
    let sim_handle = std::thread::spawn(move || {
        run_dummy_simulation(
            sim_overlay,
            sim_settings,
            sim_running,
            sim_live_active,
            sim_force_demo,
        );
    });

    if overlay_only {
        let overlay_cfg = settings.overlay.clone();
        let options = OverlayApp::native_options(&overlay_cfg);
        let state_clone = Arc::clone(&overlay_state);
        if let Err(err) = eframe::run_native(
            "Orbit Overlay",
            options,
            Box::new(move |cc| {
                let _ = hover_ctx.set(cc.egui_ctx.clone());
                button_renderer::configure_gta6_fonts(&cc.egui_ctx);
                Ok(Box::new(OverlayApp::new(state_clone, overlay_cfg, settings.palette())))
            }),
        ) {
            eprintln!("Failed to launch overlay window: {}", err);
        }
    } else {
        let options = MainApp::native_options();
        let app_settings = settings;
        let shared_cfg = Arc::clone(&shared_settings);
        let rev = Arc::clone(&settings_revision);
        let ov_state = Arc::clone(&overlay_state);
        let fd = Arc::clone(&force_demo);
        let dfh = Arc::clone(&demo_force_hover);

        if let Err(err) = eframe::run_native(
            APP_NAME,
            options,
            Box::new(move |cc| {
                let _ = hover_ctx.set(cc.egui_ctx.clone());
                button_renderer::configure_gta6_fonts(&cc.egui_ctx);
                Ok(Box::new(MainApp::new(
                    app_settings,
                    shared_cfg,
                    rev,
                    ov_state,
                    settings_path,
                    fd,
                    dfh,
                )))
            }),
        ) {
            eprintln!("Failed to launch main GUI window: {}", err);
        }
    }

    running.store(false, Ordering::Relaxed);
    let _ = xinput_handle.join();
    let _ = battery_writer.join();
    let _ = hover_handle.join();
    let _ = sim_handle.join();
    if let Some(path) = RESTART.get() {
        let _ = std::process::Command::new(path)
            .args(std::env::args_os().skip(1).filter(|arg| arg != "--startup")).spawn();
    }
}

/// Generates dummy controller telemetry when no physical controller is connected (or when
/// simulation mode is enabled) so the GUI, GTA 6 overlay icons, and conditional hold rings
/// can be visually verified immediately.
fn run_dummy_simulation(
    overlay: SharedOverlayState,
    shared_settings: SharedSettings,
    running: Arc<AtomicBool>,
    live_active: Arc<AtomicBool>,
    force_demo: Arc<AtomicBool>,
) {
    let start = Instant::now();
    let tick = Duration::from_millis(16);

    while running.load(Ordering::Relaxed) {
        if !force_demo.load(Ordering::Relaxed) && live_active.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }

        let default_speed = shared_settings
            .read()
            .map(|s| s.cursor.default_speed)
            .unwrap_or(1200.0);

        let t = start.elapsed().as_secs_f32();
        let cycle = t % 15.0;

        if let Ok(mut state) = overlay.write() {
            state.controller_connected = true;
            state.is_simulation = true;

            for btn in XboxButton::ALL {
                state.set_button(btn, false, 0.0, 0.0);
            }
            for combo in &mut state.combos {
                combo.is_active = false;
                combo.hold_progress = 0.0;
            }

            state.left_stick = [(t * 1.4).cos() * 0.78, (t * 1.4).sin() * 0.78];
            state.right_stick = [(t * 0.9).sin() * 0.6, (t * 1.8).cos() * 0.6];
            state.speed_mode = SpeedMode::Normal;
            state.effective_cursor_speed = default_speed;

            if cycle < 2.2 {
                // Phase 1: A (Left Click Hold) - no circular progress ring for plain click
                state.set_button(XboxButton::A, true, 1.0, 0.0);
            } else if cycle < 4.2 {
                // Phase 2: X (Alt Hold + Tab) - shows GTA 6 circular hold progress ring!
                let prog = ((cycle - 2.2) / 1.6).clamp(0.0, 1.0);
                state.set_button(XboxButton::X, true, 1.0, prog);
            } else if cycle < 5.8 {
                if cycle < 5.0 {
                    state.set_button(XboxButton::B, true, 1.0, 0.0);
                } else {
                    state.set_button(XboxButton::Y, true, 1.0, 0.0);
                }
            } else if cycle < 7.8 {
                if cycle < 6.8 {
                    let v = ((cycle - 5.8) * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                    state.set_button(XboxButton::LT, v > 0.2, v, 0.0);
                    if v > 0.2 {
                        state.speed_mode = SpeedMode::Fast;
                        state.effective_cursor_speed = default_speed * 2.0;
                    }
                } else {
                    let v = ((cycle - 6.8) * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                    state.set_button(XboxButton::RT, v > 0.2, v, 0.0);
                    if v > 0.2 {
                        state.speed_mode = SpeedMode::Focus;
                        state.effective_cursor_speed = default_speed * 0.5;
                    }
                }
            } else if cycle < 9.6 {
                let sub = cycle - 7.8;
                if sub < 0.9 {
                    state.set_button(XboxButton::LB, true, 1.0, 0.0);
                    state.set_button(XboxButton::LS, true, 1.0, 0.0);
                } else {
                    state.set_button(XboxButton::RB, true, 1.0, 0.0);
                    state.set_button(XboxButton::RS, true, 1.0, 0.0);
                }
            } else if cycle < 11.6 {
                let sub = cycle - 9.6;
                let dir = match (sub / 0.5) as usize {
                    0 => XboxButton::DPadUp,
                    1 => XboxButton::DPadRight,
                    2 => XboxButton::DPadDown,
                    _ => XboxButton::DPadLeft,
                };
                state.set_button(dir, true, 1.0, 0.0);
            } else if cycle < 13.0 {
                if cycle < 12.3 {
                    state.set_button(XboxButton::Select, true, 1.0, 0.0);
                } else {
                    state.set_button(XboxButton::Start, true, 1.0, 0.0);
                }
            } else {
                // Phase 8: Combo LB + RB + A
                state.set_button(XboxButton::LB, true, 1.0, 0.0);
                state.set_button(XboxButton::RB, true, 1.0, 0.0);
                state.set_button(XboxButton::A, true, 1.0, 0.0);
                if let Some(combo) = state.combos.iter_mut().find(|c| {
                    c.buttons.contains(&XboxButton::LB)
                        && c.buttons.contains(&XboxButton::RB)
                        && c.buttons.contains(&XboxButton::A)
                }) {
                    combo.is_active = true;
                }
            }

            state.bump_revision();
        }

        std::thread::sleep(tick);
    }
}
