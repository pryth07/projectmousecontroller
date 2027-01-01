mod game_panel;
mod appearance;
pub(crate) mod welcome;
mod sizing;
pub(crate) use sizing::desktop_ppp;
mod profiles;
mod chrome;
mod components;
mod controls;
mod diagram;
mod editor;
mod macros;
mod overlay_settings;
mod radial_settings;
mod scenery;
mod settings;
mod theme;
mod updates;

use crate::config::StudioTheme;
use components::{Click, MotionUi};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
pub(crate) use theme::Palette;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Shape, Stroke, StrokeKind,
    Vec2, ViewportBuilder, ViewportCommand,
};

use crate::button_renderer::{
    active_condensed_font_id, configure_gta6_fonts, draw_circular_double_ring,
    draw_rect_double_ring, draw_xbox_button, with_alpha, ButtonDrawParams,
};
use crate::config::{
    AppSettings, BindingConfig, MacroDefinition, MacroStep, MouseButtonKind, SpeedKind,
};
use crate::controller::SharedSettings;
use crate::input_mapper::InputMapper;
use crate::overlay_app::OverlayRenderer;
use crate::overlay_state::{OverlayState, SharedOverlayState, XboxButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Games,
    Appearance,
    Main,
    Radial,
    Macro,
    Overlay,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionEditorMode {
    Mouse,
    Key,
    Macro,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditorTarget {
    Button(XboxButton),
    Combo(String),
    Slot(usize),
    Wheel(usize),
}

impl EditorTarget {
    fn trigger_key(&self) -> String {
        match self {
            EditorTarget::Button(b) => b.short_name().to_string(),
            EditorTarget::Combo(c) => c.clone(),
            EditorTarget::Slot(i) => crate::radial::KEYS[*i].to_owned(),
            EditorTarget::Wheel(i) => crate::radial::NAMES[*i].to_owned(),
        }
    }

    fn display_name(&self) -> String {
        match self {
            EditorTarget::Button(b) => b.ui_name().to_string(),
            EditorTarget::Combo(c) => format!("Combo: {}", c),
            EditorTarget::Slot(i) => crate::radial::KEYS[*i].into(),
            EditorTarget::Wheel(i) => format!("Wheel / {}", crate::radial::NAMES[*i]),
        }
    }
}

pub struct MainApp {
    welcome: welcome::Welcome,
    sizing: sizing::Sizing,
    games: game_panel::Panel,
    #[cfg(windows)]
    desktop: crate::desktop::Desktop,
    updates: updates::Updates,
    settings: AppSettings,
    shared_settings: SharedSettings,
    settings_revision: Arc<AtomicU64>,
    overlay_state: SharedOverlayState,
    overlay_renderer: OverlayRenderer,
    settings_path: PathBuf,

    force_demo: Arc<AtomicBool>,
    demo_force_hover: Arc<AtomicBool>,

    active_tab: NavTab,
    profiles: profiles::Profiles,
    theme_editor: Option<appearance::ThemeEditor>,
    logo: Option<egui::TextureHandle>,
    keyboard_tab: bool,
    edit_shift: bool,
    selected_target: EditorTarget,
    editor_mode: ActionEditorMode,
    unsaved_changes: bool,
    status_banner: Option<(String, bool)>,

    // Key / Combination editor buffer
    combo_ctrl: bool,
    combo_alt: bool,
    combo_shift: bool,
    combo_win: bool,
    combo_main_key: String,
    combo_hold_mode: usize,
    custom_label_buf: String,
    custom_hold_ring: bool,

    // Mouse editor buffer
    mouse_kind: MouseButtonKind,
    mouse_hold: bool,

    // New chord creator buffer
    new_combo_text: String,

    // Macro editor state
    selected_macro_idx: usize,
    new_macro_step_key: String,
    new_macro_step_delay: u64,
    new_macro_step_mouse: MouseButtonKind,
    selected_macro_to_bind: String,
}

fn button_picker(ui: &mut egui::Ui, id: &str, button: &mut XboxButton) -> bool {
    let old = *button;
    egui::ComboBox::from_id_salt(id)
        .selected_text(button.short_name())
        .width(85.0)
        .show_ui(ui, |ui| {
            for btn in XboxButton::ALL {
                ui.selectable_value(button, btn, btn.short_name());
            }
        });
    old != *button
}

impl MainApp {
    pub fn new(
        settings: AppSettings,
        shared_settings: SharedSettings,
        settings_revision: Arc<AtomicU64>,
        overlay_state: SharedOverlayState,
        settings_path: PathBuf,
        force_demo: Arc<AtomicBool>,
        demo_force_hover: Arc<AtomicBool>,
    ) -> Self {
        let overlay_renderer = OverlayRenderer::new(Arc::clone(&overlay_state))
            .with_shared_settings(Arc::clone(&shared_settings));
        let selected_macro_to_bind = settings
            .macros
            .first()
            .map(|m| m.name.clone())
            .unwrap_or_else(|| "Macro_1".to_string());

        let mut app = Self {
            welcome: Default::default(),
            sizing: Default::default(),
            #[cfg(windows)]
            desktop: crate::desktop::Desktop::new(),
            games: Default::default(),
            updates: updates::Updates::new(settings_path.with_file_name("update-channel.txt")),
            profiles: Default::default(),
            theme_editor: None,
            logo: None,
            keyboard_tab:false,
            edit_shift: false,
            settings,
            shared_settings,
            settings_revision,
            overlay_state,
            overlay_renderer,
            settings_path,
            force_demo,
            demo_force_hover,
            active_tab: NavTab::Main,
            selected_target: EditorTarget::Button(XboxButton::A),
            editor_mode: ActionEditorMode::Mouse,
            unsaved_changes: false,
            status_banner: None,
            combo_ctrl: false,
            combo_alt: false,
            combo_shift: false,
            combo_win: false,
            combo_main_key: "Tab".to_string(),
            combo_hold_mode: 0,
            custom_label_buf: String::new(),
            custom_hold_ring: false,
            mouse_kind: MouseButtonKind::Left,
            mouse_hold: true,
            new_combo_text: "LB+X".to_string(),
            selected_macro_idx: 0,
            new_macro_step_key: "C".to_string(),
            new_macro_step_delay: 50,
            new_macro_step_mouse: MouseButtonKind::Left,
            selected_macro_to_bind,
        };
        app.load_target_into_editor();
        app
    }

    fn icon() -> egui::IconData {
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/orbit.png"))
            .expect("Invalid Orbit icon")
    }

    pub fn native_options() -> eframe::NativeOptions {
        let viewport = ViewportBuilder::default()
            .with_icon(Self::icon())
            .with_title(crate::APP_NAME)
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(true)
            .with_maximize_button(true)
            .with_minimize_button(true)
            .with_inner_size(Vec2::new(1100.0, 790.0))
            .with_min_inner_size(Vec2::new(520.0, 400.0));

        eframe::NativeOptions {
            viewport,
            ..Default::default()
        }
    }

    fn apply_live_settings(&mut self) {
        if let Ok(mut guard) = self.shared_settings.write() {
            *guard = self.settings.clone();
        }
        self.settings_revision.fetch_add(1, Ordering::Relaxed);
        let mapper = InputMapper::new(self.settings.clone(), false);
        mapper.sync_labels_to_overlay(&self.overlay_state);
        self.unsaved_changes = true;
    }

    fn save_to_disk(&mut self) {
        self.apply_live_settings();
        match self.settings.save(&self.settings_path) {
            Ok(()) => {
                self.unsaved_changes = false;
                self.status_banner = Some(("Saved settings.json".to_string(), false));
            }
            Err(e) => {
                self.status_banner = Some((e, true));
            }
        }
    }

    fn load_target_into_editor(&mut self) {
        let key = self.selected_target.trigger_key();
        self.combo_ctrl = false;
        self.combo_alt = false;
        self.combo_shift = false;
        self.combo_win = false;
        self.combo_main_key = "Enter".to_string();
        self.combo_hold_mode = 0;

        if let Some(binding) = self.editor_bindings().get(&key).cloned() {
            self.custom_label_buf = binding.display_label();
            self.custom_hold_ring = binding.should_show_hold_ring();

            match binding {
                BindingConfig::Mouse { button, hold, .. } => {
                    self.editor_mode = ActionEditorMode::Mouse;
                    self.mouse_kind = button;
                    self.mouse_hold = hold;
                }
                BindingConfig::Key { keys, hold, .. } => {
                    self.editor_mode = ActionEditorMode::Key;
                    self.combo_hold_mode = if hold { 1 } else { 0 };
                    for k in &keys {
                        match k.to_ascii_lowercase().as_str() {
                            "ctrl" | "control" => self.combo_ctrl = true,
                            "alt" => self.combo_alt = true,
                            "shift" => self.combo_shift = true,
                            "win" | "lwin" => self.combo_win = true,
                            _ => self.combo_main_key = k.clone(),
                        }
                    }
                }
                BindingConfig::HoldModifierTap {
                    hold_keys,
                    tap_keys,
                    ..
                } => {
                    self.editor_mode = ActionEditorMode::Key;
                    self.combo_hold_mode = 2;
                    for k in &hold_keys {
                        match k.to_ascii_lowercase().as_str() {
                            "ctrl" | "control" => self.combo_ctrl = true,
                            "alt" => self.combo_alt = true,
                            "shift" => self.combo_shift = true,
                            "win" | "lwin" => self.combo_win = true,
                            _ => {}
                        }
                    }
                    if let Some(t) = tap_keys.first() {
                        self.combo_main_key = t.clone();
                    }
                }
                BindingConfig::Macro { macro_name, .. } => {
                    self.editor_mode = ActionEditorMode::Macro;
                    self.selected_macro_to_bind = macro_name;
                }
                BindingConfig::Keyboard { .. } | BindingConfig::CursorSpeed { .. } | BindingConfig::ToggleOverlay { .. } => {
                    self.editor_mode = ActionEditorMode::System;
                }
            }
        } else {
            self.custom_label_buf = String::new();
            self.custom_hold_ring = false;
            self.editor_mode = ActionEditorMode::Mouse;
        }
    }

    fn select_target(&mut self, target: EditorTarget) {
        self.selected_target = target;
        self.load_target_into_editor();
    }

    fn editor_bindings(&self) -> &std::collections::BTreeMap<String, BindingConfig> {
        if matches!(self.selected_target, EditorTarget::Wheel(_)) {
            return &self.settings.wheel_actions;
        }
        if self.edit_shift {
            &self.settings.shift_bindings
        } else {
            &self.settings.bindings
        }
    }

    fn action_label_for(&self, trigger: &str) -> String {
        if self.settings.shift_enabled && trigger == self.settings.shift_button.short_name() {
            return "Hold for Shift".into();
        }
        self.editor_bindings()
            .get(trigger)
            .map(|b| b.display_label())
            .unwrap_or_else(|| "UNASSIGNED".to_string())
    }
}

impl eframe::App for MainApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.sizing.apply(ctx, input, self.settings.interface_size);
        self.welcome.input(input);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        crate::win_input::OVERLAY_CHROMA_KEY_F32
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if crate::desktop::exiting() || ctx.input(|i| i.viewport().close_requested()) {
            // Stop submitting child viewports while eframe closes the root.
            if !ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                ctx.request_repaint();
            }
            return;
        }
        configure_gta6_fonts(ctx);
        #[cfg(windows)]
        self.desktop.update(_frame);

        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !is_maximized {
            crate::win_input::apply_window_colorkey_win32(crate::APP_NAME);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
        }

        let colors = self.settings.palette();

        let overlay_snapshot = self
            .overlay_state
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        if overlay_snapshot.overlay_drag_unlocked {
            if let Ok(guard) = self.shared_settings.read() {
                self.settings.overlay.horizontal_pos = guard.overlay.horizontal_pos;
                self.settings.overlay.vertical_pos = guard.overlay.vertical_pos;
                self.settings.overlay.hud_use_work_area = guard.overlay.hud_use_work_area;
                self.settings.overlay.hover_horizontal_pos = guard.overlay.hover_horizontal_pos;
                self.settings.overlay.hover_vertical_pos = guard.overlay.hover_vertical_pos;
            }
        }

        let outer_corner = if is_maximized {
            CornerRadius::ZERO
        } else {
            CornerRadius::same(10)
        };
        let outer_frame = egui::Frame::NONE
            .fill(colors.base)
            .stroke(if is_maximized {
                Stroke::NONE
            } else {
                Stroke::new(1.0_f32, colors.line)
            })
            .corner_radius(outer_corner);

        egui::CentralPanel::default()
            .frame(outer_frame)
            .show(ctx, |ui| {
                colors.apply(ui);
                if self.welcome.showing() {
                    self.welcome_screen(ui, &overlay_snapshot);
                } else {
                    self.render_shell(ui, &overlay_snapshot, is_maximized);
                }
            });

        // Drive autonomous deferred viewports (stay active even when Orbit is minimized).
        self.updates.dialog(ctx, colors, self.unsaved_changes);
        let overlay_cfg = self.settings.overlay.clone();
        self.overlay_renderer
            .show_secondary_viewports(ctx, &overlay_cfg, self.settings.palette());

        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::diagram::{triangulate_polygon, xbox_series_silhouette_points};
    use super::*;

    #[test]
    fn studio_pages_render_at_minimum_and_desktop_sizes() {
        let mut app = MainApp::new(
            AppSettings::default(),
            Arc::new(std::sync::RwLock::new(AppSettings::default())),
            Arc::new(AtomicU64::new(0)),
            OverlayState::new_shared(),
            PathBuf::new(),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let ctx = egui::Context::default();
        configure_gta6_fonts(&ctx);
        app.settings.custom_themes.push(crate::config::CustomTheme {
            name: "Day".into(),
            colors: [0xeeeeee, 0xffffff, 0x1155aa, 0x222222],
        });
        for theme in [
            StudioTheme::ViceSunset,
            StudioTheme::Monochrome,
            StudioTheme::Custom(0),
        ] {
            if matches!(theme, StudioTheme::Custom(_)) {
                app.theme_editor = Some(appearance::ThemeEditor::new(&app.settings, Some(0)));
            }
            app.settings.theme = theme;
            let data = serde_json::to_string(&app.settings).unwrap();
            assert_eq!(
                serde_json::from_str::<AppSettings>(&data).unwrap().theme,
                theme
            );
            for size in [Vec2::new(520., 400.), Vec2::new(1100., 790.)] {
                for tab in [
                    NavTab::Main,
                    NavTab::Settings,
                    NavTab::Games,
                    NavTab::Appearance,
                    NavTab::Overlay,
                    NavTab::Macro,
                    NavTab::Radial,
                ] {
                    app.active_tab = tab;
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    let output = ctx.run(input, |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| {
                                app.settings.palette().apply(ui);
                                app.render_shell(ui, &OverlayState::default(), false);
                            });
                    });
                    assert!(!ctx
                        .tessellate(output.shapes, output.pixels_per_point)
                        .is_empty());
                }
            }
        }
    }

    #[test]
    fn radial_editor_renders_each_existing_slot() {
        let cfg = AppSettings::default();
        let mut app = MainApp::new(
            cfg.clone(),
            Arc::new(std::sync::RwLock::new(cfg)),
            Arc::new(AtomicU64::new(0)),
            OverlayState::new_shared(),
            PathBuf::new(),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let ctx = egui::Context::default();
        configure_gta6_fonts(&ctx);
        for slot in 0..8 {
            app.select_target(EditorTarget::Slot(slot));
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(950.0);
                    app.render_radial_tab(ui);
                });
            });
            assert!(!output.shapes.is_empty());
            assert_eq!(app.selected_target.trigger_key(), crate::radial::KEYS[slot]);
            app.select_target(EditorTarget::Wheel(slot));
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(950.0);
                    app.render_radial_tab(ui);
                });
            });
            assert!(!output.shapes.is_empty());
            assert_eq!(
                app.selected_target.trigger_key(),
                crate::radial::NAMES[slot]
            );
            assert!(app.editor_bindings().is_empty());
        }
    }

    #[test]
    fn layer_editor_keeps_actions_separate_after_roundtrip() {
        let mut cfg = AppSettings::default();
        cfg.shift_enabled = true;
        cfg.shift_bindings = cfg.bindings.clone();
        cfg.shift_bindings
            .insert("A".into(), cfg.bindings["RB"].clone());
        cfg.overlay.hud_mode = crate::config::HudMode::OnDemand;
        let saved = serde_json::to_string(&cfg).unwrap();
        let cfg: AppSettings = serde_json::from_str(&saved).unwrap();
        assert_eq!(cfg.overlay.hud_mode, crate::config::HudMode::OnDemand);
        let mut app = MainApp::new(
            cfg.clone(),
            Arc::new(std::sync::RwLock::new(cfg)),
            Arc::new(AtomicU64::new(0)),
            OverlayState::new_shared(),
            PathBuf::new(),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let ctx = egui::Context::default();
        configure_gta6_fonts(&ctx);
        for (shift, label) in [
            (false, "Left Click"),
            (true, "Right Click"),
            (false, "Left Click"),
        ] {
            app.edit_shift = shift;
            app.load_target_into_editor();
            assert_eq!(app.custom_label_buf, label);
            assert_eq!(app.action_label_for("A"), label);
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(950.0);
                    app.render_main_tab(ui, &OverlayState::default());
                });
            });
            assert!(!output.shapes.is_empty());
        }
    }

    #[test]
    fn xbox_series_silhouette_triangulates_cleanly() {
        for scale in [1.0, 225.0 / 190.0, 1.5] {
            let pts = xbox_series_silhouette_points(460.0, 230.0, scale);
            let bounds = Rect::from_points(&pts);
            assert!((bounds.width() / scale - 252.0).abs() < 0.1);
            assert!((bounds.height() / scale - 170.0).abs() < 1.0);
            let tris = triangulate_polygon(&pts);
            assert_eq!(tris.len(), (pts.len() - 2) * 3);
        }
    }
}
