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
    shifted: bool,
    wheel: Option<crate::radial::Wheel>,
    keyboard: Option<crate::keyboard::Keyboard>,
    wait_neutral: bool,
    combo_used: bool,
    suppress_scroll: bool,
    pending_bumper: Option<(XboxButton, f32)>,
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

fn opens_task_switcher(action: &BindingConfig) -> bool {
    matches!(action, BindingConfig::HoldModifierTap { hold_keys, tap_keys, .. }
        if hold_keys.iter().any(|k| win_input::parse_key_name(k).is_some_and(|s| s.vk == 0x12))
        && tap_keys.iter().any(|k| win_input::parse_key_name(k).is_some_and(|s| s.vk == 0x09)))
}

fn is_dpad_arrow(binding: &ParsedBinding) -> bool {
    use XboxButton::*;
    matches!(binding.buttons.as_slice(), [DPadUp | DPadDown | DPadLeft | DPadRight])
        && matches!(&binding.action, BindingConfig::Key { keys, .. }
            if keys.len() == 1 && win_input::parse_key_name(&keys[0])
                .is_some_and(|spec| (0x25..=0x28).contains(&spec.vk)))
}

impl InputMapper {
    pub fn new(settings: AppSettings, send_os_events: bool) -> Self {
        let bindings = settings.for_layer(false).parsed_bindings();
        Self {
            settings,
            bindings,
            shifted: false,
            wheel: None,
            keyboard: None, wait_neutral: false,
            combo_used: false,
            suppress_scroll: false,
            pending_bumper: None,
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

    pub fn wheel_open(&self) -> bool {
        self.wheel.is_some()
    }

    /// Hot-reload settings edited in the Main GUI without restarting.
    pub fn reload_settings(&mut self, settings: AppSettings, overlay: &SharedOverlayState) {
        self.release_all_active();
        self.wheel = None;
        self.pending_bumper = None;
        self.settings = settings;
        self.shifted = self.settings.shift_enabled && self.prev_pressed.contains(&self.settings.shift_button);
        self.bindings = self.settings.for_layer(self.shifted).parsed_bindings();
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
        let hover_buttons = Self::resolve_hover_link_buttons(&self.settings.for_layer(self.shifted));

        if let Ok(mut state) = overlay.write() {
            state.effective_cursor_speed = self.settings.cursor.default_speed;
            state.hover_prompt_enabled = self.settings.overlay.cursor_hover_prompt;
            state.hover_link_buttons = hover_buttons;
            state.shifted = self.shifted;
            state.wheel = self.wheel.clone();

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

            if self.settings.shift_enabled {
                state.set_button_meta(self.settings.shift_button, "Hold for Shift", false);
            }
            state.dpad.cluster_label = if self.shifted { "D-PAD" } else { "ARROW KEYS" }.to_string();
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
            self.keyboard=None;
            self.wait_neutral=false;
        } else if self.wait_neutral || self.keyboard.is_some() {
            if self.wait_neutral {
                self.wait_neutral=!snapshot.pressed.is_empty() || snapshot.left_stick.iter().chain(snapshot.right_stick.iter()).any(|v|v.abs()>0.4);
            } else if let Some(k)=&mut self.keyboard {
                if k.update(snapshot,&self.prev_pressed,dt,self.send_os_events,self.settings.overlay.keyboard) {
                    self.keyboard=None;
                    self.wait_neutral=true;
                }
            }
            self.prev_pressed=snapshot.pressed.clone();
            if let Ok(mut state)=overlay.write(){
                state.keyboard=self.keyboard.clone();
                state.bump_revision();
            }
            return;
        }
        use XboxButton::{LB, RB};
        let both = snapshot.pressed.contains(&LB) && snapshot.pressed.contains(&RB);
        let opening = snapshot.connected && self.settings.radial_enabled && both;
        // A physical shortcut owns the entire gesture, including bumper release.
        let mut selected_action = None;
        if !opening {
            if let Some(wheel) = self.wheel.take() {
                if snapshot.connected && !self.combo_used && snapshot.pressed.iter().all(|b| matches!(b, LB | RB)) {
                    selected_action = wheel.selected
                        .filter(|&slot| crate::radial::direction(snapshot.right_stick) == Some(slot))
                        .and_then(|slot| self.settings.wheel_actions.get(crate::radial::NAMES[slot]))
                        .cloned();
                }
            }
            self.combo_used = false;
        }
        if !snapshot.connected || snapshot.right_stick == [0.0; 2] {
            self.suppress_scroll = false;
        }

        let shifted = snapshot.connected && self.settings.shift_enabled
            && snapshot.pressed.contains(&self.settings.shift_button);
        if shifted != self.shifted {
            self.release_all_active();
            // Do not re-fire a held key as a different action on the other layer.
            self.consumed_buttons.extend(self.prev_pressed.iter().copied());
            self.shifted = shifted;
            self.bindings = self.settings.for_layer(shifted).parsed_bindings();
            self.sync_labels_to_overlay(overlay);
        }

        if !snapshot.connected {
            self.release_all_active();
            self.pending_bumper = None;
            self.press_started.clear();
            self.prev_pressed.clear();
            self.consumed_buttons.clear();
            self.dpad_release_elapsed.clear();
            if let Ok(mut state) = overlay.write() {
                state.wheel = None;
                state.keyboard=None;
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

        // Keep a navigation tap latched through short contact dropouts.
        let navigating = self.bindings.iter().any(|b| {
            opens_task_switcher(&b.action) && self.active_bindings.contains_key(&b.raw_trigger)
        });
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
                let grace = if navigating { 0.055 } else { 0.025 };
                if *elapsed < grace {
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

        if opening {
            self.suppress_scroll = true;
            self.combo_used |= snapshot.pressed.iter().any(|b| !matches!(b, LB | RB));
            self.consumed_buttons.extend(effective_pressed.iter().copied());
            if self.wheel.is_none() {
                self.wheel = Some(crate::radial::Wheel {
                    transparency: self.settings.radial_transparency,
                    size_percent: self.settings.radial_size_percent,
                    labels: crate::radial::NAMES.map(|name| self.settings.wheel_actions.get(name)
                        .map(BindingConfig::display_label).unwrap_or_default()),
                    selected: None,
                });
            }
        }

        // Allow slightly staggered bumper presses without leaking Ctrl/right click.
        let mut delayed = None;
        if self.settings.radial_enabled && !opening {
            if let Some((btn, elapsed)) = self.pending_bumper.take() {
                if !effective_pressed.contains(&btn) {
                    if !self.consumed_buttons.contains(&btn) {
                        effective_pressed.insert(btn);
                    }
                } else if elapsed + dt < 0.08 && effective_pressed.len() == 1 {
                    self.pending_bumper = Some((btn, elapsed + dt));
                    delayed = Some(btn);
                }
            } else if effective_pressed.len() == 1 {
                delayed = [LB, RB].into_iter().find(|btn| effective_pressed.contains(btn)
                    && !self.prev_pressed.contains(btn));
                self.pending_bumper = delayed.map(|btn| (btn, 0.0));
            }
        } else {
            self.pending_bumper = None;
        }

        // Longest combos first.
        let mut desired_active: Vec<(usize, String)> = Vec::new();
        let mut claim_used: HashSet<XboxButton> = HashSet::new();

        for (idx, binding) in self.bindings.iter().enumerate() {
            if binding.buttons.len() <= 1 || (opening && (binding.buttons.len() < 3
                || !binding.buttons.contains(&LB) || !binding.buttons.contains(&RB))) {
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
                && delayed != Some(btn)
                && !claim_used.contains(&btn)
                && !self.consumed_buttons.contains(&btn)
                && !prefix_suppressed.contains(&btn)
            {
                desired_active.push((idx, binding.raw_trigger.clone()));
            }
        }

        // If Alt+Tab and a direction arrive in one poll, open the switcher first.
        let switching = desired_active.iter()
            .any(|(idx, _)| opens_task_switcher(&self.bindings[*idx].action));
        if switching && self.settings.native_alt_tab_dpad {
            // The switcher can read the physical controller itself. Keep the HUD
            // input intact, but suppress synthesized arrows until physical release,
            // even if Alt is released before the direction.
            desired_active.retain(|(idx, _)| {
                let binding = &self.bindings[*idx];
                if is_dpad_arrow(binding) {
                    self.consumed_buttons.insert(binding.buttons[0]);
                    false
                } else {
                    true
                }
            });
        } else if switching {
            desired_active.sort_by_key(|(idx, _)| is_dpad_arrow(&self.bindings[*idx]));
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
        let mut open_keyboard=false;
        let mut toggle_overlay_requested = false;
        if let Some(wheel) = &mut self.wheel {
            wheel.selected = if self.combo_used { None } else {
                crate::radial::direction(snapshot.right_stick)
            };
        }
        if let Some(mut action) = selected_action {
            open_keyboard=matches!(action,BindingConfig::Keyboard{..});
            toggle_overlay_requested = matches!(action, BindingConfig::ToggleOverlay { .. });
            last_triggered_label = Some(action.display_label());
            match &mut action {
                BindingConfig::Key { hold, .. } | BindingConfig::Mouse { hold, .. } => *hold = false,
                _ => {}
            }
            self.activate_binding("wheel", &action);
            self.deactivate_binding("wheel");
        }

        for (idx, key) in desired_active {
            if !self.active_bindings.contains_key(&key) {
                let binding = &self.bindings[idx];
                let mut action = binding.action.clone();
                if switching && is_dpad_arrow(binding) {
                    // Send down/up together. TapOnly remains active until a stable release.
                    if let BindingConfig::Key { hold, .. } = &mut action {
                        *hold = false;
                    }
                }
                open_keyboard|=matches!(action,BindingConfig::Keyboard{..});
                if matches!(action, BindingConfig::ToggleOverlay { .. }) {
                    toggle_overlay_requested = true;
                }
                self.activate_binding(&key, &action);
                last_triggered_label = Some(action.display_label());
            }
        }

        if open_keyboard {
            self.release_all_active();
            self.wheel=None;
            self.pending_bumper=None;
            self.dpad_release_elapsed.clear();
            self.press_started.clear();
            self.consumed_buttons.clear();
            self.prev_pressed.clear();
            self.keyboard=Some(Default::default());
            self.wait_neutral=true;
            if let Ok(mut state)=overlay.write(){
                state.keyboard=self.keyboard.clone();
                state.wheel=None;
                for btn in XboxButton::ALL {state.set_button(btn,false,0.,0.);}
                for combo in &mut state.combos{combo.is_active=false;combo.hold_progress=0.;}
                state.bump_revision();
            }
            return;
        }
        let (speed_mode, speed_mult) = self.compute_speed_modifier(&effective_pressed);
        let effective_speed = self.settings.cursor.default_speed * speed_mult;

        self.apply_stick_mouse_and_scroll(snapshot, effective_speed, dt);

        if let Ok(mut state) = overlay.write() {
            if toggle_overlay_requested {
                state.visible = !state.visible;
            }
            if !effective_pressed.is_empty() || snapshot.left_stick != [0.0; 2]
                || snapshot.right_stick != [0.0; 2] {
                state.last_input = now;
            }
            state.wheel = self.wheel.clone();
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
            if binding.buttons.len() < 3 || (self.settings.radial_enabled
                && crate::radial::KEYS.contains(&binding.raw_trigger.as_str())) {
                continue;
            }
            let pressed_in_chord: Vec<XboxButton> = binding
                .buttons
                .iter()
                .copied()
                .filter(|b| pressed.contains(b) && !already_claimed.contains(b))
                .collect();

            // A held Shift is already implicit in the layer. It cannot by itself
            // turn an ordinary layer shortcut into a pending three-button chord.
            let implicit = usize::from(self.shifted && pressed_in_chord.contains(&self.settings.shift_button));
            if pressed_in_chord.len() >= 2 + implicit && pressed_in_chord.len() < binding.buttons.len() {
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
                if let Some(mut macro_def) = self
                    .settings
                    .macros
                    .iter()
                    .find(|m| m.name == *macro_name)
                    .cloned()
                {
                    if key == "wheel" {
                        macro_def.hold_to_loop = false;
                        macro_def.loop_count = 1;
                    }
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
            BindingConfig::Keyboard{..} | BindingConfig::ToggleOverlay { .. } => ActiveActionHandle::ToggleOverlay,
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

        let [rx, ry] = if self.suppress_scroll { [0.0; 2] } else { snapshot.right_stick };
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
    fn shift_releases_outputs_and_does_not_replay_held_buttons() {
        let mut cfg = AppSettings::default();
        cfg.shift_enabled = true;
        cfg.shift_bindings = cfg.bindings.clone();
        cfg.shift_bindings.insert("A".into(), cfg.bindings["RB"].clone());
        cfg.shift_bindings.remove("RB");
        cfg.shift_bindings.remove("RS");
        let overlay = OverlayState::new_shared();
        let mut mapper = InputMapper::new(cfg, false);
        let mut snap = ControllerSnapshot { connected: true, ..Default::default() };
        snap.pressed.insert(XboxButton::LB);
        snap.pressed.insert(XboxButton::A);
        mapper.update(&snap, 0.01, &overlay);
        assert!(overlay.read().unwrap().shifted);
        assert!(mapper.active_bindings.contains_key("A"));
        assert!(!mapper.active_bindings.contains_key("LB"));
        assert_eq!(overlay.read().unwrap().hover_link_buttons.right_click, Some(XboxButton::A));
        snap.pressed.remove(&XboxButton::LB);
        mapper.update(&snap, 0.01, &overlay);
        assert!(mapper.active_bindings.is_empty());
        assert!(!overlay.read().unwrap().shifted);
        snap.pressed.clear();
        mapper.update(&snap, 0.01, &overlay);
        snap.pressed.insert(XboxButton::A);
        mapper.update(&snap, 0.01, &overlay);
        assert!(mapper.active_bindings.contains_key("A"));
    }

    #[test]
    fn analog_slot_commits_once_unless_centered_or_a_chord_was_used() {
        use XboxButton::*;
        for (center, combo, empty) in [
            (false, false, false), (true, false, false),
            (false, true, false), (false, false, true),
        ] {
            let mut cfg = AppSettings::default();
            assert!(cfg.wheel_actions.is_empty());
            assert_eq!(cfg.radial_size_percent, 50.0);
            assert_eq!(cfg.radial_transparency, 30.0);
            cfg.wheel_actions.insert("Right".into(), cfg.bindings["LB+RB+Select"].clone());
            let saved = serde_json::to_string(&cfg).unwrap();
            let mut mapper = InputMapper::new(serde_json::from_str(&saved).unwrap(), false);
            let overlay = OverlayState::new_shared();
            mapper.sync_labels_to_overlay(&overlay);
            let before = overlay.read().unwrap().visible;
            let mut snap = ControllerSnapshot { connected: true, right_stick: [1.0, 0.0], ..Default::default() };
            snap.pressed.extend([LB, RB]);
            mapper.update(&snap, 0.01, &overlay);
            let wheel = overlay.read().unwrap().wheel.clone().unwrap();
            assert_eq!(wheel.selected, Some(2));
            assert_eq!(wheel.labels[2], "Toggle Overlay");
            assert_eq!(mapper.scroll_accum_x, 0.0);
            if combo {
                snap.pressed.insert(A);
                mapper.update(&snap, 0.01, &overlay);
                assert!(mapper.active_bindings.contains_key("LB+RB+A"));
                snap.pressed.remove(&A);
                mapper.update(&snap, 0.01, &overlay);
            }
            if empty {
                snap.right_stick = [-1.0, 0.0];
                mapper.update(&snap, 0.01, &overlay);
                let wheel = overlay.read().unwrap().wheel.clone().unwrap();
                assert_eq!(wheel.selected, Some(6));
                assert!(wheel.labels[6].is_empty());
            }
            if center { snap.right_stick = [0.0; 2]; }
            snap.pressed.remove(&LB);
            for _ in 0..4 { mapper.update(&snap, 0.01, &overlay); }
            assert_eq!(overlay.read().unwrap().visible != before, !center && !combo && !empty);
            assert_eq!(mapper.scroll_accum_x, 0.0);
        }
    }

    #[test]
    fn radial_chords_fire_on_button_down_only() {
        use XboxButton::*;
        for shift_enabled in [false, true] {
            let mut cfg = AppSettings::default();
            cfg.shift_enabled = shift_enabled;
            cfg.shift_bindings = cfg.bindings.clone();
            let overlay = OverlayState::new_shared();
            let mut mapper = InputMapper::new(cfg, false);
            mapper.sync_labels_to_overlay(&overlay);
            let mut snap = ControllerSnapshot { connected: true, ..Default::default() };
            snap.pressed.insert(RB);
            mapper.update(&snap, 0.01, &overlay);
            snap.pressed.insert(LB);
            snap.right_stick = [1.0, 0.0];
            for _ in 0..20 { mapper.update(&snap, 0.01, &overlay); }
            assert!(mapper.active_bindings.is_empty());
            let before = overlay.read().unwrap().visible;
            for (button, slot) in [(A, 4), (B, 2), (Y, 0), (Select, 6)] {
                snap.pressed.insert(button);
                for _ in 0..10 { mapper.update(&snap, 0.01, &overlay); }
                assert_eq!(mapper.active_bindings.len(), 1);
                assert!(mapper.active_bindings.contains_key(crate::radial::KEYS[slot]));
                let state = overlay.read().unwrap();
                assert!(state.wheel.as_ref().unwrap().selected.is_none());
                assert!(state.wheel.as_ref().unwrap().labels.iter().all(String::is_empty));
                assert!(state.combos.iter().any(|c| c.is_active && c.buttons.contains(&button)));
                drop(state);
                snap.pressed.remove(&button);
                mapper.update(&snap, 0.01, &overlay);
                assert!(mapper.active_bindings.is_empty());
            }
            assert_ne!(overlay.read().unwrap().visible, before);
            snap.pressed.insert(LS);
            mapper.update(&snap, 0.01, &overlay);
            assert!(mapper.active_bindings.is_empty());
            snap.pressed.remove(&LB);
            mapper.update(&snap, 0.01, &overlay);
            assert!(overlay.read().unwrap().wheel.is_none());
            assert!(mapper.active_bindings.is_empty());
            assert_ne!(overlay.read().unwrap().visible, before);
        }
    }

    #[test]
    fn shifted_chords_take_priority_and_disconnect_resets_layer() {
        let mut cfg = AppSettings::default();
        cfg.radial_enabled = false;
        cfg.shift_enabled = true;
        cfg.shift_bindings = cfg.bindings.clone();
        let overlay = OverlayState::new_shared();
        let mut mapper = InputMapper::new(cfg, false);
        let mut snap = ControllerSnapshot { connected: true, ..Default::default() };
        snap.pressed.extend([XboxButton::LB, XboxButton::RB, XboxButton::A]);
        mapper.update(&snap, 0.01, &overlay);
        assert!(mapper.active_bindings.contains_key("LB+RB+A"));
        assert_eq!(mapper.active_bindings.len(), 1);
        snap.connected = false;
        mapper.update(&snap, 0.01, &overlay);
        assert!(!overlay.read().unwrap().shifted);
        assert!(mapper.active_bindings.is_empty());
    }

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
        let mut mapper = InputMapper::new(AppSettings { radial_enabled: false, ..Default::default() }, false);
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
    fn native_alt_tab_never_injects_arrows_or_replays_them_on_exit() {
        use XboxButton::*;
        let cfg: AppSettings = serde_json::from_str(include_str!("../settings.json")).unwrap();
        for direction in [DPadLeft, DPadRight, DPadUp, DPadDown] {
            let mut mapper = InputMapper::new(cfg.clone(), false);
            let overlay = OverlayState::new_shared();
            let mut snap = ControllerSnapshot { connected: true, ..Default::default() };
            snap.pressed.insert(X);
            mapper.update(&snap, 0.004, &overlay);
            snap.pressed.insert(direction);
            for _ in 0..50 {
                mapper.update(&snap, 0.004, &overlay);
                assert!(mapper.active_bindings.contains_key("X"));
                assert!(!mapper.active_bindings.contains_key(direction.short_name()));
                assert!(overlay.read().unwrap().button_state(direction).is_pressed);
            }
            snap.pressed.remove(&X);
            mapper.update(&snap, 0.004, &overlay);
            assert!(mapper.active_bindings.is_empty());
            snap.pressed.clear();
            mapper.update(&snap, 0.060, &overlay);
            snap.pressed.insert(direction);
            mapper.update(&snap, 0.004, &overlay);
            assert!(matches!(mapper.active_bindings.get(direction.short_name()),
                Some(ActiveActionHandle::KeyHold(_))));
        }
    }

    #[test]
    fn alt_tab_arrows_tap_once_and_rearm_after_stable_release() {
        use XboxButton::*;
        for direction in [DPadLeft, DPadRight, DPadUp, DPadDown] {
            let cfg = AppSettings { native_alt_tab_dpad: false, ..Default::default() };
            let mut mapper = InputMapper::new(cfg, false);
            let overlay = OverlayState::new_shared();
            let mut snap = ControllerSnapshot { connected: true, ..Default::default() };
            let key = direction.short_name();
            snap.pressed.extend([X, direction]);
            mapper.update(&snap, 0.004, &overlay);
            assert!(matches!(mapper.active_bindings.get(key), Some(ActiveActionHandle::TapOnly)));
            let first = mapper.press_started[&direction];
            for _ in 0..100 {
                mapper.update(&snap, 0.004, &overlay);
            }
            snap.pressed.remove(&direction);
            mapper.update(&snap, 0.035, &overlay);
            assert!(mapper.active_bindings.contains_key(key));
            snap.pressed.insert(direction);
            mapper.update(&snap, 0.004, &overlay);
            assert_eq!(mapper.press_started[&direction], first);
            assert_eq!(mapper.outputs.key_counts[&win_input::parse_key_name("Alt").unwrap()], 1);
            snap.pressed.remove(&direction);
            mapper.update(&snap, 0.060, &overlay);
            assert!(!mapper.active_bindings.contains_key(key));
            snap.pressed.insert(direction);
            mapper.update(&snap, 0.004, &overlay);
            assert!(matches!(mapper.active_bindings.get(key), Some(ActiveActionHandle::TapOnly)));
            snap.pressed.clear();
            mapper.update(&snap, 0.060, &overlay);
            snap.pressed.insert(direction);
            mapper.update(&snap, 0.004, &overlay);
            assert!(matches!(mapper.active_bindings.get(key), Some(ActiveActionHandle::KeyHold(_))));
        }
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

#[cfg(test)]
#[test]
fn keyboard_from_wheel_closes_on_disconnect(){
    use crate::overlay_state::OverlayState;
    let mut cfg=AppSettings::default();
    cfg.wheel_actions.insert("Right".into(),BindingConfig::Keyboard{label:None});
    let state=OverlayState::new_shared();
    let mut mapper=InputMapper::new(cfg,false);
    let mut snap=ControllerSnapshot{connected:true,right_stick:[1.,0.],..Default::default()};
    snap.pressed.extend([XboxButton::LB,XboxButton::RB]);
    mapper.update(&snap,0.01,&state);
    snap.pressed.clear();
    mapper.update(&snap,0.01,&state);
    assert!(state.read().unwrap().keyboard.is_some());
    mapper.update(&ControllerSnapshot::default(),0.01,&state);
    assert!(state.read().unwrap().keyboard.is_none());
    assert!(!mapper.wait_neutral);
}
