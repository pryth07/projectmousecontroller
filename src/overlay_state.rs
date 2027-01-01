use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Canonical Xbox controller button & directional identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum XboxButton {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LT,
    RT,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    Start,
    Select,
    LS,
    RS,
}

impl XboxButton {
    /// Ordered list used for consistent HUD display and iteration.
    pub const ALL: [XboxButton; 16] = [
        XboxButton::A,
        XboxButton::B,
        XboxButton::X,
        XboxButton::Y,
        XboxButton::LB,
        XboxButton::RB,
        XboxButton::LT,
        XboxButton::RT,
        XboxButton::DPadUp,
        XboxButton::DPadDown,
        XboxButton::DPadLeft,
        XboxButton::DPadRight,
        XboxButton::Start,
        XboxButton::Select,
        XboxButton::LS,
        XboxButton::RS,
    ];

    /// Display short name for logs, config keys, or badges.
    pub fn short_name(self) -> &'static str {
        match self {
            XboxButton::A => "A",
            XboxButton::B => "B",
            XboxButton::X => "X",
            XboxButton::Y => "Y",
            XboxButton::LB => "LB",
            XboxButton::RB => "RB",
            XboxButton::LT => "LT",
            XboxButton::RT => "RT",
            XboxButton::DPadUp => "DPadUp",
            XboxButton::DPadDown => "DPadDown",
            XboxButton::DPadLeft => "DPadLeft",
            XboxButton::DPadRight => "DPadRight",
            XboxButton::Start => "Start",
            XboxButton::Select => "Select",
            XboxButton::LS => "LS",
            XboxButton::RS => "RS",
        }
    }

    /// Human-readable label shown in the x360ce/Ajazz GUI.
    pub fn ui_name(self) -> &'static str {
        match self {
            XboxButton::A => "A Button",
            XboxButton::B => "B Button",
            XboxButton::X => "X Button",
            XboxButton::Y => "Y Button",
            XboxButton::LB => "Left Bumper (LB)",
            XboxButton::RB => "Right Bumper (RB)",
            XboxButton::LT => "Left Trigger (LT)",
            XboxButton::RT => "Right Trigger (RT)",
            XboxButton::DPadUp => "D-Pad Up",
            XboxButton::DPadDown => "D-Pad Down",
            XboxButton::DPadLeft => "D-Pad Left",
            XboxButton::DPadRight => "D-Pad Right",
            XboxButton::Start => "Menu (Start)",
            XboxButton::Select => "View (Select)",
            XboxButton::LS => "Left Stick Click (LS)",
            XboxButton::RS => "Right Stick Click (RS)",
        }
    }

    /// Parse button name from `settings.json` (case-insensitive, supports aliases like Menu/View).
    pub fn from_config_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "a" => Some(XboxButton::A),
            "b" => Some(XboxButton::B),
            "x" => Some(XboxButton::X),
            "y" => Some(XboxButton::Y),
            "lb" | "left_bumper" | "l1" => Some(XboxButton::LB),
            "rb" | "right_bumper" | "r1" => Some(XboxButton::RB),
            "lt" | "left_trigger" | "l2" => Some(XboxButton::LT),
            "rt" | "right_trigger" | "r2" => Some(XboxButton::RT),
            "dpad_up" | "dpadup" | "up" => Some(XboxButton::DPadUp),
            "dpad_down" | "dpaddown" | "down" => Some(XboxButton::DPadDown),
            "dpad_left" | "dpadleft" | "left" => Some(XboxButton::DPadLeft),
            "dpad_right" | "dpadright" | "right" => Some(XboxButton::DPadRight),
            "start" | "menu" => Some(XboxButton::Start),
            "select" | "back" | "view" => Some(XboxButton::Select),
            "ls" | "l3" | "left_stick_click" => Some(XboxButton::LS),
            "rs" | "r3" | "right_stick_click" => Some(XboxButton::RS),
            _ => None,
        }
    }
}

/// Real-time input & animation state for a single Xbox button or trigger.
#[derive(Debug, Clone)]
pub struct ButtonInputState {
    pub is_pressed: bool,
    /// Analog/trigger value in `0.0..=1.0` (digital buttons use `0.0` or `1.0`).
    pub analog_value: f32,
    /// Hold duration progress in `0.0..=1.0` for drawing the outer circular progress ring.
    pub hold_progress: f32,
    /// Whether this button's assigned function should display the GTA-6 circular hold progress ring.
    pub show_hold_ring: bool,
    /// Macro/action description displayed next to the button icon in the HUD.
    pub action_label: String,
}

impl Default for ButtonInputState {
    fn default() -> Self {
        Self {
            is_pressed: false,
            analog_value: 0.0,
            hold_progress: 0.0,
            show_hold_ring: false,
            action_label: String::new(),
        }
    }
}

/// Aggregated state for the 4-way D-Pad cluster.
#[derive(Debug, Clone, Default)]
pub struct DPadState {
    pub up: ButtonInputState,
    pub down: ButtonInputState,
    pub left: ButtonInputState,
    pub right: ButtonInputState,
    /// Combined HUD label (e.g. "ARROW KEYS").
    pub cluster_label: String,
}

impl DPadState {
    pub fn max_hold_progress(&self) -> f32 {
        let mut max_p = 0.0f32;
        for b in [&self.up, &self.down, &self.left, &self.right] {
            if b.show_hold_ring {
                max_p = max_p.max(b.hold_progress);
            }
        }
        max_p
    }

    pub fn any_show_hold_ring(&self) -> bool {
        self.up.show_hold_ring
            || self.down.show_hold_ring
            || self.left.show_hold_ring
            || self.right.show_hold_ring
    }
}

/// Represents a combo/chord entry shown in the HUD.
#[derive(Debug, Clone)]
pub struct ComboHudEntry {
    pub buttons: Vec<XboxButton>,
    pub action_label: String,
    pub is_active: bool,
    pub hold_progress: f32,
    pub show_hold_ring: bool,
}

/// Cursor speed mode reflected in the HUD header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedMode {
    Normal,
    Focus,
    Fast,
}

impl SpeedMode {
    pub fn label(self) -> &'static str {
        match self {
            SpeedMode::Normal => "1.0x NORMAL",
            SpeedMode::Focus => "0.5x FOCUS",
            SpeedMode::Fast => "2.0x FAST",
        }
    }
}

/// Which controller button currently triggers each link-hover mouse action (from `settings.json`).
#[derive(Debug, Clone)]
pub struct HoverLinkButtons {
    pub left_click: Option<XboxButton>,
    #[allow(dead_code)]
    pub middle_click: Option<XboxButton>,
    /// Only ONE button is displayed for right-click even if both RS & RB are bound.
    #[allow(dead_code)]
    pub right_click: Option<XboxButton>,
}

impl Default for HoverLinkButtons {
    fn default() -> Self {
        Self {
            left_click: Some(XboxButton::A),
            middle_click: Some(XboxButton::LS),
            right_click: Some(XboxButton::RB),
        }
    }
}

/// Thread-safe shared state between controller backend and the UI/overlays.
#[derive(Debug, Clone)]
pub struct OverlayState {
    /// Controls whether the main HUD overlay is shown (`true` = fade in, `false` = fade out).
    pub visible: bool,
    pub shifted: bool,
    pub wheel: Option<crate::radial::Wheel>,
    pub last_input: std::time::Instant,
    /// True if a physical Xbox controller (or dummy simulation) is active.
    pub power: crate::battery::Monitor,
    pub battery: Option<String>,
    pub keyboard: Option<crate::keyboard::Keyboard>,
    pub controller_connected: bool,
    /// True when running in dummy simulation mode instead of hardware XInput.
    pub is_simulation: bool,
    /// Current cursor speed mode and effective px/s.
    pub speed_mode: SpeedMode,
    pub effective_cursor_speed: f32,
    /// Normalized stick positions `(-1.0..=1.0)`.
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
    // A HUD frame may span multiple XInput polls, especially with the editor open.
    hud_peaks: [Option<([f32; 2], std::time::Instant)>; 2],
    /// State for individual buttons (`A`, `B`, `X`, `Y`, `LB`, `RB`, `LT`, `RT`, `Start`, `Select`, `LS`, `RS`).
    pub buttons: HashMap<XboxButton, ButtonInputState>,
    /// Dedicated 4-way D-Pad state.
    pub dpad: DPadState,
    /// Configured multi-button chords (e.g. `LB+RB+A` -> `Ctrl + W`).
    pub combos: Vec<ComboHudEntry>,
    /// Resolved buttons for the near-cursor clickable/link-select prompt.
    pub hover_link_buttons: HoverLinkButtons,
    /// True when the Windows cursor is hovering over a clickable/link select (`IDC_HAND`) or simulated.
    pub cursor_hovering_link: bool,
    /// Preview toggle to simulate holding the Left Click button for testing the hold progress ring.
    pub demo_hold_left_click: bool,
    /// When true, overlays temporarily unlock mouse passthrough so user can drag them directly on desktop.
    pub overlay_drag_unlocked: bool,
    /// Cursor screen position in physical Windows pixels `(x, y)`.
    pub cursor_screen_pos: [i32; 2],
    /// Optional status text for last triggered macro.
    pub last_action_text: String,
    /// Monotonically incremented whenever backend modifies state so UI knows to repaint.
    pub revision: u64,
}

pub type SharedOverlayState = Arc<RwLock<OverlayState>>;

impl Default for OverlayState {
    fn default() -> Self {
        let mut buttons = HashMap::new();
        for btn in [
            XboxButton::A,
            XboxButton::B,
            XboxButton::X,
            XboxButton::Y,
            XboxButton::LB,
            XboxButton::RB,
            XboxButton::LT,
            XboxButton::RT,
            XboxButton::Start,
            XboxButton::Select,
            XboxButton::LS,
            XboxButton::RS,
        ] {
            buttons.insert(btn, ButtonInputState::default());
        }

        Self {
            visible: true,
            shifted: false,
            wheel: None,
            last_input: std::time::Instant::now(),
            keyboard: None, battery:None, power: Default::default(),
            controller_connected: false,
            is_simulation: false,
            speed_mode: SpeedMode::Normal,
            effective_cursor_speed: 1200.0,
            left_stick: [0.0, 0.0],
            right_stick: [0.0, 0.0],
            hud_peaks: [None; 2],
            buttons,
            dpad: DPadState {
                cluster_label: "ARROW KEYS".to_string(),
                ..Default::default()
            },
            combos: Vec::new(),
            hover_link_buttons: HoverLinkButtons::default(),
            cursor_hovering_link: false,
            demo_hold_left_click: false,
            overlay_drag_unlocked: false,
            cursor_screen_pos: [0, 0],
            last_action_text: String::new(),
            revision: 1,
        }
    }
}

impl OverlayState {
    pub fn record_sticks(&mut self, left: [f32; 2], right: [f32; 2], now: std::time::Instant) {
        self.left_stick = left;
        self.right_stick = right;
        for (peak, axis) in self.hud_peaks.iter_mut().zip([left, right]) {
            let [x, y] = axis;
            if peak.is_none_or(|([px, py], at)| {
                now.duration_since(at).as_millis() >= 50 || x * x + y * y >= px * px + py * py
                    || x * px + y * py < 0.
            }) {
                *peak = Some((axis, now));
            }
        }
    }

    pub fn hud_snapshot(&mut self) -> Self {
        let peaks = std::mem::take(&mut self.hud_peaks);
        let mut snapshot = self.clone();
        if self.controller_connected && !self.is_simulation {
            for (peak, axis) in peaks.into_iter().zip([&mut snapshot.left_stick, &mut snapshot.right_stick]) {
                if let Some((v, time)) = peak {
                    if time.elapsed().as_millis() < 50 {
                        *axis = v;
                    }
                }
            }
        }
        snapshot
    }

    pub fn new_shared() -> SharedOverlayState {
        Arc::new(RwLock::new(Self::default()))
    }

    pub fn set_button(&mut self, button: XboxButton, is_pressed: bool, analog_value: f32, hold_progress: f32) {
        let analog = analog_value.clamp(0.0, 1.0);
        let progress = hold_progress.clamp(0.0, 1.0);
        let entry = match button {
            XboxButton::DPadUp => &mut self.dpad.up,
            XboxButton::DPadDown => &mut self.dpad.down,
            XboxButton::DPadLeft => &mut self.dpad.left,
            XboxButton::DPadRight => &mut self.dpad.right,
            other => self.buttons.entry(other).or_default(),
        };
        entry.is_pressed = is_pressed;
        entry.analog_value = analog;
        entry.hold_progress = if entry.show_hold_ring { progress } else { 0.0 };
    }

    pub fn set_button_meta(&mut self, button: XboxButton, label: impl Into<String>, show_hold_ring: bool) {
        let label = label.into();
        let entry = match button {
            XboxButton::DPadUp => &mut self.dpad.up,
            XboxButton::DPadDown => &mut self.dpad.down,
            XboxButton::DPadLeft => &mut self.dpad.left,
            XboxButton::DPadRight => &mut self.dpad.right,
            other => self.buttons.entry(other).or_default(),
        };
        entry.action_label = label;
        entry.show_hold_ring = show_hold_ring;
    }

    pub fn button_state(&self, button: XboxButton) -> ButtonInputState {
        match button {
            XboxButton::DPadUp => self.dpad.up.clone(),
            XboxButton::DPadDown => self.dpad.down.clone(),
            XboxButton::DPadLeft => self.dpad.left.clone(),
            XboxButton::DPadRight => self.dpad.right.clone(),
            other => self.buttons.get(&other).cloned().unwrap_or_default(),
        }
    }

    pub fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}
