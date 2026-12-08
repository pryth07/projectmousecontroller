use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::{
    AppSettings, BindingConfig, MacroDefinition, MacroStep, MouseButtonKind, ParsedBinding,
    SpeedKind,
};
use crate::overlay_state::{
    ComboHudEntry, HoverLinkButtons, SharedOverlayState, SpeedMode, XboxButton,
};
use crate::win_input::{self, KeySpec};

#[derive(Debug, Clone)]
pub struct ControllerSnapshot {
    pub connected: bool,
    pub pressed: HashSet<XboxButton>,
    pub lt: f32,
    pub rt: f32,
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
}

impl Default for ControllerSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            pressed: HashSet::new(),
            lt: 0.0,
            rt: 0.0,
            left_stick: [0.0, 0.0],
            right_stick: [0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone)]
enum ActiveActionHandle {
    MouseHold(MouseButtonKind),
    KeyHold(Vec<KeySpec>),
    MacroLoop(Arc<AtomicBool>),
    TapOnly,
    SpeedMod,
    ToggleOverlay,
}

#[derive(Debug, Default)]
struct OutputRefCounts {
    mouse_counts: HashMap<MouseButtonKind, usize>,
    key_counts: HashMap<KeySpec, usize>,
}

impl OutputRefCounts {
    fn acquire_mouse(&mut self, btn: MouseButtonKind, send_events: bool) {
        let count = self.mouse_counts.entry(btn).or_insert(0);
        if *count == 0 && send_events {
            win_input::set_mouse_button(btn, true);
        }
        *count += 1;
    }

    fn release_mouse(&mut self, btn: MouseButtonKind, send_events: bool) {
        if let Some(count) = self.mouse_counts.get_mut(&btn) {
            if *count > 0 {
                *count -= 1;
                if *count == 0 && send_events {
                    win_input::set_mouse_button(btn, false);
                }
            }
        }
    }

    fn acquire_keys(&mut self, specs: &[KeySpec], send_events: bool) {
        for &spec in specs {
            let count = self.key_counts.entry(spec).or_insert(0);
            if *count == 0 && send_events {
                win_input::set_keys(&[spec], true);
            }
            *count += 1;
        }
    }

    fn release_keys(&mut self, specs: &[KeySpec], send_events: bool) {
        for &spec in specs.iter().rev() {
            if let Some(count) = self.key_counts.get_mut(&spec) {
                if *count > 0 {
                    *count -= 1;
                    if *count == 0 && send_events {
                        win_input::set_keys(&[spec], false);
                    }
                }
            }
        }
    }

    fn release_all(&mut self, send_events: bool) {
        if send_events {
            for (&btn, &count) in &self.mouse_counts {
                if count > 0 {
                    win_input::set_mouse_button(btn, false);
                }
            }
            for (&spec, &count) in &self.key_counts {
                if count > 0 {
                    win_input::set_keys(&[spec], false);
                }
            }
        }
        self.mouse_counts.clear();
        self.key_counts.clear();
    }
}

pub struct InputMapper {
    settings: AppSettings,
    bindings: Vec<ParsedBinding>,
    active_bindings: HashMap<String, ActiveActionHandle>,
    consumed_buttons: HashSet<XboxButton>,
    prev_pressed: HashSet<XboxButton>,
    press_started: HashMap<XboxButton, Instant>,
    dpad_release_elapsed: HashMap<XboxButton, f32>,
    outputs: OutputRefCounts,
    cursor_accum_x: f32,
    cursor_accum_y: f32,
    scroll_accum_x: f32,
    scroll_accum_y: f32,
    send_os_events: bool,
}

impl InputMapper {
    pub fn new(settings: AppSettings, send_os_events: bool) -> Self {
        let bindings = settings.parsed_bindings();
        Self {
            settings,
            bindings,
            active_bindings: HashMap::new(),
            consumed_buttons: HashSet::new(),
            prev_pressed: HashSet::new(),
            press_started: HashMap::new(),
            dpad_release_elapsed: HashMap::new(),
            outputs: OutputRefCounts::default(),
            cursor_accum_x: 0.0,
            cursor_accum_y: 0.0,
            scroll_accum_x: 0.0,
            scroll_accum_y: 0.0,
            send_os_events,
        }
    }

    /// Hot-reload settings edited in the Main GUI without restarting.
    pub fn reload_settings(&mut self, settings: AppSettings, overlay: &SharedOverlayState) {
        self.release_all_active();
        self.settings = settings;
        self.bindings = self.settings.parsed_bindings();
        self.sync_labels_to_overlay(overlay);
    }

    /// Resolve which single buttons correspond to Left/Middle/Right click for the cursor-hover prompt.
    /// For Right Click, returns only ONE button (even if both RS and RB are assigned).
    pub fn resolve_hover_link_buttons(settings: &AppSettings) -> HoverLinkButtons {
        let parsed = settings.parsed_bindings();
        let find_mouse_btn = |kind: MouseButtonKind, preferred_order: &[XboxButton]| -> Option<XboxButton> {
            // Check preferred button order first for deterministic single-button display
            for &pref in preferred_order {
                if parsed.iter().any(|b| {
                    b.buttons.len() == 1
                        && b.buttons[0] == pref
                        && matches!(b.action, BindingConfig::Mouse { button, .. } if button == kind)
                }) {
                    return Some(pref);
                }
            }
            // Fallback to any single button mapped to this mouse button
            parsed
                .iter()
                .find(|b| {
                    b.buttons.len() == 1
                        && matches!(b.action, BindingConfig::Mouse { button, .. } if button == kind)
                })
                .map(|b| b.buttons[0])
        };

        HoverLinkButtons {
            left_click: find_mouse_btn(MouseButtonKind::Left, &[XboxButton::A]),
            middle_click: find_mouse_btn(MouseButtonKind::Middle, &[XboxButton::LS]),
            // Show only ONE of RB or RS (not both)
            right_click: find_mouse_btn(MouseButtonKind::Right, &[XboxButton::RB, XboxButton::RS]),
        }
    }

    /// Populate static labels, hold-ring eligibility, hover prompt buttons, and combos into `OverlayState`.
    pub fn sync_labels_to_overlay(&self, overlay: &SharedOverlayState) {
        let hover_buttons = Self::resolve_hover_link_buttons(&self.settings);

        if let Ok(mut state) = overlay.write() {
            state.effective_cursor_speed = self.settings.cursor.default_speed;
            state.hover_prompt_enabled = self.settings.overlay.cursor_hover_prompt;
            state.hover_link_buttons = hover_buttons;

            for btn in XboxButton::ALL {
                if let Some(binding) = self
                    .bindings
                    .iter()
                    .find(|b| b.buttons.len() == 1 && b.buttons[0] == btn)
                {
                    state.set_button_meta(
                        btn,
                        binding.action.display_label(),
                        binding.action.should_show_hold_ring(),
                    );
                } else {
                    state.set_button_meta(btn, "Unassigned", false);
                }
            }

            state.dpad.cluster_label = "ARROW KEYS".to_string();
            state.combos = self
                .bindings
                .iter()
                .filter(|b| b.buttons.len() > 1)
                .map(|b| ComboHudEntry {
                    buttons: b.buttons.clone(),
                    action_label: b.action.display_label(),
                    is_active: false,
                    hold_progress: 0.0,
                    show_hold_ring: b.action.should_show_hold_ring(),
                })
                .collect();

            state.bump_revision();
        }
    }

    /// Process one controller polling tick (`dt` in seconds) and update `OverlayState`.
    pub fn update(&mut self, snapshot: &ControllerSnapshot, dt: f32, overlay: &SharedOverlayState) {
        let now = Instant::now();

        if !snapshot.connected {
            self.release_all_active();
            self.press_started.clear();
            self.prev_pressed.clear();
            self.consumed_buttons.clear();
            self.dpad_release_elapsed.clear();
            if let Ok(mut state) = overlay.write() {
                if state.controller_connected {
                    state.controller_connected = false;
                    state.left_stick = [0.0, 0.0];
                    state.right_stick = [0.0, 0.0];
                    for btn in XboxButton::ALL {
                        state.set_button(btn, false, 0.0, 0.0);
                    }
                    for combo in &mut state.combos {
                        combo.is_active = false;
                        combo.hold_progress = 0.0;
                    }
                    state.bump_revision();
                }
            }
            return;
        }

        // Debounce mechanical D-Pad bounce (25ms release grace) so a single press never double-fires arrows.
        let mut effective_pressed = snapshot.pressed.clone();
        for dpad_btn in [
            XboxButton::DPadUp,
            XboxButton::DPadDown,
            XboxButton::DPadLeft,
            XboxButton::DPadRight,
        ] {
            if snapshot.pressed.contains(&dpad_btn) {
                self.dpad_release_elapsed.insert(dpad_btn, 0.0);
            } else if let Some(elapsed) = self.dpad_release_elapsed.get_mut(&dpad_btn) {
                *elapsed += dt.max(0.0);
                if *elapsed < 0.025 {
                    effective_pressed.insert(dpad_btn);
                } else {
                    self.dpad_release_elapsed.remove(&dpad_btn);
                }
            }
        }

        for btn in XboxButton::ALL {
            if effective_pressed.contains(&btn) {
                self.press_started.entry(btn).or_insert(now);
            } else {
                self.press_started.remove(&btn);
                self.consumed_buttons.remove(&btn);
            }
        }

        // Longest combos first.
        let mut desired_active: Vec<(usize, String)> = Vec::new();
        let mut claim_used: HashSet<XboxButton> = HashSet::new();

        for (idx, binding) in self.bindings.iter().enumerate() {
            if binding.buttons.len() <= 1 {
                continue;
            }
            let all_pressed = binding.buttons.iter().all(|b| effective_pressed.contains(b));
            let any_claim_conflict = binding.buttons.iter().any(|b| claim_used.contains(b));
            if all_pressed && !any_claim_conflict {
                for &b in &binding.buttons {
                    claim_used.insert(b);
                    self.consumed_buttons.insert(b);
                }
                desired_active.push((idx, binding.raw_trigger.clone()));
            }
        }

        let prefix_suppressed = self.compute_chord_prefix_suppressed(&effective_pressed, &claim_used);

        for (idx, binding) in self.bindings.iter().enumerate() {
            if binding.buttons.len() != 1 {
                continue;
            }
            let btn = binding.buttons[0];
            if effective_pressed.contains(&btn)
                && !claim_used.contains(&btn)
                && !self.consumed_buttons.contains(&btn)
                && !prefix_suppressed.contains(&btn)
            {
                desired_active.push((idx, binding.raw_trigger.clone()));
            }
        }

        let desired_keys: HashSet<String> = desired_active.iter().map(|(_, k)| k.clone()).collect();

        let to_deactivate: Vec<String> = self
            .active_bindings
            .keys()
            .filter(|k| !desired_keys.contains(*k))
            .cloned()
            .collect();

        for key in to_deactivate {
            self.deactivate_binding(&key);
        }

        let mut last_triggered_label: Option<String> = None;
        let mut toggle_overlay_requested = false;

        for (idx, key) in desired_active {
            if !self.active_bindings.contains_key(&key) {
                let binding = &self.bindings[idx];
                let action = binding.action.clone();
                if matches!(action, BindingConfig::ToggleOverlay { .. }) {
                    toggle_overlay_requested = true;
                }
                self.activate_binding(&key, &action);
                last_triggered_label = Some(action.display_label());
            }
        }

        let (speed_mode, speed_mult) = self.compute_speed_modifier(&effective_pressed);
        let effective_speed = self.settings.cursor.default_speed * speed_mult;

        self.apply_stick_mouse_and_scroll(snapshot, effective_speed, dt);

        if let Ok(mut state) = overlay.write() {
            if toggle_overlay_requested {
                state.visible = !state.visible;
            }
            state.controller_connected = true;
            state.is_simulation = false;
            state.speed_mode = speed_mode;
            state.effective_cursor_speed = effective_speed;
            state.left_stick = snapshot.left_stick;
            state.right_stick = snapshot.right_stick;

            if let Some(lbl) = last_triggered_label {
                state.last_action_text = lbl;
            }

            let default_hold_ms = self.settings.overlay.hold_ring_duration_ms.max(100) as f32;

            for btn in XboxButton::ALL {
                let is_pressed = effective_pressed.contains(&btn);
                let analog = match btn {
                    XboxButton::LT => snapshot.lt,
                    XboxButton::RT => snapshot.rt,
                    _ => {
                        if is_pressed {
                            1.0
                        } else {
                            0.0
                        }
                    }
                };

                let binding_opt = self
                    .bindings
                    .iter()
                    .find(|b| b.buttons.len() == 1 && b.buttons[0] == btn);

                let show_ring = binding_opt
                    .map(|b| b.action.should_show_hold_ring())
                    .unwrap_or(false);

                let hold_progress = if is_pressed && show_ring {
                    let target_ms = binding_opt
                        .and_then(|b| b.action.hold_duration_ms())
                        .map(|ms| ms.max(100) as f32)
                        .unwrap_or(default_hold_ms);

                    if let Some(started) = self.press_started.get(&btn) {
                        let elapsed_ms = now.duration_since(*started).as_secs_f32() * 1000.0;
                        if elapsed_ms > 60.0 {
                            ((elapsed_ms - 60.0) / target_ms).clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                state.set_button(btn, is_pressed, analog, hold_progress);
            }

            for combo in &mut state.combos {
                let active = combo.buttons.iter().all(|b| effective_pressed.contains(b));
                combo.is_active = active;
                combo.hold_progress = if active && combo.show_hold_ring { 1.0 } else { 0.0 };
            }

            state.bump_revision();
        }

        self.prev_pressed = effective_pressed;
    }

    fn compute_chord_prefix_suppressed(
        &self,
        pressed: &HashSet<XboxButton>,
        already_claimed: &HashSet<XboxButton>,
    ) -> HashSet<XboxButton> {
        let mut suppressed = HashSet::new();
        for binding in &self.bindings {
            if binding.buttons.len() < 3 {
                continue;
            }
            let pressed_in_chord: Vec<XboxButton> = binding
                .buttons
                .iter()
                .copied()
                .filter(|b| pressed.contains(b) && !already_claimed.contains(b))
                .collect();

            if pressed_in_chord.len() >= 2 && pressed_in_chord.len() < binding.buttons.len() {
                for b in pressed_in_chord {
                    suppressed.insert(b);
                }
            }
        }
        suppressed
    }

    fn compute_speed_modifier(&self, pressed: &HashSet<XboxButton>) -> (SpeedMode, f32) {
        let mut mult = 1.0f32;
        let mut has_focus = false;
        let mut has_fast = false;

        for binding in &self.bindings {
            if binding.buttons.len() == 1 && pressed.contains(&binding.buttons[0]) {
                if let BindingConfig::CursorSpeed { mode, multiplier, .. } = &binding.action {
                    mult *= *multiplier;
                    match mode {
                        SpeedKind::Focus => has_focus = true,
                        SpeedKind::Fast => has_fast = true,
                    }
                }
            }
        }

        let mode = match (has_focus, has_fast) {
            (true, false) => SpeedMode::Focus,
            (false, true) => SpeedMode::Fast,
            _ => SpeedMode::Normal,
        };
        (mode, mult)
    }

    fn activate_binding(&mut self, key: &str, action: &BindingConfig) {
        let handle = match action {
            BindingConfig::Mouse { button, hold, .. } => {
                if *hold {
                    self.outputs.acquire_mouse(*button, self.send_os_events);
                    ActiveActionHandle::MouseHold(*button)
                } else {
                    if self.send_os_events {
                        win_input::tap_mouse_button(*button);
                    }
                    ActiveActionHandle::TapOnly
                }
            }
            BindingConfig::Key { keys, hold, .. } => {
                let specs: Vec<KeySpec> = keys
                    .iter()
                    .filter_map(|k| win_input::parse_key_name(k))
                    .collect();
                if *hold {
                    self.outputs.acquire_keys(&specs, self.send_os_events);
                    ActiveActionHandle::KeyHold(specs)
                } else {
                    if self.send_os_events {
                        win_input::tap_keys(&specs);
                    }
                    ActiveActionHandle::TapOnly
                }
            }
            BindingConfig::HoldModifierTap {
                hold_keys,
                tap_keys,
                ..
            } => {
                let hold_specs: Vec<KeySpec> = hold_keys
                    .iter()
                    .filter_map(|k| win_input::parse_key_name(k))
                    .collect();
                let tap_specs: Vec<KeySpec> = tap_keys
                    .iter()
                    .filter_map(|k| win_input::parse_key_name(k))
                    .collect();

                self.outputs.acquire_keys(&hold_specs, self.send_os_events);
                if self.send_os_events {
                    win_input::tap_keys(&tap_specs);
                }
                ActiveActionHandle::KeyHold(hold_specs)
            }
            BindingConfig::Macro { macro_name, .. } => {
                if let Some(macro_def) = self
                    .settings
                    .macros
                    .iter()
                    .find(|m| m.name == *macro_name)
                    .cloned()
                {
                    let keep_running = Arc::new(AtomicBool::new(true));
                    if self.send_os_events {
                        let flag = Arc::clone(&keep_running);
                        std::thread::spawn(move || execute_macro(&macro_def, &flag));
                    }
                    ActiveActionHandle::MacroLoop(keep_running)
                } else {
                    ActiveActionHandle::TapOnly
                }
            }
            BindingConfig::CursorSpeed { .. } => ActiveActionHandle::SpeedMod,
            BindingConfig::ToggleOverlay { .. } => ActiveActionHandle::ToggleOverlay,
        };

        self.active_bindings.insert(key.to_string(), handle);
    }

    fn deactivate_binding(&mut self, key: &str) {
        if let Some(handle) = self.active_bindings.remove(key) {
            match handle {
                ActiveActionHandle::MouseHold(btn) => {
                    self.outputs.release_mouse(btn, self.send_os_events);
                }
                ActiveActionHandle::KeyHold(specs) => {
                    self.outputs.release_keys(&specs, self.send_os_events);
                }
                ActiveActionHandle::MacroLoop(flag) => {
                    flag.store(false, Ordering::Relaxed);
                }
                ActiveActionHandle::TapOnly
                | ActiveActionHandle::SpeedMod
                | ActiveActionHandle::ToggleOverlay => {}
            }
        }
    }

    fn release_all_active(&mut self) {
        for (_, handle) in self.active_bindings.drain() {
            if let ActiveActionHandle::MacroLoop(flag) = handle {
                flag.store(false, Ordering::Relaxed);
            }
        }
        self.outputs.release_all(self.send_os_events);
    }

    fn apply_stick_mouse_and_scroll(
        &mut self,
        snapshot: &ControllerSnapshot,
        effective_speed: f32,
        dt: f32,
    ) {
        let dt = dt.clamp(0.0, 0.05);

        let [lx, ly] = snapshot.left_stick;
        let l_mag = (lx * lx + ly * ly).sqrt();
        if l_mag > 0.001 {
            let curve = self.settings.cursor.response_curve.max(1.0);
            let curved = l_mag.clamp(0.0, 1.0).powf(curve);
            let dir_x = lx / l_mag;
            let dir_y = ly / l_mag;

            self.cursor_accum_x += dir_x * curved * effective_speed * dt;
            self.cursor_accum_y += -dir_y * curved * effective_speed * dt;

            let dx = self.cursor_accum_x.trunc() as i32;
            let dy = self.cursor_accum_y.trunc() as i32;
            self.cursor_accum_x -= dx as f32;
            self.cursor_accum_y -= dy as f32;

            if self.send_os_events && (dx != 0 || dy != 0) {
                win_input::move_mouse(dx, dy);
            }
        } else {
            self.cursor_accum_x = 0.0;
            self.cursor_accum_y = 0.0;
        }

        let [rx, ry] = snapshot.right_stick;
        let r_mag = (rx * rx + ry * ry).sqrt();
        if r_mag > 0.001 {
            let wheel_rate = self.settings.scroll.speed * 120.0;
            let sx = if self.settings.scroll.invert_x { -rx } else { rx };
            let sy = if self.settings.scroll.invert_y { -ry } else { ry };

            self.scroll_accum_x += sx * wheel_rate * dt;
            self.scroll_accum_y += sy * wheel_rate * dt;

            let h_delta = self.scroll_accum_x.trunc() as i32;
            let v_delta = self.scroll_accum_y.trunc() as i32;
            self.scroll_accum_x -= h_delta as f32;
            self.scroll_accum_y -= v_delta as f32;

            if self.send_os_events && (v_delta != 0 || h_delta != 0) {
                win_input::scroll_mouse(v_delta, h_delta);
            }
        } else {
            self.scroll_accum_x = 0.0;
            self.scroll_accum_y = 0.0;
        }
    }
}

fn execute_macro(macro_def: &MacroDefinition, keep_running: &AtomicBool) {
    let mut held_keys: Vec<KeySpec> = Vec::new();
    let max_loops = if macro_def.hold_to_loop {
        u32::MAX
    } else {
        macro_def.loop_count.max(1)
    };

    for _ in 0..max_loops {
        if macro_def.hold_to_loop && !keep_running.load(Ordering::Relaxed) {
            break;
        }
        for step in &macro_def.steps {
            if macro_def.hold_to_loop && !keep_running.load(Ordering::Relaxed) {
                break;
            }
            match step {
                MacroStep::KeyTap { key } => {
                    if let Some(spec) = win_input::parse_key_name(key) {
                        win_input::tap_keys(&[spec]);
                    }
                }
                MacroStep::KeyDown { key } => {
                    if let Some(spec) = win_input::parse_key_name(key) {
                        win_input::set_keys(&[spec], true);
                        if !held_keys.contains(&spec) {
                            held_keys.push(spec);
                        }
                    }
                }
                MacroStep::KeyUp { key } => {
                    if let Some(spec) = win_input::parse_key_name(key) {
                        win_input::set_keys(&[spec], false);
                        held_keys.retain(|k| *k != spec);
                    }
                }
                MacroStep::MouseClick { button } => {
                    win_input::tap_mouse_button(*button);
                }
                MacroStep::DelayMs { ms } => {
                    let mut remaining = *ms;
                    while remaining > 0 {
                        if macro_def.hold_to_loop && !keep_running.load(Ordering::Relaxed) {
                            break;
                        }
                        let chunk = remaining.min(20);
                        std::thread::sleep(Duration::from_millis(chunk));
                        remaining -= chunk;
                    }
                }
            }
        }
    }

    if !held_keys.is_empty() {
        win_input::set_keys(&held_keys, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_state::OverlayState;

    #[test]
    fn rs_and_rb_share_right_click_refcount() {
        let mut mapper = InputMapper::new(AppSettings::default(), false);
        let overlay = OverlayState::new_shared();

        let mut snap = ControllerSnapshot {
            connected: true,
            ..Default::default()
        };
        snap.pressed.insert(XboxButton::RB);
        snap.pressed.insert(XboxButton::RS);
        mapper.update(&snap, 0.01, &overlay);
        assert_eq!(mapper.outputs.mouse_counts.get(&MouseButtonKind::Right), Some(&2));

        snap.pressed.remove(&XboxButton::RB);
        mapper.update(&snap, 0.01, &overlay);
        assert_eq!(mapper.outputs.mouse_counts.get(&MouseButtonKind::Right), Some(&1));

        snap.pressed.remove(&XboxButton::RS);
        mapper.update(&snap, 0.01, &overlay);
        assert_eq!(mapper.outputs.mouse_counts.get(&MouseButtonKind::Right), Some(&0));
    }

    #[test]
    fn combo_lb_rb_a_suppresses_individual_clicks_and_consumes_buttons() {
        let mut mapper = InputMapper::new(AppSettings::default(), false);
        let overlay = OverlayState::new_shared();

        let mut snap = ControllerSnapshot {
            connected: true,
            ..Default::default()
        };
        snap.pressed.insert(XboxButton::LB);
        snap.pressed.insert(XboxButton::RB);
        mapper.update(&snap, 0.01, &overlay);
        assert_eq!(
            mapper.outputs.mouse_counts.get(&MouseButtonKind::Right).copied().unwrap_or(0),
            0
        );

        snap.pressed.insert(XboxButton::A);
        mapper.update(&snap, 0.01, &overlay);
        assert!(mapper.active_bindings.contains_key("LB+RB+A"));

        snap.pressed.remove(&XboxButton::A);
        mapper.update(&snap, 0.01, &overlay);
        assert_eq!(
            mapper.outputs.mouse_counts.get(&MouseButtonKind::Left).copied().unwrap_or(0),
            0
        );
        assert_eq!(
            mapper.outputs.mouse_counts.get(&MouseButtonKind::Right).copied().unwrap_or(0),
            0
        );
    }

    #[test]
    fn x_holds_alt_until_released() {
        let mut mapper = InputMapper::new(AppSettings::default(), false);
        let overlay = OverlayState::new_shared();

        let mut snap = ControllerSnapshot {
            connected: true,
            ..Default::default()
        };
        snap.pressed.insert(XboxButton::X);
        mapper.update(&snap, 0.01, &overlay);

        let alt = win_input::parse_key_name("Alt").unwrap();
        let tab = win_input::parse_key_name("Tab").unwrap();
        assert_eq!(mapper.outputs.key_counts.get(&alt), Some(&1));
        assert_eq!(mapper.outputs.key_counts.get(&tab).copied().unwrap_or(0), 0);

        snap.pressed.remove(&XboxButton::X);
        mapper.update(&snap, 0.01, &overlay);
        assert_eq!(mapper.outputs.key_counts.get(&alt), Some(&0));
    }

    #[test]
    fn hover_link_shows_only_one_right_click_button_and_conditional_hold_ring() {
        let settings = AppSettings::default();
        let hover = InputMapper::resolve_hover_link_buttons(&settings);
        assert_eq!(hover.left_click, Some(XboxButton::A));
        assert_eq!(hover.middle_click, Some(XboxButton::LS));
        // Only ONE button (RB) is chosen for Right Click even though both RB and RS are bound
        assert_eq!(hover.right_click, Some(XboxButton::RB));

        // Conditional hold ring: X (Alt+Tab hold) shows hold ring, A (Left Click) does not
        assert!(settings.bindings["X"].should_show_hold_ring());
        assert!(!settings.bindings["A"].should_show_hold_ring());
        assert!(!settings.bindings["LB"].should_show_hold_ring());
    }

    #[test]
    fn dpad_debounces_brief_release_bounce() {
        let mut mapper = InputMapper::new(AppSettings::default(), false);
        let overlay = OverlayState::new_shared();

        let mut snap = ControllerSnapshot {
            connected: true,
            ..Default::default()
        };
        snap.pressed.insert(XboxButton::DPadDown);
        mapper.update(&snap, 0.004, &overlay);
        assert!(mapper.active_bindings.contains_key("DPadDown"));

        // Brief 8ms release bounce should NOT deactivate DPadDown
        snap.pressed.remove(&XboxButton::DPadDown);
        mapper.update(&snap, 0.008, &overlay);
        assert!(mapper.active_bindings.contains_key("DPadDown"));

        // After >25ms total unpressed, DPadDown deactivates cleanly
        mapper.update(&snap, 0.020, &overlay);
        assert!(!mapper.active_bindings.contains_key("DPadDown"));
    }
}
