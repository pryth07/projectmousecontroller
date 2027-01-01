use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use crate::overlay_state::XboxButton;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterfaceSize {
    #[default]
    Auto,
    P90,
    P100,
    P115,
    P130,
    P150,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StudioTheme {
    #[default]
    ViceSunset,
    Monochrome,
    Custom(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudMode {
    Full,
    Compact,
    Adaptive,
    AutoHide,
    OnDemand,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomTheme {
    pub name: String,
    /// Base, surface, accent and text as 24-bit RGB.
    pub colors: [u32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub interface_size: InterfaceSize,
    pub theme: StudioTheme,
    pub custom_themes: Vec<CustomTheme>,
    /// Leave D-pad navigation to Windows while the mapper holds Alt for Alt+Tab.
    pub native_alt_tab_dpad: bool,
    pub radial_enabled: bool,
    pub radial_transparency: f32,
    pub radial_size_percent: f32,
    pub wheel_actions: BTreeMap<String, BindingConfig>,
    pub shift_enabled: bool,
    pub shift_button: XboxButton,
    pub shift_bindings: BTreeMap<String, BindingConfig>,
    pub wireless_dongle: bool,
    pub controller_index: u32,
    pub poll_rate_hz: u32,
    pub cursor: CursorSettings,
    pub scroll: ScrollSettings,
    pub overlay: OverlaySettings,
    pub macros: Vec<MacroDefinition>,
    /// Action signatures whose duplicate-assignment warnings have been ignored by the user.
    pub ignored_duplicate_warnings: Vec<String>,
    /// Map of button or chord (e.g. "A", "LB+RB+A") -> action.
    pub bindings: BTreeMap<String, BindingConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorSettings {
    pub default_speed: f32,
    pub focus_multiplier: f32,
    pub fast_multiplier: f32,
    pub left_stick_deadzone: f32,
    pub trigger_threshold: f32,
    pub response_curve: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrollSettings {
    pub speed: f32,
    pub right_stick_deadzone: f32,
    pub invert_y: bool,
    pub invert_x: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    pub keyboard: crate::keyboard::Options,
    pub hud_mode: HudMode,
    pub idle_seconds: f32,
    pub demand_button: XboxButton,
    pub visible_on_start: bool,
    /// Horizontal screen position percentage `0.0` (left) .. `100.0` (right). Default: `0.0`.
    pub horizontal_pos: f32,
    /// Vertical screen position percentage `0.0` (top) .. `100.0` (bottom). Default: `100.0` (bottom-left).
    pub vertical_pos: f32,
    /// Preserve the work-area position for defaults and profiles saved before edge placement.
    pub hud_use_work_area: bool,
    /// Scale factor for the Main HUD overlay (`0.55` .. `1.50`). Default: `1.00`.
    pub hud_scale: f32,
    /// Optional subtle HUD background opacity `0.0` .. `100.0`. Default: `0.0` (fully transparent).
    pub background_opacity: f32,
    /// Show bottom-right action prompt when hovering clickable/link select (`IDC_HAND`).
    pub cursor_hover_prompt: bool,
    /// Horizontal screen position percentage `0.0` (left) .. `100.0` (right) for the link pop-up.
    pub hover_horizontal_pos: f32,
    /// Vertical screen position percentage `0.0` (top) .. `100.0` (bottom) for the link pop-up.
    pub hover_vertical_pos: f32,
    /// Scale factor for the clickable-link pop-up (`0.55` .. `1.60`). Default: `1.00`.
    pub hover_scale: f32,
    /// Optional subtle background opacity `0.0` .. `100.0` for the link pop-up. Default: `0.0` (transparent).
    pub hover_background_opacity: f32,
    pub width: f32,
    pub height: f32,
    pub hold_ring_duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButtonKind {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl MouseButtonKind {
    pub const ALL: [MouseButtonKind; 5] = [
        MouseButtonKind::Left,
        MouseButtonKind::Right,
        MouseButtonKind::Middle,
        MouseButtonKind::Back,
        MouseButtonKind::Forward,
    ];

    pub fn default_label(self) -> &'static str {
        match self {
            MouseButtonKind::Left => "Left Click",
            MouseButtonKind::Right => "Right Click",
            MouseButtonKind::Middle => "Middle Click",
            MouseButtonKind::Back => "Mouse Back",
            MouseButtonKind::Forward => "Mouse Forward",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedKind {
    Focus,
    Fast,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum MacroStep {
    KeyTap { key: String },
    KeyDown { key: String },
    KeyUp { key: String },
    MouseClick { button: MouseButtonKind },
    DelayMs { ms: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroDefinition {
    pub name: String,
    pub loop_count: u32,
    pub hold_to_loop: bool,
    pub steps: Vec<MacroStep>,
}

impl Default for MacroDefinition {
    fn default() -> Self {
        Self {
            name: "Macro_1".to_string(),
            loop_count: 1,
            hold_to_loop: false,
            steps: vec![
                MacroStep::KeyDown {
                    key: "Ctrl".to_string(),
                },
                MacroStep::KeyTap {
                    key: "C".to_string(),
                },
                MacroStep::KeyUp {
                    key: "Ctrl".to_string(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BindingConfig {
    Mouse {
        button: MouseButtonKind,
        #[serde(default = "default_true")]
        hold: bool,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        hold_duration_ms: Option<u64>,
        #[serde(default)]
        show_hold_ring: Option<bool>,
    },
    Key {
        keys: Vec<String>,
        #[serde(default)]
        hold: bool,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        hold_duration_ms: Option<u64>,
        #[serde(default)]
        show_hold_ring: Option<bool>,
    },
    HoldModifierTap {
        hold_keys: Vec<String>,
        tap_keys: Vec<String>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        hold_duration_ms: Option<u64>,
        #[serde(default)]
        show_hold_ring: Option<bool>,
    },
    Macro {
        macro_name: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        hold_duration_ms: Option<u64>,
        #[serde(default)]
        show_hold_ring: Option<bool>,
    },
    CursorSpeed {
        mode: SpeedKind,
        multiplier: f32,
        #[serde(default)]
        label: Option<String>,
    },
    Keyboard { #[serde(default)] label: Option<String> },
    ToggleOverlay {
        #[serde(default)]
        label: Option<String>,
    },
}

fn default_true() -> bool {
    true
}

impl BindingConfig {
    pub fn display_label(&self) -> String {
        match self {
            BindingConfig::Mouse { button, label, .. } => label
                .clone()
                .unwrap_or_else(|| button.default_label().to_string()),
            BindingConfig::Key { keys, hold, label, .. } => label.clone().unwrap_or_else(|| {
                let joined = keys.join(" + ");
                if *hold {
                    format!("Hold {}", joined)
                } else {
                    joined
                }
            }),
            BindingConfig::HoldModifierTap {
                hold_keys,
                tap_keys,
                label,
                ..
            } => label
                .clone()
                .unwrap_or_else(|| format!("{} + {}", hold_keys.join("+"), tap_keys.join("+"))),
            BindingConfig::Macro {
                macro_name, label, ..
            } => label.clone().unwrap_or_else(|| format!("Macro: {}", macro_name)),
            BindingConfig::CursorSpeed {
                mode,
                multiplier,
                label,
            } => label.clone().unwrap_or_else(|| match mode {
                SpeedKind::Focus => format!("Focus ({:.1}x)", multiplier),
                SpeedKind::Fast => format!("Fast ({:.1}x)", multiplier),
            }),
            BindingConfig::Keyboard { label } => label.clone().unwrap_or_else(|| "Virtual keyboard".into()),
            BindingConfig::ToggleOverlay { label } => {
                label.clone().unwrap_or_else(|| "Toggle HUD".to_string())
            }
        }
    }

    pub fn hold_duration_ms(&self) -> Option<u64> {
        match self {
            BindingConfig::Mouse { hold_duration_ms, .. }
            | BindingConfig::Key { hold_duration_ms, .. }
            | BindingConfig::HoldModifierTap { hold_duration_ms, .. }
            | BindingConfig::Macro { hold_duration_ms, .. } => *hold_duration_ms,
            BindingConfig::Keyboard { .. } | BindingConfig::CursorSpeed { .. } | BindingConfig::ToggleOverlay { .. } => None,
        }
    }

    /// Circular hold progress ring is ONLY shown when appropriate for the button's function
    /// (e.g. `HoldModifierTap` like Alt+Tab hold, `ToggleOverlay`, `Macro` with hold ring,
    /// or explicit `show_hold_ring: Some(true)` / `hold_duration_ms: Some(_)`).
    /// Plain mouse click holds, Ctrl holds, D-Pad arrows, and single taps stay clean without a ring.
    pub fn should_show_hold_ring(&self) -> bool {
        match self {
            BindingConfig::Mouse {
                show_hold_ring,
                hold_duration_ms,
                ..
            }
            | BindingConfig::Key {
                show_hold_ring,
                hold_duration_ms,
                ..
            } => show_hold_ring.unwrap_or_else(|| hold_duration_ms.is_some()),
            BindingConfig::HoldModifierTap { show_hold_ring, .. } => {
                show_hold_ring.unwrap_or(true)
            }
            BindingConfig::Macro { show_hold_ring, .. } => show_hold_ring.unwrap_or(true),
            BindingConfig::ToggleOverlay { .. } => true,
            BindingConfig::Keyboard { .. } | BindingConfig::CursorSpeed { .. } => false,
        }
    }

    /// Canonical action signature used to detect duplicate mappings across multiple controller buttons.
    pub fn action_signature(&self) -> String {
        match self {
            BindingConfig::Mouse { button, hold, .. } => {
                format!("mouse:{:?}:hold={}", button, hold)
            }
            BindingConfig::Key { keys, hold, .. } => {
                let norm: Vec<String> = keys.iter().map(|k| k.trim().to_ascii_lowercase()).collect();
                format!("key:{}:hold={}", norm.join("+"), hold)
            }
            BindingConfig::HoldModifierTap {
                hold_keys,
                tap_keys,
                ..
            } => {
                let h: Vec<String> = hold_keys.iter().map(|k| k.trim().to_ascii_lowercase()).collect();
                let t: Vec<String> = tap_keys.iter().map(|k| k.trim().to_ascii_lowercase()).collect();
                format!("hold_mod_tap:{}:{}", h.join("+"), t.join("+"))
            }
            BindingConfig::Macro { macro_name, .. } => format!("macro:{}", macro_name),
            BindingConfig::CursorSpeed { mode, multiplier, .. } => {
                format!("speed:{:?}:{:.2}", mode, multiplier)
            }
            BindingConfig::Keyboard { .. } => "virtual_keyboard".into(),
            BindingConfig::ToggleOverlay { .. } => "toggle_overlay".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DuplicateBindingWarning {
    pub signature: String,
    pub action_label: String,
    pub triggers: Vec<String>,
    pub is_ignored: bool,
}

/// Parsed chord binding ready for fast matching.
#[derive(Debug, Clone)]
pub struct ParsedBinding {
    pub raw_trigger: String,
    pub buttons: Vec<XboxButton>,
    pub action: BindingConfig,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            default_speed: 1200.0,
            focus_multiplier: 0.5,
            fast_multiplier: 2.0,
            left_stick_deadzone: 0.15,
            trigger_threshold: 0.20,
            response_curve: 1.5,
        }
    }
}

impl Default for ScrollSettings {
    fn default() -> Self {
        Self {
            speed: 18.0,
            right_stick_deadzone: 0.16,
            invert_y: false,
            invert_x: false,
        }
    }
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            keyboard: Default::default(),
            hud_mode: HudMode::Full,
            idle_seconds: 3.0,
            demand_button: XboxButton::LB,
            visible_on_start: true,
            horizontal_pos: 0.0, // Default: Left
            vertical_pos: 100.0, // Default: Bottom -> Bottom-Left
            hud_use_work_area: true,
            hud_scale: 1.0,
            background_opacity: 0.0,
            cursor_hover_prompt: true,
            hover_horizontal_pos: 100.0, // Default: Right
            hover_vertical_pos: 100.0,   // Default: Bottom -> Bottom-Right
            hover_scale: 1.0,
            hover_background_opacity: 0.0,
            width: 280.0,
            height: 580.0,
            hold_ring_duration_ms: 1500,
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();

        bindings.insert(
            "A".to_string(),
            BindingConfig::Mouse {
                button: MouseButtonKind::Left,
                hold: true,
                label: Some("Left Click".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "RB".to_string(),
            BindingConfig::Mouse {
                button: MouseButtonKind::Right,
                hold: true,
                label: Some("Right Click".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "RS".to_string(),
            BindingConfig::Mouse {
                button: MouseButtonKind::Right,
                hold: true,
                label: Some("Right Click".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "LS".to_string(),
            BindingConfig::Mouse {
                button: MouseButtonKind::Middle,
                hold: true,
                label: Some("Middle Click".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "B".to_string(),
            BindingConfig::Mouse {
                button: MouseButtonKind::Back,
                hold: true,
                label: Some("Mouse Backward".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "Y".to_string(),
            BindingConfig::Mouse {
                button: MouseButtonKind::Forward,
                hold: true,
                label: Some("Mouse Forward".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "X".to_string(),
            BindingConfig::HoldModifierTap {
                hold_keys: vec!["Alt".to_string()],
                tap_keys: vec!["Tab".to_string()],
                label: Some("Alt (Hold) + Tab".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(true),
            },
        );
        bindings.insert(
            "LB".to_string(),
            BindingConfig::Key {
                keys: vec!["Ctrl".to_string()],
                hold: true,
                label: Some("Ctrl (Hold)".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "LT".to_string(),
            BindingConfig::CursorSpeed {
                mode: SpeedKind::Fast,
                multiplier: 2.0,
                label: Some("Fast Cursor (2x)".to_string()),
            },
        );
        bindings.insert(
            "RT".to_string(),
            BindingConfig::CursorSpeed {
                mode: SpeedKind::Focus,
                multiplier: 0.5,
                label: Some("Focus Mode (0.5x)".to_string()),
            },
        );
        bindings.insert(
            "DPadUp".to_string(),
            BindingConfig::Key {
                keys: vec!["Up".to_string()],
                hold: true,
                label: Some("Arrow Up".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "DPadDown".to_string(),
            BindingConfig::Key {
                keys: vec!["Down".to_string()],
                hold: true,
                label: Some("Arrow Down".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "DPadLeft".to_string(),
            BindingConfig::Key {
                keys: vec!["Left".to_string()],
                hold: true,
                label: Some("Arrow Left".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "DPadRight".to_string(),
            BindingConfig::Key {
                keys: vec!["Right".to_string()],
                hold: true,
                label: Some("Arrow Right".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "Select".to_string(),
            BindingConfig::Key {
                keys: vec!["Esc".to_string()],
                hold: false,
                label: Some("Esc".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "Start".to_string(),
            BindingConfig::Key {
                keys: vec!["Win".to_string(), "D".to_string()],
                hold: false,
                label: Some("Win + D".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );

        // Multi-button combos
        bindings.insert(
            "LB+RB+A".to_string(),
            BindingConfig::Key {
                keys: vec!["Ctrl".to_string(), "W".to_string()],
                hold: false,
                label: Some("Ctrl + W".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "LB+RB+B".to_string(),
            BindingConfig::Key {
                keys: vec!["Alt".to_string(), "F4".to_string()],
                hold: false,
                label: Some("Alt + F4".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "LB+RB+Y".to_string(),
            BindingConfig::Key {
                keys: vec!["Ctrl".to_string(), "Shift".to_string(), "T".to_string()],
                hold: false,
                label: Some("Ctrl + Shift + T".to_string()),
                hold_duration_ms: None,
                show_hold_ring: Some(false),
            },
        );
        bindings.insert(
            "LB+RB+Select".to_string(),
            BindingConfig::ToggleOverlay {
                label: Some("Toggle Overlay".to_string()),
            },
        );

        Self {
            theme: StudioTheme::default(),
            interface_size: InterfaceSize::Auto,
            custom_themes: Vec::new(),
            native_alt_tab_dpad: true,
            radial_enabled: true,
            radial_transparency: 30.0,
            radial_size_percent: 50.0,
            wheel_actions: BTreeMap::new(),
            shift_enabled: false,
            shift_button: XboxButton::LB,
            shift_bindings: BTreeMap::new(),
            wireless_dongle:false,
            controller_index: 0,
            poll_rate_hz: 240,
            cursor: CursorSettings::default(),
            scroll: ScrollSettings::default(),
            overlay: OverlaySettings::default(),
            macros: vec![MacroDefinition::default()],
            ignored_duplicate_warnings: Vec::new(),
            bindings,
        }
    }
}

impl AppSettings {
    pub fn editor_map(&mut self, shifted: bool, wheel: bool) -> &mut BTreeMap<String, BindingConfig> {
        if wheel { return &mut self.wheel_actions; }
        if shifted { &mut self.shift_bindings } else { &mut self.bindings }
    }

    pub fn for_layer(&self, shifted: bool) -> Self {
        let mut layer = self.clone();
        if shifted {
            layer.bindings = std::mem::take(&mut layer.shift_bindings);
        }
        if self.shift_enabled {
            layer.bindings.retain(|key, _| XboxButton::from_config_str(key) != Some(self.shift_button));
        }
        layer
    }

    /// Load settings from `path`, or create a default `settings.json` if it doesn't exist.
    pub fn load_or_create(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        if path.exists() {
            let content = fs::read_to_string(path)
                .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
            let settings: Self = serde_json::from_str(&content)
                .map_err(|e| format!("Failed to parse {}: {}", path.display(), e))?;
            Ok(settings)
        } else {
            let defaults = Self::default();
            defaults.save(path)?;
            Ok(defaults)
        }
    }

    /// Persist settings to `settings.json`.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize settings: {}", e))?;
        fs::write(path, json).map_err(|e| format!("Failed to write {}: {}", path.display(), e))
    }

    /// Parse all configured button/combo triggers, sorted longest-chord-first so combos take priority.
    pub fn parsed_bindings(&self) -> Vec<ParsedBinding> {
        let mut parsed = Vec::new();
        for (raw, action) in &self.bindings {
            let mut buttons = Vec::new();
            let mut button_set = HashSet::new();
            let mut valid = true;

            for part in raw.split('+') {
                if let Some(btn) = XboxButton::from_config_str(part) {
                    if button_set.insert(btn) {
                        buttons.push(btn);
                    }
                } else {
                    eprintln!("Warning: unknown button '{}' in binding '{}'", part.trim(), raw);
                    valid = false;
                    break;
                }
            }

            if valid && !buttons.is_empty() {
                parsed.push(ParsedBinding {
                    raw_trigger: raw.clone(),
                    buttons,
                    action: action.clone(),
                });
            }
        }

        // Longest combos first, then deterministic by raw trigger name.
        parsed.sort_by(|a, b| {
            b.buttons
                .len()
                .cmp(&a.buttons.len())
                .then_with(|| a.raw_trigger.cmp(&b.raw_trigger))
        });

        parsed
    }

    /// Detect when multiple different controller buttons/chords are assigned to the same action/macro.
    pub fn find_duplicate_bindings(&self) -> Vec<DuplicateBindingWarning> {
        let mut by_sig: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
        for (trigger, action) in &self.bindings {
            let sig = action.action_signature();
            let entry = by_sig
                .entry(sig)
                .or_insert_with(|| (action.display_label(), Vec::new()));
            entry.1.push(trigger.clone());
        }

        by_sig
            .into_iter()
            .filter(|(_, (_, triggers))| triggers.len() > 1)
            .map(|(signature, (action_label, triggers))| {
                let is_ignored = self.ignored_duplicate_warnings.contains(&signature);
                DuplicateBindingWarning {
                    signature,
                    action_label,
                    triggers,
                    is_ignored,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_roundtrip_and_chord_ordering() {
        let settings = AppSettings::default();
        let json = serde_json::to_string_pretty(&settings).expect("serialize");
        let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.overlay.hud_scale, 1.0);
        assert_eq!(parsed.overlay.hover_scale, 1.0);
        let bindings = parsed.parsed_bindings();
        assert!(!bindings.is_empty());
        assert_eq!(bindings[0].buttons.len(), 3);
    }

    #[test]
    fn detects_rs_rb_duplicate_and_supports_ignore() {
        let mut settings = AppSettings::default();
        let dupes = settings.find_duplicate_bindings();
        assert!(dupes
            .iter()
            .any(|d| d.triggers.contains(&"RB".to_string())
                && d.triggers.contains(&"RS".to_string())
                && !d.is_ignored));

        let sig = dupes[0].signature.clone();
        settings.ignored_duplicate_warnings.push(sig);
        let dupes_after = settings.find_duplicate_bindings();
        assert!(dupes_after[0].is_ignored);
    }

    #[test]
    fn workspace_settings_json_parses_all_requested_bindings() {
        let path = Path::new("settings.json");
        let settings = AppSettings::load_or_create(path).expect("load settings.json");
        assert!((settings.cursor.default_speed - 1200.0).abs() < f32::EPSILON);
        assert!((settings.cursor.focus_multiplier - 0.5).abs() < f32::EPSILON);
        assert!((settings.cursor.fast_multiplier - 2.0).abs() < f32::EPSILON);
        assert!((settings.overlay.horizontal_pos - 0.0).abs() < f32::EPSILON);
        assert!((settings.overlay.vertical_pos - 100.0).abs() < f32::EPSILON);

        for required in [
            "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "LS", "RS",
            "DPadUp", "DPadDown", "DPadLeft", "DPadRight", "Select", "Start",
            "LB+RB+A", "LB+RB+B", "LB+RB+Y",
        ] {
            assert!(
                settings.bindings.contains_key(required),
                "missing binding {}",
                required
            );
        }
    }
}
