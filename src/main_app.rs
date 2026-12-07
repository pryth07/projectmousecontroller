use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2,
    ViewportBuilder, ViewportCommand,
};

use crate::config::{
    AppSettings, BindingConfig, MacroDefinition, MacroStep, MouseButtonKind, SpeedKind,
};
use crate::controller::SharedSettings;
use crate::input_mapper::InputMapper;
use crate::overlay_app::OverlayRenderer;
use crate::overlay_state::{OverlayState, SharedOverlayState, XboxButton};

// Ajazz-inspired dark obsidian + cyan-teal palette
const BG_WINDOW: Color32 = Color32::from_rgb(0x11, 0x13, 0x17);
const BG_PANEL: Color32 = Color32::from_rgb(0x17, 0x1A, 0x20);
const BG_CARD: Color32 = Color32::from_rgb(0x1D, 0x21, 0x29);
const BG_CARD_HOVER: Color32 = Color32::from_rgb(0x25, 0x2A, 0x34);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x2B, 0x31, 0x3D);
const ACCENT_TEAL: Color32 = Color32::from_rgb(0x2D, 0xD4, 0xBF);
const ACCENT_TEAL_DIM: Color32 = Color32::from_rgb(0x14, 0x4E, 0x48);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF1, 0xF5, 0xF9);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
const WARN_YELLOW: Color32 = Color32::from_rgb(0xFA, 0xCC, 0x15);
const WARN_BG: Color32 = Color32::from_rgb(0x2B, 0x23, 0x0B);
const WARN_BORDER: Color32 = Color32::from_rgb(0x85, 0x4D, 0x0E);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Main,
    Macro,
    Overlay,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditorTarget {
    Button(XboxButton),
    Combo(String),
}

impl EditorTarget {
    fn trigger_key(&self) -> String {
        match self {
            EditorTarget::Button(b) => b.short_name().to_string(),
            EditorTarget::Combo(c) => c.clone(),
        }
    }

    fn display_name(&self) -> String {
        match self {
            EditorTarget::Button(b) => b.ui_name().to_string(),
            EditorTarget::Combo(c) => format!("Combo ({})", c),
        }
    }
}

pub struct MainApp {
    settings: AppSettings,
    shared_settings: SharedSettings,
    settings_revision: Arc<AtomicU64>,
    overlay_state: SharedOverlayState,
    overlay_renderer: OverlayRenderer,
    settings_path: PathBuf,

    force_demo: Arc<AtomicBool>,
    demo_force_hover: Arc<AtomicBool>,

    active_tab: NavTab,
    selected_target: EditorTarget,
    unsaved_changes: bool,
    status_banner: Option<(String, bool)>,

    // Ajazz Combination editor buffer
    combo_ctrl: bool,
    combo_alt: bool,
    combo_shift: bool,
    combo_win: bool,
    combo_main_key: String,
    combo_hold_mode: usize, // 0 = Tap, 1 = Hold, 2 = Hold Modifiers + Tap Main Key
    custom_label_buf: String,
    custom_hold_ring: bool,

    // Ajazz Mouse card buffer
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
        let overlay_renderer = OverlayRenderer::new(Arc::clone(&overlay_state));
        let selected_macro_to_bind = settings
            .macros
            .first()
            .map(|m| m.name.clone())
            .unwrap_or_else(|| "Macro_1".to_string());

        let mut app = Self {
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
            new_combo_text: "LB+RB+X".to_string(),
            selected_macro_idx: 0,
            new_macro_step_key: "C".to_string(),
            new_macro_step_delay: 50,
            new_macro_step_mouse: MouseButtonKind::Left,
            selected_macro_to_bind,
        };
        app.load_target_into_editor();
        app
    }

    pub fn native_options() -> eframe::NativeOptions {
        let viewport = ViewportBuilder::default()
            .with_title("Xbox Mouse Controller Studio")
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(true)
            .with_inner_size(Vec2::new(1040.0, 720.0))
            .with_min_inner_size(Vec2::new(880.0, 620.0));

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

        if let Some(binding) = self.settings.bindings.get(&key).cloned() {
            self.custom_label_buf = binding.display_label();
            self.custom_hold_ring = binding.should_show_hold_ring();

            match binding {
                BindingConfig::Mouse { button, hold, .. } => {
                    self.mouse_kind = button;
                    self.mouse_hold = hold;
                }
                BindingConfig::Key { keys, hold, .. } => {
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
                    self.selected_macro_to_bind = macro_name;
                }
                BindingConfig::CursorSpeed { .. } | BindingConfig::ToggleOverlay { .. } => {}
            }
        } else {
            self.custom_label_buf = String::new();
            self.custom_hold_ring = false;
        }
    }

    fn select_target(&mut self, target: EditorTarget) {
        self.selected_target = target;
        self.load_target_into_editor();
    }
}

impl eframe::App for MainApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Apply modern dark Ajazz styling
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_WINDOW;
        visuals.window_fill = BG_PANEL;
        visuals.widgets.inactive.bg_fill = BG_CARD;
        visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
        visuals.widgets.active.bg_fill = ACCENT_TEAL_DIM;
        visuals.selection.bg_fill = ACCENT_TEAL_DIM;
        visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_TEAL);
        ctx.set_visuals(visuals);

        let overlay_snapshot = self.overlay_state.read().map(|s| s.clone()).unwrap_or_default();

        // Main Ajazz-style Window Container
        let outer_frame = egui::Frame::NONE
            .fill(BG_WINDOW)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(10));

        egui::CentralPanel::default()
            .frame(outer_frame)
            .show(ctx, |ui| {
                // Top Header Bar (Draggable + Tabs + Status + Window Controls)
                self.render_top_bar(ui, ctx, &overlay_snapshot);
                ui.add_space(6.0);

                // Main Tab Content
                let footer_h = 42.0;
                let avail_h = (ui.available_height() - footer_h).max(200.0);
                egui::ScrollArea::vertical()
                    .max_height(avail_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        match self.active_tab {
                            NavTab::Main => self.render_main_tab(ui, &overlay_snapshot),
                            NavTab::Macro => self.render_macro_tab(ui),
                            NavTab::Overlay => self.render_overlay_tab(ui, &overlay_snapshot),
                            NavTab::Settings => self.render_settings_tab(ui),
                        }
                    });

                // Bottom Ajazz/x360ce Footer Bar
                self.render_footer_bar(ui, &overlay_snapshot);
            });

        // Drive both transparent HUD & near-cursor hover viewports!
        let overlay_cfg = self.settings.overlay.clone();
        self.overlay_renderer.show_secondary_viewports(ctx, &overlay_cfg);
    }
}

impl MainApp {
    fn render_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        snapshot: &OverlayState,
    ) {
        let bar_rect = Rect::from_min_size(
            ui.max_rect().min,
            Vec2::new(ui.available_width(), 48.0),
        );
        ui.painter().rect_filled(
            bar_rect,
            CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            },
            BG_PANEL,
        );
        ui.painter().line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.bottom()),
                Pos2::new(bar_rect.right(), bar_rect.bottom()),
            ],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );

        // Drag region across empty header space
        let drag_resp = ui.interact(
            bar_rect.shrink2(Vec2::new(160.0, 0.0)),
            ui.id().with("title_drag"),
            egui::Sense::drag(),
        );
        if drag_resp.dragged() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect.shrink2(Vec2::new(14.0, 8.0))), |ui| {
            ui.horizontal_centered(|ui| {
                // Brand title
                ui.label(
                    egui::RichText::new("▲ XBOX MOUSE")
                        .color(ACCENT_TEAL)
                        .strong()
                        .size(15.0),
                );
                ui.add_space(22.0);

                // Top tabs (Ajazz Driver style with underline bar)
                for (tab, title) in [
                    (NavTab::Main, "Main"),
                    (NavTab::Macro, "Macro"),
                    (NavTab::Overlay, "Overlay"),
                    (NavTab::Settings, "Settings"),
                ] {
                    let active = self.active_tab == tab;
                    let text_col = if active { TEXT_PRIMARY } else { TEXT_MUTED };
                    let resp = ui.add(
                        egui::Button::new(egui::RichText::new(title).color(text_col).size(14.0))
                            .frame(false),
                    );
                    if active {
                        let r = resp.rect;
                        ui.painter().line_segment(
                            [
                                Pos2::new(r.left() + 2.0, r.bottom() + 4.0),
                                Pos2::new(r.right() - 2.0, r.bottom() + 4.0),
                            ],
                            Stroke::new(2.0_f32, ACCENT_TEAL),
                        );
                    }
                    if resp.clicked() {
                        self.active_tab = tab;
                    }
                    ui.add_space(14.0);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(egui::RichText::new("✕").color(TEXT_MUTED).size(14.0)).frame(false))
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(egui::Button::new(egui::RichText::new("—").color(TEXT_MUTED).size(14.0)).frame(false))
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    ui.add_space(14.0);

                    // Live connection badge
                    let (badge_txt, badge_col) = if !snapshot.controller_connected {
                        ("DISCONNECTED", TEXT_MUTED)
                    } else if snapshot.is_simulation {
                        ("SIMULATION", WARN_YELLOW)
                    } else {
                        ("XBOX LIVE", ACCENT_TEAL)
                    };
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, badge_col))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(10, 3))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(badge_txt).color(badge_col).size(11.0).strong());
                        });
                });
            });
        });

        ui.advance_cursor_after_rect(bar_rect);
    }

    fn render_main_tab(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        ui.add_space(4.0);

        // 1. Yellow Duplicate Assignment Warning Banner (with Ignore button!)
        let duplicates = self.settings.find_duplicate_bindings();
        let active_warnings: Vec<_> = duplicates.iter().filter(|d| !d.is_ignored).cloned().collect();
        let ignored_count = duplicates.len().saturating_sub(active_warnings.len());

        if !active_warnings.is_empty() {
            egui::Frame::NONE
                .fill(WARN_BG)
                .stroke(Stroke::new(1.0_f32, WARN_BORDER))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    for warn in &active_warnings {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "⚠ Warning: \"{}\" di-assign ke lebih dari satu tombol controller: {}",
                                    warn.action_label,
                                    warn.triggers.join(", ")
                                ))
                                .color(WARN_YELLOW)
                                .size(12.5),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Ignore").color(WARN_YELLOW).size(11.5),
                                        )
                                        .fill(Color32::from_rgb(0x3F, 0x2F, 0x0A))
                                        .stroke(Stroke::new(1.0_f32, WARN_YELLOW)),
                                    )
                                    .clicked()
                                {
                                    if !self.settings.ignored_duplicate_warnings.contains(&warn.signature) {
                                        self.settings
                                            .ignored_duplicate_warnings
                                            .push(warn.signature.clone());
                                        self.apply_live_settings();
                                    }
                                }
                            });
                        });
                    }
                });
            ui.add_space(6.0);
        } else if ignored_count > 0 {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(format!("{} duplicate warning(s) ignored.", ignored_count))
                        .color(TEXT_MUTED)
                        .size(11.0),
                );
                if ui.small_button("Show Warnings").clicked() {
                    self.settings.ignored_duplicate_warnings.clear();
                    self.apply_live_settings();
                }
            });
            ui.add_space(4.0);
        }

        // Collect non-ignored conflicting trigger keys for per-button yellow text highlight
        let warned_triggers: std::collections::HashSet<String> = active_warnings
            .iter()
            .flat_map(|w| w.triggers.iter().cloned())
            .collect();

        // 2. x360ce-style 3-column Interactive Controller Remapper
        ui.horizontal(|ui| {
            ui.add_space(10.0);

            // LEFT COLUMN: LT, LB, Select, LS, D-Pad
            ui.vertical(|ui| {
                ui.set_width(245.0);
                ui.label(egui::RichText::new("LEFT INPUTS").color(TEXT_MUTED).size(11.0).strong());
                ui.add_space(4.0);
                for btn in [
                    XboxButton::LT,
                    XboxButton::LB,
                    XboxButton::Select,
                    XboxButton::LS,
                    XboxButton::DPadUp,
                    XboxButton::DPadDown,
                    XboxButton::DPadLeft,
                    XboxButton::DPadRight,
                ] {
                    self.render_button_slot_row(ui, btn, snapshot, &warned_triggers);
                }
            });

            ui.add_space(8.0);

            // CENTER: Visual Interactive Xbox Controller Diagram (Top + Front view, x360ce inspired)
            ui.vertical(|ui| {
                ui.set_width(480.0);
                self.render_xbox_controller_diagram(ui, snapshot, &warned_triggers);
            });

            ui.add_space(8.0);

            // RIGHT COLUMN: RT, RB, Y, X, B, A, Start, RS
            ui.vertical(|ui| {
                ui.set_width(245.0);
                ui.label(egui::RichText::new("RIGHT INPUTS").color(TEXT_MUTED).size(11.0).strong());
                ui.add_space(4.0);
                for btn in [
                    XboxButton::RT,
                    XboxButton::RB,
                    XboxButton::Y,
                    XboxButton::X,
                    XboxButton::B,
                    XboxButton::A,
                    XboxButton::Start,
                    XboxButton::RS,
                ] {
                    self.render_button_slot_row(ui, btn, snapshot, &warned_triggers);
                }
            });
        });

        ui.add_space(10.0);

        // 3. Multi-Button Combos Strip
        egui::Frame::NONE
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("COMBOS / CHORDS:").color(ACCENT_TEAL).size(12.0).strong());
                    let combo_keys: Vec<String> = self
                        .settings
                        .bindings
                        .keys()
                        .filter(|k| k.contains('+'))
                        .cloned()
                        .collect();

                    for key in combo_keys {
                        let is_selected = self.selected_target == EditorTarget::Combo(key.clone());
                        let label = self
                            .settings
                            .bindings
                            .get(&key)
                            .map(|b| b.display_label())
                            .unwrap_or_default();
                        let txt = format!("{} → {}", key, label);
                        let resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new(txt)
                                    .color(if is_selected { BG_WINDOW } else { TEXT_PRIMARY })
                                    .size(11.5),
                            )
                            .fill(if is_selected { ACCENT_TEAL } else { BG_CARD })
                            .stroke(Stroke::new(1.0_f32, if is_selected { ACCENT_TEAL } else { BORDER_SUBTLE })),
                        );
                        if resp.clicked() {
                            self.select_target(EditorTarget::Combo(key));
                        }
                    }

                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_combo_text)
                            .desired_width(95.0)
                            .hint_text("e.g. LB+RB+X"),
                    );
                    if ui.button("+ Add Combo").clicked() {
                        let key = self.new_combo_text.trim().to_string();
                        if key.contains('+') && !self.settings.bindings.contains_key(&key) {
                            self.settings.bindings.insert(
                                key.clone(),
                                BindingConfig::Key {
                                    keys: vec!["Ctrl".to_string(), "C".to_string()],
                                    hold: false,
                                    label: Some("Ctrl + C".to_string()),
                                    hold_duration_ms: None,
                                    show_hold_ring: Some(false),
                                },
                            );
                            self.apply_live_settings();
                            self.select_target(EditorTarget::Combo(key));
                        }
                    }
                });
            });

        ui.add_space(10.0);

        // 4. Bottom 4-Panel Action Editor (Ajazz Driver style!)
        self.render_ajazz_action_editor(ui);
    }

    fn render_button_slot_row(
        &mut self,
        ui: &mut egui::Ui,
        btn: XboxButton,
        snapshot: &OverlayState,
        warned_triggers: &std::collections::HashSet<String>,
    ) {
        let key = btn.short_name();
        let is_selected = self.selected_target == EditorTarget::Button(btn);
        let is_pressed = snapshot.button_state(btn).is_pressed;
        let is_warned = warned_triggers.contains(key);

        let action_lbl = self
            .settings
            .bindings
            .get(key)
            .map(|b| b.display_label())
            .unwrap_or_else(|| "Unassigned".to_string());

        let border_col = if is_selected {
            ACCENT_TEAL
        } else if is_pressed {
            Color32::from_rgb(0x38, 0xBD, 0xF8)
        } else if is_warned {
            WARN_YELLOW
        } else {
            BORDER_SUBTLE
        };

        let bg = if is_selected {
            Color32::from_rgb(0x16, 0x30, 0x32)
        } else if is_pressed {
            Color32::from_rgb(0x18, 0x26, 0x33)
        } else {
            BG_CARD
        };

        let resp = egui::Frame::NONE
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border_col))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{:<9}", key))
                            .color(if is_pressed { ACCENT_TEAL } else { TEXT_PRIMARY })
                            .strong()
                            .size(11.5),
                    );
                    let lbl_col = if is_warned { WARN_YELLOW } else { TEXT_MUTED };
                    ui.label(egui::RichText::new(action_lbl).color(lbl_col).size(11.5));
                });
            })
            .response
            .interact(egui::Sense::click());

        if resp.clicked() {
            self.select_target(EditorTarget::Button(btn));
        }
        ui.add_space(3.0);
    }

    fn render_xbox_controller_diagram(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &OverlayState,
        warned_triggers: &std::collections::HashSet<String>,
    ) {
        let desired = Vec2::new(476.0, 290.0);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, CornerRadius::same(8), BG_PANEL);
        painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, BORDER_SUBTLE), StrokeKind::Middle);

        let cx = rect.center().x;
        let top_y = rect.top() + 34.0;
        let body_y = rect.top() + 178.0;

        // Top View (LT, LB, RB, RT)
        let shell_fill = Color32::from_rgb(0x1B, 0x1E, 0x26);
        let shell_stroke = Stroke::new(1.5_f32, Color32::from_rgb(0x38, 0x41, 0x52));
        painter.rect(
            Rect::from_center_size(Pos2::new(cx, top_y + 12.0), Vec2::new(260.0, 42.0)),
            CornerRadius::same(18),
            shell_fill,
            shell_stroke,
            StrokeKind::Middle,
        );

        // Front Controller Body Silhouette
        painter.rect(
            Rect::from_center_size(Pos2::new(cx, body_y), Vec2::new(290.0, 152.0)),
            CornerRadius::same(38),
            shell_fill,
            shell_stroke,
            StrokeKind::Middle,
        );
        // Left & Right controller grips
        painter.circle(Pos2::new(cx - 115.0, body_y + 52.0), 42.0, shell_fill, shell_stroke);
        painter.circle(Pos2::new(cx + 115.0, body_y + 52.0), 42.0, shell_fill, shell_stroke);
        // Center Xbox guide emblem
        painter.circle(
            Pos2::new(cx, body_y - 42.0),
            14.0,
            Color32::from_rgb(0x25, 0x2A, 0x35),
            Stroke::new(1.5_f32, ACCENT_TEAL_DIM),
        );
        painter.text(
            Pos2::new(cx, body_y - 42.0),
            Align2::CENTER_CENTER,
            "X",
            FontId::proportional(11.0),
            ACCENT_TEAL,
        );

        // Helper closure for interactive controller hotspots
        let hotspots: Vec<(XboxButton, Pos2, Vec2, bool)> = vec![
            (XboxButton::LT, Pos2::new(cx - 88.0, top_y - 2.0), Vec2::new(50.0, 22.0), false),
            (XboxButton::LB, Pos2::new(cx - 88.0, top_y + 24.0), Vec2::new(56.0, 18.0), false),
            (XboxButton::RT, Pos2::new(cx + 88.0, top_y - 2.0), Vec2::new(50.0, 22.0), false),
            (XboxButton::RB, Pos2::new(cx + 88.0, top_y + 24.0), Vec2::new(56.0, 18.0), false),
            (XboxButton::Select, Pos2::new(cx - 32.0, body_y - 36.0), Vec2::splat(22.0), true),
            (XboxButton::Start, Pos2::new(cx + 32.0, body_y - 36.0), Vec2::splat(22.0), true),
            (XboxButton::LS, Pos2::new(cx - 94.0, body_y - 18.0), Vec2::splat(44.0), true),
            (XboxButton::RS, Pos2::new(cx + 46.0, body_y + 32.0), Vec2::splat(44.0), true),
            (XboxButton::Y, Pos2::new(cx + 96.0, body_y - 44.0), Vec2::splat(24.0), true),
            (XboxButton::X, Pos2::new(cx + 72.0, body_y - 20.0), Vec2::splat(24.0), true),
            (XboxButton::B, Pos2::new(cx + 120.0, body_y - 20.0), Vec2::splat(24.0), true),
            (XboxButton::A, Pos2::new(cx + 96.0, body_y + 4.0), Vec2::splat(24.0), true),
            (XboxButton::DPadUp, Pos2::new(cx - 46.0, body_y + 12.0), Vec2::splat(20.0), false),
            (XboxButton::DPadDown, Pos2::new(cx - 46.0, body_y + 52.0), Vec2::splat(20.0), false),
            (XboxButton::DPadLeft, Pos2::new(cx - 66.0, body_y + 32.0), Vec2::splat(20.0), false),
            (XboxButton::DPadRight, Pos2::new(cx - 26.0, body_y + 32.0), Vec2::splat(20.0), false),
        ];

        let mut clicked_btn = None;
        let pointer_pos = resp.interact_pointer_pos();

        for (btn, center, size, is_circle) in hotspots {
            let hit_rect = Rect::from_center_size(center, size);
            let is_selected = self.selected_target == EditorTarget::Button(btn);
            let is_pressed = snapshot.button_state(btn).is_pressed;
            let is_warned = warned_triggers.contains(btn.short_name());

            let fill = if is_pressed {
                ACCENT_TEAL
            } else if is_selected {
                Color32::from_rgb(0x1F, 0x4E, 0x4E)
            } else {
                Color32::from_rgb(0x28, 0x2E, 0x3A)
            };
            let stroke_col = if is_selected || is_pressed {
                ACCENT_TEAL
            } else if is_warned {
                WARN_YELLOW
            } else {
                Color32::from_rgb(0x47, 0x55, 0x69)
            };

            // Draw stick thumb dot offset for LS & RS
            if is_circle {
                let r = size.x * 0.5;
                painter.circle(center, r, fill, Stroke::new(1.5_f32, stroke_col));
                if btn == XboxButton::LS || btn == XboxButton::RS {
                    let axis = if btn == XboxButton::LS {
                        snapshot.left_stick
                    } else {
                        snapshot.right_stick
                    };
                    let dot = center + Vec2::new(axis[0], -axis[1]) * (r * 0.55);
                    painter.circle_filled(dot, 4.0, if is_pressed { BG_WINDOW } else { ACCENT_TEAL });
                }
            } else {
                painter.rect(
                    hit_rect,
                    CornerRadius::same(5),
                    fill,
                    Stroke::new(1.5_f32, stroke_col),
                    StrokeKind::Middle,
                );
            }

            let short = match btn {
                XboxButton::DPadUp => "▲",
                XboxButton::DPadDown => "▼",
                XboxButton::DPadLeft => "◀",
                XboxButton::DPadRight => "▶",
                XboxButton::Select => "VW",
                XboxButton::Start => "MN",
                other => other.short_name(),
            };
            painter.text(
                center,
                Align2::CENTER_CENTER,
                short,
                FontId::proportional(10.0),
                if is_pressed { BG_WINDOW } else { TEXT_PRIMARY },
            );

            if resp.clicked() {
                if let Some(p) = pointer_pos {
                    if hit_rect.contains(p) {
                        clicked_btn = Some(btn);
                    }
                }
            }
        }

        if let Some(btn) = clicked_btn {
            self.select_target(EditorTarget::Button(btn));
        }

        // Stick telemetry readout at bottom of diagram
        painter.text(
            Pos2::new(rect.left() + 14.0, rect.bottom() - 12.0),
            Align2::LEFT_CENTER,
            format!("L-Stick: ({:+.2}, {:+.2})", snapshot.left_stick[0], snapshot.left_stick[1]),
            FontId::proportional(11.0),
            TEXT_MUTED,
        );
        painter.text(
            Pos2::new(rect.right() - 14.0, rect.bottom() - 12.0),
            Align2::RIGHT_CENTER,
            format!("R-Stick: ({:+.2}, {:+.2})", snapshot.right_stick[0], snapshot.right_stick[1]),
            FontId::proportional(11.0),
            TEXT_MUTED,
        );
    }

    fn render_ajazz_action_editor(&mut self, ui: &mut egui::Ui) {
        let key = self.selected_target.trigger_key();
        let target_title = self.selected_target.display_name();

        egui::Frame::NONE
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Key Setting — {}", target_title))
                            .color(ACCENT_TEAL)
                            .strong()
                            .size(14.0),
                    );
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new("HUD Label:").color(TEXT_MUTED).size(12.0));
                    ui.add(egui::TextEdit::singleline(&mut self.custom_label_buf).desired_width(150.0));
                    ui.checkbox(&mut self.custom_hold_ring, "GTA-6 Hold Progress Ring");
                    if ui.button("Apply Label/Ring").clicked() {
                        if let Some(binding) = self.settings.bindings.get_mut(&key) {
                            let lbl = (!self.custom_label_buf.trim().is_empty())
                                .then(|| self.custom_label_buf.trim().to_string());
                            match binding {
                                BindingConfig::Mouse { label, show_hold_ring, .. } => {
                                    *label = lbl;
                                    *show_hold_ring = Some(self.custom_hold_ring);
                                }
                                BindingConfig::Key { label, show_hold_ring, .. } => {
                                    *label = lbl;
                                    *show_hold_ring = Some(self.custom_hold_ring);
                                }
                                BindingConfig::HoldModifierTap { label, show_hold_ring, .. } => {
                                    *label = lbl;
                                    *show_hold_ring = Some(self.custom_hold_ring);
                                }
                                BindingConfig::Macro { label, show_hold_ring, .. } => {
                                    *label = lbl;
                                    *show_hold_ring = Some(self.custom_hold_ring);
                                }
                                BindingConfig::CursorSpeed { label, .. }
                                | BindingConfig::ToggleOverlay { label } => {
                                    *label = lbl;
                                }
                            }
                            self.apply_live_settings();
                        }
                    }
                });

                ui.add_space(8.0);

                // 4-Card Row inspired directly by Ajazz Driver (Combination, Macro, Speed/System, Mouse)
                ui.columns(4, |cols| {
                    // Card 1: Combination (Keyboard / Shortcut)
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(&mut cols[0], |ui| {
                            ui.set_min_height(145.0);
                            ui.label(egui::RichText::new("Combination").color(TEXT_PRIMARY).strong());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.checkbox(&mut self.combo_ctrl, "Ctrl");
                                    ui.checkbox(&mut self.combo_alt, "Alt");
                                    ui.checkbox(&mut self.combo_shift, "Shift");
                                    ui.checkbox(&mut self.combo_win, "Win");
                                });
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("+ Key:").color(TEXT_MUTED).size(11.0));
                                    ui.add(egui::TextEdit::singleline(&mut self.combo_main_key).desired_width(82.0));
                                    egui::ComboBox::from_id_salt("combo_mode")
                                        .selected_text(match self.combo_hold_mode {
                                            0 => "Tap",
                                            1 => "Hold",
                                            _ => "HoldMod+Tap",
                                        })
                                        .width(96.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.combo_hold_mode, 0, "Tap");
                                            ui.selectable_value(&mut self.combo_hold_mode, 1, "Hold");
                                            ui.selectable_value(&mut self.combo_hold_mode, 2, "HoldMod+Tap");
                                        });
                                    if ui.button("Apply Key").clicked() {
                                        let mut mods = Vec::new();
                                        if self.combo_ctrl { mods.push("Ctrl".to_string()); }
                                        if self.combo_alt { mods.push("Alt".to_string()); }
                                        if self.combo_shift { mods.push("Shift".to_string()); }
                                        if self.combo_win { mods.push("Win".to_string()); }
                                        let main_k = self.combo_main_key.trim().to_string();

                                        let new_binding = if self.combo_hold_mode == 2 && !mods.is_empty() && !main_k.is_empty() {
                                            let lbl = format!("{} (Hold) + {}", mods.join("+"), main_k);
                                            BindingConfig::HoldModifierTap {
                                                hold_keys: mods,
                                                tap_keys: vec![main_k],
                                                label: Some(lbl),
                                                hold_duration_ms: None,
                                                show_hold_ring: Some(true),
                                            }
                                        } else {
                                            if !main_k.is_empty() {
                                                mods.push(main_k);
                                            }
                                            if mods.is_empty() {
                                                mods.push("Esc".to_string());
                                            }
                                            let hold = self.combo_hold_mode == 1;
                                            let lbl = if hold {
                                                format!("{} (Hold)", mods.join(" + "))
                                            } else {
                                                mods.join(" + ")
                                            };
                                            BindingConfig::Key {
                                                keys: mods,
                                                hold,
                                                label: Some(lbl),
                                                hold_duration_ms: None,
                                                show_hold_ring: Some(self.custom_hold_ring),
                                            }
                                        };
                                        self.settings.bindings.insert(key.clone(), new_binding);
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                });
                            });
                        });

                    // Card 2: Macro
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(&mut cols[1], |ui| {
                            ui.set_min_height(145.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Macro").color(TEXT_PRIMARY).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("Edit ✎").clicked() {
                                        self.active_tab = NavTab::Macro;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            if self.settings.macros.is_empty() {
                                ui.label(egui::RichText::new("No macros defined").color(TEXT_MUTED));
                            } else {
                                egui::ComboBox::from_id_salt("bind_macro_select")
                                    .selected_text(&self.selected_macro_to_bind)
                                    .width(170.0)
                                    .show_ui(ui, |ui| {
                                        for m in &self.settings.macros {
                                            ui.selectable_value(
                                                &mut self.selected_macro_to_bind,
                                                m.name.clone(),
                                                &m.name,
                                            );
                                        }
                                    });
                                ui.add_space(10.0);
                                if ui.button("Assign Macro").clicked() {
                                    let name = self.selected_macro_to_bind.clone();
                                    self.settings.bindings.insert(
                                        key.clone(),
                                        BindingConfig::Macro {
                                            macro_name: name.clone(),
                                            label: Some(format!("Macro: {}", name)),
                                            hold_duration_ms: None,
                                            show_hold_ring: Some(true),
                                        },
                                    );
                                    self.apply_live_settings();
                                    self.load_target_into_editor();
                                }
                            }
                        });

                    // Card 3: Speed / System (Focus, Fast, Toggle Overlay, Clear)
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(&mut cols[2], |ui| {
                            ui.set_min_height(145.0);
                            ui.label(egui::RichText::new("Speed / System").color(TEXT_PRIMARY).strong());
                            ui.add_space(6.0);
                            if ui.button("Focus Mode (0.5x)").clicked() {
                                self.settings.bindings.insert(
                                    key.clone(),
                                    BindingConfig::CursorSpeed {
                                        mode: SpeedKind::Focus,
                                        multiplier: self.settings.cursor.focus_multiplier,
                                        label: Some(format!("Focus ({:.1}x)", self.settings.cursor.focus_multiplier)),
                                    },
                                );
                                self.apply_live_settings();
                                self.load_target_into_editor();
                            }
                            if ui.button("Fast Cursor (2.0x)").clicked() {
                                self.settings.bindings.insert(
                                    key.clone(),
                                    BindingConfig::CursorSpeed {
                                        mode: SpeedKind::Fast,
                                        multiplier: self.settings.cursor.fast_multiplier,
                                        label: Some(format!("Fast ({:.1}x)", self.settings.cursor.fast_multiplier)),
                                    },
                                );
                                self.apply_live_settings();
                                self.load_target_into_editor();
                            }
                            if ui.button("Toggle Overlay").clicked() {
                                self.settings.bindings.insert(
                                    key.clone(),
                                    BindingConfig::ToggleOverlay {
                                        label: Some("Toggle Overlay".to_string()),
                                    },
                                );
                                self.apply_live_settings();
                                self.load_target_into_editor();
                            }
                            if ui.button("Unbind / Clear").clicked() {
                                self.settings.bindings.remove(&key);
                                self.apply_live_settings();
                                self.load_target_into_editor();
                            }
                        });

                    // Card 4: Mouse (Left, Right, Middle, Forward, Back)
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(&mut cols[3], |ui| {
                            ui.set_min_height(145.0);
                            ui.label(egui::RichText::new("Mouse").color(TEXT_PRIMARY).strong());
                            ui.add_space(4.0);
                            for kind in MouseButtonKind::ALL {
                                ui.radio_value(&mut self.mouse_kind, kind, kind.default_label());
                            }
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.mouse_hold, "Hold");
                                if ui.button("Apply Mouse").clicked() {
                                    self.settings.bindings.insert(
                                        key.clone(),
                                        BindingConfig::Mouse {
                                            button: self.mouse_kind,
                                            hold: self.mouse_hold,
                                            label: Some(self.mouse_kind.default_label().to_string()),
                                            hold_duration_ms: None,
                                            show_hold_ring: Some(self.custom_hold_ring),
                                        },
                                    );
                                    self.apply_live_settings();
                                    self.load_target_into_editor();
                                }
                            });
                        });
                });
            });
    }

    fn render_macro_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new("Macro Studio").color(ACCENT_TEAL).strong().size(16.0));
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.add_space(12.0);

            // Left Macro List (Ajazz style)
            egui::Frame::NONE
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(250.0);
                    ui.set_min_height(460.0);

                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Macro List").color(TEXT_PRIMARY).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("+ New").clicked() {
                                let n = self.settings.macros.len() + 1;
                                self.settings.macros.push(MacroDefinition {
                                    name: format!("Macro_{}", n),
                                    ..Default::default()
                                });
                                self.selected_macro_idx = self.settings.macros.len() - 1;
                                self.apply_live_settings();
                            }
                        });
                    });
                    ui.separator();

                    let mut delete_idx = None;
                    for (idx, m) in self.settings.macros.iter().enumerate() {
                        let active = idx == self.selected_macro_idx;
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(active, egui::RichText::new(&m.name).color(if active { ACCENT_TEAL } else { TEXT_PRIMARY }))
                                .clicked()
                            {
                                self.selected_macro_idx = idx;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if self.settings.macros.len() > 1 && ui.small_button("🗑").clicked() {
                                    delete_idx = Some(idx);
                                }
                            });
                        });
                    }
                    if let Some(idx) = delete_idx {
                        self.settings.macros.remove(idx);
                        self.selected_macro_idx = self.selected_macro_idx.min(self.settings.macros.len().saturating_sub(1));
                        self.apply_live_settings();
                    }
                });

            ui.add_space(10.0);

            // Right Macro Step Editor
            egui::Frame::NONE
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_min_width(720.0);
                    ui.set_min_height(460.0);

                    if let Some(macro_def) = self.settings.macros.get_mut(self.selected_macro_idx) {
                        let mut changed = false;

                        ui.horizontal(|ui| {
                            ui.label("Name:");
                            if ui.text_edit_singleline(&mut macro_def.name).changed() {
                                changed = true;
                            }
                            ui.add_space(12.0);
                            if ui.checkbox(&mut macro_def.hold_to_loop, "Hold to Loop").changed() {
                                changed = true;
                            }
                            ui.add_space(8.0);
                            ui.label("Loop:");
                            if ui.add(egui::DragValue::new(&mut macro_def.loop_count).range(1..=99)).changed() {
                                changed = true;
                            }
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label("Key:");
                            ui.add(egui::TextEdit::singleline(&mut self.new_macro_step_key).desired_width(80.0));
                            if ui.button("+ Key Tap").clicked() && !self.new_macro_step_key.trim().is_empty() {
                                macro_def.steps.push(MacroStep::KeyTap {
                                    key: self.new_macro_step_key.trim().to_string(),
                                });
                                changed = true;
                            }
                            if ui.button("+ Key Down").clicked() && !self.new_macro_step_key.trim().is_empty() {
                                macro_def.steps.push(MacroStep::KeyDown {
                                    key: self.new_macro_step_key.trim().to_string(),
                                });
                                changed = true;
                            }
                            if ui.button("+ Key Up").clicked() && !self.new_macro_step_key.trim().is_empty() {
                                macro_def.steps.push(MacroStep::KeyUp {
                                    key: self.new_macro_step_key.trim().to_string(),
                                });
                                changed = true;
                            }
                            ui.add_space(8.0);
                            ui.add(egui::DragValue::new(&mut self.new_macro_step_delay).range(1..=5000).suffix(" ms"));
                            if ui.button("+ Delay").clicked() {
                                macro_def.steps.push(MacroStep::DelayMs {
                                    ms: self.new_macro_step_delay,
                                });
                                changed = true;
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("macro_mouse_step")
                                .selected_text(self.new_macro_step_mouse.default_label())
                                .show_ui(ui, |ui| {
                                    for k in MouseButtonKind::ALL {
                                        ui.selectable_value(&mut self.new_macro_step_mouse, k, k.default_label());
                                    }
                                });
                            if ui.button("+ Mouse Click").clicked() {
                                macro_def.steps.push(MacroStep::MouseClick {
                                    button: self.new_macro_step_mouse,
                                });
                                changed = true;
                            }
                            if ui.button("Clear Steps").clicked() {
                                macro_def.steps.clear();
                                changed = true;
                            }
                        });

                        ui.separator();

                        let mut remove_step = None;
                        egui::ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                            for (i, step) in macro_def.steps.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("{:>2}.", i + 1)).color(TEXT_MUTED));
                                    let desc = match step {
                                        MacroStep::KeyTap { key } => format!("Key Tap: {}", key),
                                        MacroStep::KeyDown { key } => format!("Key Down: {}", key),
                                        MacroStep::KeyUp { key } => format!("Key Up: {}", key),
                                        MacroStep::MouseClick { button } => format!("Mouse Click: {}", button.default_label()),
                                        MacroStep::DelayMs { ms } => format!("Delay: {} ms", ms),
                                    };
                                    ui.label(desc);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("✕").clicked() {
                                            remove_step = Some(i);
                                        }
                                    });
                                });
                            }
                        });
                        if let Some(idx) = remove_step {
                            macro_def.steps.remove(idx);
                            changed = true;
                        }

                        if changed {
                            self.apply_live_settings();
                        }
                    }
                });
        });
    }

    fn render_overlay_tab(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            egui::Frame::NONE
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_min_width(600.0);
                    ui.label(
                        egui::RichText::new("Heads Up Display (NVIDIA Style)")
                            .color(ACCENT_TEAL)
                            .strong()
                            .size(16.0),
                    );
                    ui.add_space(10.0);

                    let mut changed = false;

                    let mut visible = snapshot.visible;
                    if ui.checkbox(&mut visible, "Show HUD Overlay").changed() {
                        if let Ok(mut s) = self.overlay_state.write() {
                            s.visible = visible;
                            s.bump_revision();
                        }
                        self.settings.overlay.visible_on_start = visible;
                        changed = true;
                    }

                    if ui
                        .checkbox(
                            &mut self.settings.overlay.cursor_hover_prompt,
                            "Show Click / Drag Overlay Near Mouse Pointer on Clickable/Link Hover",
                        )
                        .changed()
                    {
                        changed = true;
                    }

                    // Preview button for testing near-cursor hover overlay without needing a browser link
                    let mut preview_hover = self.demo_force_hover.load(Ordering::Relaxed);
                    if ui
                        .checkbox(&mut preview_hover, "Preview Near-Cursor Link Hover Overlay Now")
                        .changed()
                    {
                        self.demo_force_hover.store(preview_hover, Ordering::Relaxed);
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label("Preset Position:");
                        if ui.button("Bottom Left (0, 100)").clicked() {
                            self.settings.overlay.horizontal_pos = 0.0;
                            self.settings.overlay.vertical_pos = 100.0;
                            changed = true;
                        }
                        if ui.button("Top Left (0, 0)").clicked() {
                            self.settings.overlay.horizontal_pos = 0.0;
                            self.settings.overlay.vertical_pos = 0.0;
                            changed = true;
                        }
                        if ui.button("Top Right (100, 0)").clicked() {
                            self.settings.overlay.horizontal_pos = 100.0;
                            self.settings.overlay.vertical_pos = 0.0;
                            changed = true;
                        }
                        if ui.button("Bottom Right (100, 100)").clicked() {
                            self.settings.overlay.horizontal_pos = 100.0;
                            self.settings.overlay.vertical_pos = 100.0;
                            changed = true;
                        }
                    });

                    ui.add_space(10.0);
                    ui.label("Horizontal position (0 = Left, 100 = Right)");
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.overlay.horizontal_pos, 0.0..=100.0)
                                .step_by(1.0)
                                .suffix("%"),
                        )
                        .changed()
                    {
                        changed = true;
                    }

                    ui.add_space(8.0);
                    ui.label("Vertical position (0 = Top, 100 = Bottom)");
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.overlay.vertical_pos, 0.0..=100.0)
                                .step_by(1.0)
                                .suffix("%"),
                        )
                        .changed()
                    {
                        changed = true;
                    }

                    ui.add_space(8.0);
                    ui.label("Background opacity");
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.overlay.background_opacity, 0.0..=100.0)
                                .step_by(1.0)
                                .suffix("%"),
                        )
                        .changed()
                    {
                        changed = true;
                    }

                    if changed {
                        self.apply_live_settings();
                    }
                });
        });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            egui::Frame::NONE
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_min_width(600.0);
                    ui.label(
                        egui::RichText::new("Cursor, Scroll & Controller Calibration")
                            .color(ACCENT_TEAL)
                            .strong()
                            .size(16.0),
                    );
                    ui.add_space(10.0);

                    let mut changed = false;

                    let mut sim = self.force_demo.load(Ordering::Relaxed);
                    if ui
                        .checkbox(&mut sim, "Force Simulation / Demo Mode (no hardware required)")
                        .changed()
                    {
                        self.force_demo.store(sim, Ordering::Relaxed);
                    }

                    ui.add_space(8.0);
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.cursor.default_speed, 200.0..=3000.0)
                                .text("Default Cursor Speed (px/s)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.cursor.focus_multiplier, 0.1..=1.0)
                                .text("Focus Mode Multiplier (RT)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.cursor.fast_multiplier, 1.0..=4.0)
                                .text("Fast Mode Multiplier (LT)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.cursor.left_stick_deadzone, 0.02..=0.45)
                                .text("Left Stick Deadzone"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.cursor.response_curve, 1.0..=3.0)
                                .text("Cursor Response Curve"),
                        )
                        .changed();

                    ui.separator();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.scroll.speed, 2.0..=50.0)
                                .text("Right Stick Scroll Speed"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.scroll.right_stick_deadzone, 0.02..=0.45)
                                .text("Right Stick Deadzone"),
                        )
                        .changed();
                    changed |= ui.checkbox(&mut self.settings.scroll.invert_y, "Invert Vertical Scroll").changed();
                    changed |= ui.checkbox(&mut self.settings.scroll.invert_x, "Invert Horizontal Scroll").changed();

                    if changed {
                        self.apply_live_settings();
                    }
                });
        });
    }

    fn render_footer_bar(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 0,
                sw: 10,
                se: 10,
            })
            .inner_margin(egui::Margin::symmetric(14, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Poll: {} Hz  •  HUD Pos: ({:.0}%, {:.0}%)  •  Speed: {:.0} px/s",
                            self.settings.poll_rate_hz,
                            self.settings.overlay.horizontal_pos,
                            self.settings.overlay.vertical_pos,
                            snapshot.effective_cursor_speed
                        ))
                        .color(TEXT_MUTED)
                        .size(11.5),
                    );

                    if let Some((msg, is_err)) = &self.status_banner {
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(msg)
                                .color(if *is_err { WARN_YELLOW } else { ACCENT_TEAL })
                                .size(11.5),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_txt = if self.unsaved_changes {
                            "Save settings.json *"
                        } else {
                            "Save settings.json"
                        };
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(save_txt).color(BG_WINDOW).strong())
                                    .fill(ACCENT_TEAL),
                            )
                            .clicked()
                        {
                            self.save_to_disk();
                        }

                        if ui.button("Reset Defaults").clicked() {
                            self.settings = AppSettings::default();
                            self.apply_live_settings();
                            self.load_target_into_editor();
                            self.status_banner = Some(("Reset to defaults (click Save to persist)".to_string(), false));
                        }
                    });
                });
            });
    }
}
