use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Shape, Stroke, StrokeKind,
    Vec2, ViewportBuilder, ViewportCommand,
};

use crate::button_renderer::{
    configure_gta6_fonts, draw_circular_double_ring, draw_condensed_text,
    draw_gta6_action_prompt_button, draw_rect_double_ring, draw_xbox_button, with_alpha,
    ActionPromptAlignment, ActionPromptProps, ButtonDrawParams, COLOR_ACCENT_AMBER,
    COLOR_BASE_WHITE, COLOR_DETAIL_DARK, COLOR_PLUM_BORDER, COLOR_PLUM_DEEP, COLOR_PLUM_ELEVATED,
    COLOR_PLUM_SURFACE, COLOR_TEXT_MUTED,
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
    Main,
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
            EditorTarget::Combo(c) => format!("Combo: {}", c),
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
            .with_maximize_button(true)
            .with_minimize_button(true)
            .with_inner_size(Vec2::new(980.0, 680.0))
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

        if let Some(binding) = self.settings.bindings.get(&key).cloned() {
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
                BindingConfig::CursorSpeed { .. } | BindingConfig::ToggleOverlay { .. } => {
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

    fn action_label_for(&self, trigger: &str) -> String {
        self.settings
            .bindings
            .get(trigger)
            .map(|b| b.display_label())
            .unwrap_or_else(|| "UNASSIGNED".to_string())
    }
}

impl eframe::App for MainApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        crate::win_input::OVERLAY_CHROMA_KEY_F32
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        configure_gta6_fonts(ctx);

        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !is_maximized {
            crate::win_input::apply_window_colorkey_win32("Xbox Mouse Controller Studio");
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
        }

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = COLOR_PLUM_DEEP;
        visuals.window_fill = COLOR_PLUM_SURFACE;
        visuals.widgets.inactive.bg_fill = COLOR_PLUM_ELEVATED;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, COLOR_PLUM_BORDER);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, COLOR_BASE_WHITE);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x3D, 0x26, 0x43);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, COLOR_BASE_WHITE);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, COLOR_BASE_WHITE);
        visuals.widgets.active.bg_fill = COLOR_BASE_WHITE;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, COLOR_DETAIL_DARK);
        visuals.selection.bg_fill = COLOR_BASE_WHITE;
        visuals.selection.stroke = Stroke::new(1.0_f32, COLOR_DETAIL_DARK);
        ctx.set_visuals(visuals);

        let overlay_snapshot = self.overlay_state.read().map(|s| s.clone()).unwrap_or_default();
        if overlay_snapshot.overlay_drag_unlocked {
            if let Ok(guard) = self.shared_settings.read() {
                self.settings.overlay.horizontal_pos = guard.overlay.horizontal_pos;
                self.settings.overlay.vertical_pos = guard.overlay.vertical_pos;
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
            .fill(COLOR_PLUM_DEEP)
            .stroke(if is_maximized {
                Stroke::NONE
            } else {
                Stroke::new(1.0_f32, COLOR_PLUM_BORDER)
            })
            .corner_radius(outer_corner);

        egui::CentralPanel::default()
            .frame(outer_frame)
            .show(ctx, |ui| {
                self.paint_plum_backdrop(ui, outer_corner);

                self.render_top_bar(ui, ctx, &overlay_snapshot, is_maximized);

                let footer_h = 46.0;
                let avail_h = (ui.available_height() - footer_h).max(180.0);
                egui::ScrollArea::vertical()
                    .max_height(avail_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(16, 6))
                            .show(ui, |ui| {
                                match self.active_tab {
                                    NavTab::Main => self.render_main_tab(ui, &overlay_snapshot),
                                    NavTab::Macro => self.render_macro_tab(ui),
                                    NavTab::Overlay => {
                                        self.render_overlay_tab(ui, &overlay_snapshot)
                                    }
                                    NavTab::Settings => self.render_settings_tab(ui),
                                }
                            });
                    });

                self.render_footer_bar(ui, &overlay_snapshot, outer_corner);
            });

        // Drive autonomous deferred viewports (stay active even when Studio is minimized).
        let overlay_cfg = self.settings.overlay.clone();
        self.overlay_renderer
            .show_secondary_viewports(ctx, &overlay_cfg);

        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

impl MainApp {
    fn paint_plum_backdrop(&self, ui: &egui::Ui, corner: CornerRadius) {
        let rect = ui.max_rect();
        let top_glow = Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width(), (rect.height() * 0.45).max(160.0)),
        );
        ui.painter().rect_filled(
            top_glow,
            CornerRadius {
                nw: corner.nw,
                ne: corner.ne,
                sw: 0,
                se: 0,
            },
            Color32::from_rgba_unmultiplied(0x46, 0x22, 0x4E, 75),
        );
    }

    fn render_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        snapshot: &OverlayState,
        is_maximized: bool,
    ) {
        let bar_rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.available_width(), 50.0));
        ui.painter().rect_filled(
            bar_rect,
            CornerRadius {
                nw: if is_maximized { 0 } else { 10 },
                ne: if is_maximized { 0 } else { 10 },
                sw: 0,
                se: 0,
            },
            COLOR_PLUM_SURFACE,
        );
        ui.painter().line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.bottom()),
                Pos2::new(bar_rect.right(), bar_rect.bottom()),
            ],
            Stroke::new(1.0_f32, COLOR_PLUM_BORDER),
        );

        let drag_resp = ui.interact(
            bar_rect.shrink2(Vec2::new(220.0, 0.0)),
            ui.id().with("title_drag"),
            egui::Sense::click_and_drag(),
        );
        if drag_resp.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
        } else if drag_resp.dragged() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(bar_rect.shrink2(Vec2::new(14.0, 6.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    // Geometric Xbox emblem + title
                    let (emblem_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                    ui.painter().circle(
                        emblem_rect.center(),
                        9.5,
                        COLOR_BASE_WHITE,
                        Stroke::NONE,
                    );
                    ui.painter().text(
                        emblem_rect.center() + Vec2::new(0.0, 0.5),
                        Align2::CENTER_CENTER,
                        "X",
                        FontId::proportional(11.5),
                        COLOR_DETAIL_DARK,
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("XBOX MOUSE STUDIO")
                            .color(COLOR_BASE_WHITE)
                            .strong()
                            .size(14.5),
                    );
                    ui.add_space(18.0);

                    for (tab, title) in [
                        (NavTab::Main, "CONTROLS"),
                        (NavTab::Macro, "MACRO"),
                        (NavTab::Overlay, "OVERLAY"),
                        (NavTab::Settings, "SETTINGS"),
                    ] {
                        let active = self.active_tab == tab;
                        let text_col = if active {
                            COLOR_BASE_WHITE
                        } else {
                            COLOR_TEXT_MUTED
                        };
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(title)
                                        .color(text_col)
                                        .strong()
                                        .size(12.5),
                                )
                                .frame(false),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if active {
                            let r = resp.rect;
                            ui.painter().line_segment(
                                [
                                    Pos2::new(r.left() + 2.0, r.bottom() + 6.0),
                                    Pos2::new(r.right() - 2.0, r.bottom() + 6.0),
                                ],
                                Stroke::new(2.0_f32, COLOR_BASE_WHITE),
                            );
                        }
                        if resp.clicked() {
                            self.active_tab = tab;
                        }
                        ui.add_space(12.0);
                    }

                    // Window controls on far right: Close (X), Maximize/Restore ([]), Minimize (_)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Close
                        let (close_rect, close_resp) =
                            ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                        let close_hov = close_resp.hovered();
                        if close_hov {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                close_rect,
                                CornerRadius::same(5),
                                Color32::from_rgb(0x99, 0x1B, 0x1B),
                            );
                        }
                        ui.painter().text(
                            close_rect.center(),
                            Align2::CENTER_CENTER,
                            "X",
                            FontId::proportional(12.5),
                            if close_hov {
                                COLOR_BASE_WHITE
                            } else {
                                COLOR_TEXT_MUTED
                            },
                        );
                        if close_resp.on_hover_text("Close").clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }

                        ui.add_space(2.0);

                        // Maximize / Restore (Fullscreen Window)
                        let (max_rect, max_resp) =
                            ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                        let max_hov = max_resp.hovered();
                        if max_hov {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                max_rect,
                                CornerRadius::same(5),
                                COLOR_PLUM_ELEVATED,
                            );
                        }
                        let icon_col = if max_hov {
                            COLOR_BASE_WHITE
                        } else {
                            COLOR_TEXT_MUTED
                        };
                        let sq = Rect::from_center_size(max_rect.center(), Vec2::splat(10.0));
                        if is_maximized {
                            ui.painter().rect_stroke(
                                sq.translate(Vec2::new(1.5, -1.5)),
                                CornerRadius::same(1),
                                Stroke::new(1.2_f32, icon_col),
                                StrokeKind::Middle,
                            );
                            ui.painter().rect_filled(
                                sq.translate(Vec2::new(-1.0, 1.0)),
                                CornerRadius::same(1),
                                COLOR_PLUM_SURFACE,
                            );
                            ui.painter().rect_stroke(
                                sq.translate(Vec2::new(-1.0, 1.0)),
                                CornerRadius::same(1),
                                Stroke::new(1.3_f32, icon_col),
                                StrokeKind::Middle,
                            );
                        } else {
                            ui.painter().rect_stroke(
                                sq,
                                CornerRadius::same(1),
                                Stroke::new(1.4_f32, icon_col),
                                StrokeKind::Middle,
                            );
                        }
                        if max_resp
                            .on_hover_text(if is_maximized {
                                "Restore Window"
                            } else {
                                "Maximize / Fullscreen (F11)"
                            })
                            .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                        }

                        ui.add_space(2.0);

                        // Minimize
                        let (min_rect, min_resp) =
                            ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                        let min_hov = min_resp.hovered();
                        if min_hov {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                min_rect,
                                CornerRadius::same(5),
                                COLOR_PLUM_ELEVATED,
                            );
                        }
                        let min_col = if min_hov {
                            COLOR_BASE_WHITE
                        } else {
                            COLOR_TEXT_MUTED
                        };
                        ui.painter().line_segment(
                            [
                                Pos2::new(min_rect.center().x - 5.0, min_rect.center().y + 3.0),
                                Pos2::new(min_rect.center().x + 5.0, min_rect.center().y + 3.0),
                            ],
                            Stroke::new(1.5_f32, min_col),
                        );
                        if min_resp.on_hover_text("Minimize").clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }

                        ui.add_space(12.0);

                        let (status_txt, dot_col) = if !snapshot.controller_connected {
                            ("DISCONNECTED", COLOR_TEXT_MUTED)
                        } else if snapshot.is_simulation {
                            ("SIMULATION", COLOR_ACCENT_AMBER)
                        } else {
                            ("XBOX LIVE", COLOR_BASE_WHITE)
                        };
                        ui.label(
                            egui::RichText::new(status_txt)
                                .color(dot_col)
                                .strong()
                                .size(11.0),
                        );
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 4.0, dot_col);
                    });
                });
            },
        );

        ui.advance_cursor_after_rect(bar_rect);
    }

    fn render_main_tab(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        let avail_w = ui.available_width();

        // Centered GTA-6 style header ("DESKTOP MAPPING" with vertical stem)
        let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 38.0), egui::Sense::hover());
        draw_condensed_text(
            ui.painter(),
            Pos2::new(hdr_rect.center().x, hdr_rect.top() + 11.0),
            Align2::CENTER_CENTER,
            "DESKTOP MAPPING",
            19.0,
            COLOR_BASE_WHITE,
            1.0,
        );
        ui.painter().line_segment(
            [
                Pos2::new(hdr_rect.center().x, hdr_rect.top() + 24.0),
                Pos2::new(hdr_rect.center().x, hdr_rect.bottom()),
            ],
            Stroke::new(1.2_f32, with_alpha(COLOR_BASE_WHITE, 0.38)),
        );

        // Duplicate Assignment Warning Banner
        let duplicates = self.settings.find_duplicate_bindings();
        let active_warnings: Vec<_> = duplicates.iter().filter(|d| !d.is_ignored).cloned().collect();
        let ignored_count = duplicates.len().saturating_sub(active_warnings.len());

        if !active_warnings.is_empty() {
            egui::Frame::NONE
                .fill(Color32::from_rgb(0x36, 0x26, 0x12))
                .stroke(Stroke::new(1.0_f32, COLOR_ACCENT_AMBER))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for warn in &active_warnings {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Duplicate mapping: \"{}\" is assigned to {}",
                                    warn.action_label,
                                    warn.triggers.join(", ")
                                ))
                                .color(COLOR_ACCENT_AMBER)
                                .size(12.0),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Ignore")
                                                    .color(COLOR_DETAIL_DARK)
                                                    .strong()
                                                    .size(11.5),
                                            )
                                            .fill(COLOR_ACCENT_AMBER),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        if !self
                                            .settings
                                            .ignored_duplicate_warnings
                                            .contains(&warn.signature)
                                        {
                                            self.settings
                                                .ignored_duplicate_warnings
                                                .push(warn.signature.clone());
                                            self.apply_live_settings();
                                        }
                                    }
                                },
                            );
                        });
                    }
                });
            ui.add_space(6.0);
        } else if ignored_count > 0 {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} duplicate warning(s) ignored.", ignored_count))
                        .color(COLOR_TEXT_MUTED)
                        .size(11.5),
                );
                if ui
                    .small_button("Show Warnings")
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.settings.ignored_duplicate_warnings.clear();
                    self.apply_live_settings();
                }
            });
            ui.add_space(4.0);
        }

        let warned_triggers: std::collections::HashSet<String> = active_warnings
            .iter()
            .flat_map(|w| w.triggers.iter().cloned())
            .collect();

        // Responsive GTA-6 Controller Layout (3 columns when wide, stacked when narrow)
        let spin_angle = 0.0;
        if avail_w >= 720.0 {
            let col_gap = 10.0;
            let diagram_w = (avail_w * 0.45).clamp(300.0, 480.0);
            let side_col_w = ((avail_w - diagram_w - col_gap * 2.0) * 0.5).max(150.0);

            ui.horizontal(|ui| {
                // LEFT COLUMN: Label on left + Badge on right
                ui.vertical(|ui| {
                    ui.set_width(side_col_w);
                    for btn in [
                        XboxButton::Select,
                        XboxButton::LB,
                        XboxButton::LT,
                        XboxButton::DPadUp,
                        XboxButton::DPadDown,
                        XboxButton::DPadLeft,
                        XboxButton::DPadRight,
                        XboxButton::LS,
                    ] {
                        let st = snapshot.button_state(btn);
                        let label = self.action_label_for(btn.short_name());
                        let resp = draw_gta6_action_prompt_button(
                            ui,
                            &ActionPromptProps {
                                button: btn,
                                label: &label,
                                alignment: ActionPromptAlignment::LabelLeftIconRight,
                                is_selected: self.selected_target == EditorTarget::Button(btn),
                                is_pressed: st.is_pressed,
                                is_warned: warned_triggers.contains(btn.short_name()),
                                hold_progress: st.hold_progress,
                                show_hold_ring: st.show_hold_ring,
                                spin_angle_rad: spin_angle,
                                row_width: side_col_w,
                            },
                        );
                        if resp.clicked() {
                            self.select_target(EditorTarget::Button(btn));
                        }
                        ui.add_space(1.0);
                    }
                });

                ui.add_space(col_gap);

                // CENTER: Sculpted White Xbox Series X|S Controller Diagram
                ui.vertical(|ui| {
                    ui.set_width(diagram_w);
                    self.render_xbox_controller_diagram(ui, diagram_w, snapshot, &warned_triggers);
                });

                ui.add_space(col_gap);

                // RIGHT COLUMN: Badge on left + Label on right
                ui.vertical(|ui| {
                    ui.set_width(side_col_w);
                    for btn in [
                        XboxButton::Start,
                        XboxButton::RB,
                        XboxButton::RT,
                        XboxButton::Y,
                        XboxButton::X,
                        XboxButton::B,
                        XboxButton::A,
                        XboxButton::RS,
                    ] {
                        let st = snapshot.button_state(btn);
                        let label = self.action_label_for(btn.short_name());
                        let resp = draw_gta6_action_prompt_button(
                            ui,
                            &ActionPromptProps {
                                button: btn,
                                label: &label,
                                alignment: ActionPromptAlignment::IconLeftLabelRight,
                                is_selected: self.selected_target == EditorTarget::Button(btn),
                                is_pressed: st.is_pressed,
                                is_warned: warned_triggers.contains(btn.short_name()),
                                hold_progress: st.hold_progress,
                                show_hold_ring: st.show_hold_ring,
                                spin_angle_rad: spin_angle,
                                row_width: side_col_w,
                            },
                        );
                        if resp.clicked() {
                            self.select_target(EditorTarget::Button(btn));
                        }
                        ui.add_space(1.0);
                    }
                });
            });
        } else {
            // Compact stacked layout when Studio window is narrowed by user
            let diagram_w = avail_w.clamp(280.0, 420.0);
            ui.vertical_centered(|ui| {
                self.render_xbox_controller_diagram(ui, diagram_w, snapshot, &warned_triggers);
            });
            ui.add_space(6.0);
            let half_w = ((avail_w - 10.0) * 0.5).max(160.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(half_w);
                    for btn in [
                        XboxButton::Select,
                        XboxButton::LB,
                        XboxButton::LT,
                        XboxButton::DPadUp,
                        XboxButton::DPadDown,
                        XboxButton::DPadLeft,
                        XboxButton::DPadRight,
                        XboxButton::LS,
                    ] {
                        let st = snapshot.button_state(btn);
                        let label = self.action_label_for(btn.short_name());
                        let resp = draw_gta6_action_prompt_button(
                            ui,
                            &ActionPromptProps {
                                button: btn,
                                label: &label,
                                alignment: ActionPromptAlignment::LabelLeftIconRight,
                                is_selected: self.selected_target == EditorTarget::Button(btn),
                                is_pressed: st.is_pressed,
                                is_warned: warned_triggers.contains(btn.short_name()),
                                hold_progress: st.hold_progress,
                                show_hold_ring: st.show_hold_ring,
                                spin_angle_rad: spin_angle,
                                row_width: half_w,
                            },
                        );
                        if resp.clicked() {
                            self.select_target(EditorTarget::Button(btn));
                        }
                    }
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width(half_w);
                    for btn in [
                        XboxButton::Start,
                        XboxButton::RB,
                        XboxButton::RT,
                        XboxButton::Y,
                        XboxButton::X,
                        XboxButton::B,
                        XboxButton::A,
                        XboxButton::RS,
                    ] {
                        let st = snapshot.button_state(btn);
                        let label = self.action_label_for(btn.short_name());
                        let resp = draw_gta6_action_prompt_button(
                            ui,
                            &ActionPromptProps {
                                button: btn,
                                label: &label,
                                alignment: ActionPromptAlignment::IconLeftLabelRight,
                                is_selected: self.selected_target == EditorTarget::Button(btn),
                                is_pressed: st.is_pressed,
                                is_warned: warned_triggers.contains(btn.short_name()),
                                hold_progress: st.hold_progress,
                                show_hold_ring: st.show_hold_ring,
                                spin_angle_rad: spin_angle,
                                row_width: half_w,
                            },
                        );
                        if resp.clicked() {
                            self.select_target(EditorTarget::Button(btn));
                        }
                    }
                });
            });
        }

        ui.add_space(8.0);

        // Multi-button Combos / Chords strip
        egui::Frame::NONE
            .fill(COLOR_PLUM_SURFACE)
            .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("COMBOS / CHORDS")
                            .color(COLOR_TEXT_MUTED)
                            .strong()
                            .size(11.5),
                    );
                    ui.add_space(6.0);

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
                        let txt = format!("{}  :  {}", key, label.to_ascii_uppercase());
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(txt)
                                        .color(if is_selected {
                                            COLOR_DETAIL_DARK
                                        } else {
                                            COLOR_BASE_WHITE
                                        })
                                        .strong()
                                        .size(11.0),
                                )
                                .fill(if is_selected {
                                    COLOR_BASE_WHITE
                                } else {
                                    COLOR_PLUM_ELEVATED
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if is_selected {
                                        COLOR_BASE_WHITE
                                    } else {
                                        COLOR_PLUM_BORDER
                                    },
                                )),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.select_target(EditorTarget::Combo(key));
                        }
                    }

                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_combo_text)
                            .desired_width(90.0)
                            .hint_text("e.g. LB+RB+X"),
                    );
                    if ui
                        .button("+ Add Combo")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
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

        ui.add_space(8.0);

        self.render_action_editor(ui);
    }

    /// Renders a sculpted white Xbox Series X|S vector controller matching the GTA 6 reference,
    /// using an epaint Mesh for clean concave palm-arch geometry and keeping labels strictly to
    /// ABXY, LB/RB, and LT/RT.
    fn render_xbox_controller_diagram(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        snapshot: &OverlayState,
        warned_triggers: &std::collections::HashSet<String>,
    ) {
        let diagram_h = (width * 0.62).clamp(225.0, 275.0);
        let desired = Vec2::new(width, diagram_h);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
        let painter = ui.painter_at(rect);

        let scale = (width / 350.0).clamp(0.82, 1.24);
        let cx = rect.center().x;
        let cy = rect.center().y - 4.0 * scale;
        let p = |dx: f32, dy: f32| Pos2::new(cx + dx * scale, cy + dy * scale);

        let shell_outline = Color32::from_rgb(0x16, 0x0E, 0x19);
        let well_dark = Color32::from_rgb(0x1D, 0x16, 0x22);
        let cap_dark = Color32::from_rgb(0x2B, 0x22, 0x32);

        // 1. Triggers (LT / RT) peeking compactly behind top outer shoulder edges
        let lt_rect = Rect::from_center_size(p(-78.0, -70.0), Vec2::new(32.0 * scale, 13.0 * scale));
        let rt_rect = Rect::from_center_size(p(78.0, -70.0), Vec2::new(32.0 * scale, 13.0 * scale));

        // 2. Bumpers (LB / RB) hugging the top shoulder contour seamlessly
        let lb_rect = Rect::from_center_size(p(-74.0, -59.0), Vec2::new(56.0 * scale, 15.0 * scale));
        let rb_rect = Rect::from_center_size(p(74.0, -59.0), Vec2::new(56.0 * scale, 15.0 * scale));

        for (btn, r_box, cr_val) in [
            (XboxButton::LT, lt_rect, 5),
            (XboxButton::RT, rt_rect, 5),
            (XboxButton::LB, lb_rect, 7),
            (XboxButton::RB, rb_rect, 7),
        ] {
            let is_sel = self.selected_target == EditorTarget::Button(btn);
            let is_prs = snapshot.button_state(btn).is_pressed;
            let is_wrn = warned_triggers.contains(btn.short_name());
            let fill = if is_sel || is_prs {
                COLOR_BASE_WHITE
            } else if is_wrn {
                Color32::from_rgb(0x52, 0x38, 0x18)
            } else if matches!(btn, XboxButton::LT | XboxButton::RT) {
                Color32::from_rgb(0xCF, 0xC6, 0xD8)
            } else {
                Color32::from_rgb(0xE8, 0xE2, 0xEE)
            };
            let cr = CornerRadius::same(cr_val);
            if is_sel || is_prs {
                draw_rect_double_ring(&painter, r_box, cr, 1.0);
            }
            painter.rect(
                r_box,
                cr,
                fill,
                Stroke::new(1.6_f32, shell_outline),
                StrokeKind::Middle,
            );
        }

        // 3. Sculpted Ergonomic Controller Silhouette via star-fan epaint::Mesh (handles concave palm arch cleanly)
        let mut outline_pts: Vec<Pos2> = Vec::new();
        let right_curves: [([f32; 2], [f32; 2], [f32; 2], [f32; 2]); 6] = [
            ([0.0, -59.0], [34.0, -59.0], [66.0, -58.0], [92.0, -49.0]),
            ([92.0, -49.0], [116.0, -39.0], [128.0, -10.0], [134.0, 28.0]),
            ([134.0, 28.0], [139.0, 62.0], [134.0, 94.0], [116.0, 99.0]),
            ([116.0, 99.0], [102.0, 103.0], [90.0, 82.0], [74.0, 56.0]),
            ([74.0, 56.0], [62.0, 36.0], [46.0, 32.0], [26.0, 32.0]),
            ([26.0, 32.0], [13.0, 32.0], [5.0, 32.0], [0.0, 32.0]),
        ];

        for (p0, c1, c2, p3) in right_curves {
            sample_cubic_bezier(
                p(p0[0], p0[1]),
                p(c1[0], c1[1]),
                p(c2[0], c2[1]),
                p(p3[0], p3[1]),
                12,
                &mut outline_pts,
            );
        }
        let mut left_pts = outline_pts.clone();
        left_pts.reverse();
        for pt in left_pts {
            let dx = pt.x - cx;
            outline_pts.push(Pos2::new(cx - dx, pt.y));
        }

        if outline_pts.len() >= 3 {
            let mut mesh = egui::epaint::Mesh::default();
            let hub = p(0.0, -12.0);
            mesh.colored_vertex(hub, Color32::from_rgb(0xFF, 0xFF, 0xFF));
            for &pt in &outline_pts {
                let ny = ((pt.y - cy) / (100.0 * scale)).clamp(-0.6, 1.0);
                let col = if ny > 0.35 {
                    Color32::from_rgb(0xDE, 0xD4, 0xE7)
                } else if ny > 0.0 {
                    Color32::from_rgb(0xEF, 0xEA, 0xF5)
                } else {
                    Color32::from_rgb(0xFA, 0xF8, 0xFC)
                };
                mesh.colored_vertex(pt, col);
            }
            let n = outline_pts.len() as u32;
            for i in 0..n {
                let next = (i + 1) % n;
                mesh.add_triangle(0, 1 + i, 1 + next);
            }
            painter.add(Shape::mesh(mesh));
        }

        // Crisp outer controller contour stroke
        painter.add(Shape::closed_line(
            outline_pts,
            Stroke::new(2.1_f32, shell_outline),
        ));

        // 4. Center Xbox Guide Button (authentic white/silver sphere with dark curved Xbox X)
        let guide_pos = p(0.0, -38.0);
        let gr = 11.5 * scale;
        painter.circle(
            guide_pos,
            gr,
            well_dark,
            Stroke::new(1.6_f32, Color32::from_rgb(0xC9, 0xBF, 0xD2)),
        );
        // White Xbox X-arms inside Guide button (graphic logo, no text)
        let arm_stroke = Stroke::new((2.1 * scale).max(1.4), COLOR_BASE_WHITE);
        let mut x1 = Vec::new();
        sample_cubic_bezier(
            guide_pos + Vec2::new(-gr * 0.62, -gr * 0.56),
            guide_pos + Vec2::new(-gr * 0.15, -gr * 0.12),
            guide_pos + Vec2::new(gr * 0.18, gr * 0.16),
            guide_pos + Vec2::new(gr * 0.64, gr * 0.58),
            6,
            &mut x1,
        );
        let mut x2 = Vec::new();
        sample_cubic_bezier(
            guide_pos + Vec2::new(gr * 0.62, -gr * 0.56),
            guide_pos + Vec2::new(gr * 0.15, -gr * 0.12),
            guide_pos + Vec2::new(-gr * 0.18, gr * 0.16),
            guide_pos + Vec2::new(-gr * 0.64, gr * 0.58),
            6,
            &mut x2,
        );
        painter.add(Shape::line(x1, arm_stroke));
        painter.add(Shape::line(x2, arm_stroke));

        // Subtle Share pill dot (hardware detail, no text)
        let share_pos = p(0.0, -5.0);
        painter.rect(
            Rect::from_center_size(share_pos, Vec2::new(12.0 * scale, 8.5 * scale)),
            CornerRadius::same(4),
            Color32::from_rgb(0xFF, 0xFF, 0xFF),
            Stroke::new(1.0_f32, Color32::from_rgb(0xC6, 0xBC, 0xD0)),
            StrokeKind::Middle,
        );

        // 5. Interactive Hotspots (Triggers, Bumpers, View/Menu, Sticks, D-Pad, ABXY)
        let hotspots: Vec<(XboxButton, Pos2, Vec2, bool)> = vec![
            (XboxButton::LT, lt_rect.center(), lt_rect.size(), false),
            (XboxButton::RT, rt_rect.center(), rt_rect.size(), false),
            (XboxButton::LB, lb_rect.center(), lb_rect.size(), false),
            (XboxButton::RB, rb_rect.center(), rb_rect.size(), false),
            (XboxButton::Select, p(-21.0, -17.0), Vec2::splat(13.0 * scale), true),
            (XboxButton::Start, p(21.0, -17.0), Vec2::splat(13.0 * scale), true),
            (XboxButton::LS, p(-68.0, -21.0), Vec2::splat(34.0 * scale), true),
            (XboxButton::RS, p(38.0, 12.0), Vec2::splat(34.0 * scale), true),
            (XboxButton::Y, p(74.0, -35.0), Vec2::splat(17.5 * scale), true),
            (XboxButton::X, p(56.0, -18.5), Vec2::splat(17.5 * scale), true),
            (XboxButton::B, p(92.0, -18.5), Vec2::splat(17.5 * scale), true),
            (XboxButton::A, p(74.0, -2.0), Vec2::splat(17.5 * scale), true),
            (XboxButton::DPadUp, p(-38.0, 0.5), Vec2::splat(13.0 * scale), false),
            (XboxButton::DPadDown, p(-38.0, 23.5), Vec2::splat(13.0 * scale), false),
            (XboxButton::DPadLeft, p(-49.5, 12.0), Vec2::splat(13.0 * scale), false),
            (XboxButton::DPadRight, p(-26.5, 12.0), Vec2::splat(13.0 * scale), false),
        ];

        // Circular dark D-Pad dish behind the faceted cross
        let dpad_center = p(-38.0, 12.0);
        painter.circle(
            dpad_center,
            19.5 * scale,
            well_dark,
            Stroke::new(1.5_f32, Color32::from_rgb(0x9E, 0x94, 0xA8)),
        );
        // Center cross hub
        painter.rect_filled(
            Rect::from_center_size(dpad_center, Vec2::splat(12.0 * scale)),
            CornerRadius::ZERO,
            Color32::from_rgb(0x3F, 0x35, 0x47),
        );

        let mut clicked_btn = None;
        let pointer_pos = resp.interact_pointer_pos();
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let mut hovering_any = false;

        for (btn, center, size, is_circle) in hotspots {
            let hit_rect = Rect::from_center_size(center, size);
            let is_hovered = hover_pos.map(|pt| hit_rect.contains(pt)).unwrap_or(false);
            if is_hovered {
                hovering_any = true;
            }
            let is_selected = self.selected_target == EditorTarget::Button(btn);
            let is_pressed = snapshot.button_state(btn).is_pressed;
            let is_warned = warned_triggers.contains(btn.short_name());

            let is_shoulder = matches!(
                btn,
                XboxButton::LT | XboxButton::RT | XboxButton::LB | XboxButton::RB
            );

            if is_shoulder {
                // Keep LB/RB/LT/RT labels cleanly per user request
                let txt_col = if is_warned && !is_selected && !is_pressed {
                    COLOR_ACCENT_AMBER
                } else {
                    COLOR_DETAIL_DARK
                };
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    btn.short_name(),
                    FontId::proportional(9.0 * scale),
                    txt_col,
                );
            } else if is_circle {
                let r = size.x * 0.5;
                if is_selected || is_pressed {
                    draw_circular_double_ring(&painter, center, r, 1.0);
                }

                if btn == XboxButton::LS || btn == XboxButton::RS {
                    // Dark thumbstick dish + moving cap (NO "L"/"R" text)
                    painter.circle(
                        center,
                        r,
                        well_dark,
                        Stroke::new(
                            1.5_f32,
                            if is_selected || is_pressed || is_hovered {
                                COLOR_BASE_WHITE
                            } else {
                                Color32::from_rgb(0x8B, 0x80, 0x96)
                            },
                        ),
                    );
                    let axis = if btn == XboxButton::LS {
                        snapshot.left_stick
                    } else {
                        snapshot.right_stick
                    };
                    let cap_center = center + Vec2::new(axis[0], -axis[1]) * (r * 0.34);
                    let cap_fill = if is_pressed || is_hovered {
                        COLOR_BASE_WHITE
                    } else {
                        cap_dark
                    };
                    painter.circle(
                        cap_center,
                        r * 0.70,
                        cap_fill,
                        Stroke::new(
                            1.3_f32,
                            if is_pressed || is_hovered {
                                COLOR_DETAIL_DARK
                            } else {
                                Color32::from_rgb(0x6D, 0x5D, 0x73)
                            },
                        ),
                    );
                    painter.circle_stroke(
                        cap_center,
                        r * 0.44,
                        Stroke::new(
                            1.0_f32,
                            with_alpha(
                                if is_pressed || is_hovered {
                                    COLOR_DETAIL_DARK
                                } else {
                                    COLOR_BASE_WHITE
                                },
                                0.25,
                            ),
                        ),
                    );
                } else if matches!(btn, XboxButton::Select | XboxButton::Start) {
                    // Clean small white View/Menu buttons with graphic icons ONLY (NO "VW"/"MN" text)
                    let active = is_selected || is_pressed || is_hovered;
                    let fill = if active {
                        COLOR_DETAIL_DARK
                    } else {
                        Color32::from_rgb(0xFF, 0xFF, 0xFF)
                    };
                    let icon_col = if active {
                        COLOR_BASE_WHITE
                    } else {
                        Color32::from_rgb(0x6B, 0x5E, 0x76)
                    };
                    painter.circle(
                        center,
                        r,
                        fill,
                        Stroke::new(
                            1.1_f32,
                            if active {
                                COLOR_BASE_WHITE
                            } else {
                                Color32::from_rgb(0xC6, 0xBC, 0xD0)
                            },
                        ),
                    );
                    if btn == XboxButton::Start {
                        let hw = r * 0.44;
                        let st = Stroke::new((1.1 * scale).max(1.0), icon_col);
                        for dy in [-2.0 * scale, 0.0, 2.0 * scale] {
                            painter.line_segment(
                                [
                                    Pos2::new(center.x - hw, center.y + dy),
                                    Pos2::new(center.x + hw, center.y + dy),
                                ],
                                st,
                            );
                        }
                    } else {
                        let bsz = Vec2::new(4.2 * scale, 3.4 * scale);
                        let st = Stroke::new(1.0_f32, icon_col);
                        painter.rect_stroke(
                            Rect::from_center_size(center + Vec2::new(-1.0 * scale, -0.9 * scale), bsz),
                            CornerRadius::same(1),
                            st,
                            StrokeKind::Middle,
                        );
                        painter.rect(
                            Rect::from_center_size(center + Vec2::new(1.0 * scale, 0.9 * scale), bsz),
                            CornerRadius::same(1),
                            fill,
                            st,
                            StrokeKind::Middle,
                        );
                    }
                } else {
                    // ABXY face buttons (keep A, X, B, Y text cleanly per user request)
                    let (fill, txt_col) = if is_selected || is_pressed || is_hovered {
                        (COLOR_BASE_WHITE, COLOR_DETAIL_DARK)
                    } else if is_warned {
                        (Color32::from_rgb(0x52, 0x38, 0x18), COLOR_ACCENT_AMBER)
                    } else {
                        (Color32::from_rgb(0x14, 0x0E, 0x18), COLOR_BASE_WHITE)
                    };
                    let stroke_col = if is_selected || is_pressed || is_hovered {
                        shell_outline
                    } else if is_warned {
                        COLOR_ACCENT_AMBER
                    } else {
                        Color32::from_rgb(0x88, 0x7D, 0x94)
                    };
                    painter.circle(center, r, fill, Stroke::new(1.3_f32, stroke_col));
                    painter.text(
                        center + Vec2::new(0.0, 0.4),
                        Align2::CENTER_CENTER,
                        btn.short_name(),
                        FontId::proportional(10.0 * scale),
                        txt_col,
                    );
                }
            } else {
                // Faceted dark D-Pad arms (NO "U"/"D"/"L"/"R" text)
                let arm_fill = if is_selected || is_pressed || is_hovered {
                    COLOR_BASE_WHITE
                } else {
                    Color32::from_rgb(0x4E, 0x44, 0x57)
                };
                if is_selected || is_pressed {
                    draw_rect_double_ring(&painter, hit_rect, CornerRadius::same(2), 1.0);
                }
                painter.rect(
                    hit_rect,
                    CornerRadius::same(2),
                    arm_fill,
                    Stroke::new(1.0_f32, Color32::from_rgb(0x2A, 0x20, 0x31)),
                    StrokeKind::Middle,
                );
            }

            if resp.clicked() {
                if let Some(pt) = pointer_pos {
                    if hit_rect.contains(pt) {
                        clicked_btn = Some(btn);
                    }
                }
            }
        }

        if hovering_any {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        if let Some(btn) = clicked_btn {
            self.select_target(EditorTarget::Button(btn));
        }
    }

    fn render_action_editor(&mut self, ui: &mut egui::Ui) {
        let key = self.selected_target.trigger_key();
        let target_title = self.selected_target.display_name();
        let is_combo = matches!(self.selected_target, EditorTarget::Combo(_));

        egui::Frame::NONE
            .fill(COLOR_PLUM_SURFACE)
            .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Top inspector header: badge + title + HUD Label + Hold Ring + Unbind (wrapped cleanly!)
                ui.horizontal_wrapped(|ui| {
                    if let EditorTarget::Button(btn) = self.selected_target {
                        let (badge_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                        draw_xbox_button(
                            ui.painter(),
                            btn,
                            badge_rect,
                            &ButtonDrawParams {
                                active_double_ring: true,
                                ..Default::default()
                            },
                        );
                        ui.add_space(4.0);
                    }

                    ui.label(
                        egui::RichText::new(format!(
                            "KEY SETTING: {}",
                            target_title.to_ascii_uppercase()
                        ))
                        .color(COLOR_BASE_WHITE)
                        .strong()
                        .size(13.5),
                    );

                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("HUD Label:")
                            .color(COLOR_TEXT_MUTED)
                            .size(12.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.custom_label_buf)
                            .desired_width(140.0),
                    );
                    ui.checkbox(&mut self.custom_hold_ring, "Spinning Hold Ring");

                    if ui
                        .button("Apply Label / Ring")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(binding) = self.settings.bindings.get_mut(&key) {
                            let lbl = (!self.custom_label_buf.trim().is_empty())
                                .then(|| self.custom_label_buf.trim().to_string());
                            match binding {
                                BindingConfig::Mouse {
                                    label,
                                    show_hold_ring,
                                    ..
                                }
                                | BindingConfig::Key {
                                    label,
                                    show_hold_ring,
                                    ..
                                }
                                | BindingConfig::HoldModifierTap {
                                    label,
                                    show_hold_ring,
                                    ..
                                }
                                | BindingConfig::Macro {
                                    label,
                                    show_hold_ring,
                                    ..
                                } => {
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

                    if ui
                        .button(if is_combo { "Delete Combo" } else { "Unbind" })
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.settings.bindings.remove(&key);
                        self.apply_live_settings();
                        if is_combo {
                            self.select_target(EditorTarget::Button(XboxButton::A));
                        } else {
                            self.load_target_into_editor();
                        }
                    }
                });

                ui.add_space(8.0);

                // Segmented Mode Selector
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("ACTION TYPE:")
                            .color(COLOR_TEXT_MUTED)
                            .strong()
                            .size(11.5),
                    );
                    ui.add_space(6.0);
                    for (mode, label) in [
                        (ActionEditorMode::Mouse, "Mouse"),
                        (ActionEditorMode::Key, "Key / Shortcut"),
                        (ActionEditorMode::Macro, "Macro"),
                        (ActionEditorMode::System, "Speed / System"),
                    ] {
                        let active = self.editor_mode == mode;
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(label)
                                        .color(if active {
                                            COLOR_DETAIL_DARK
                                        } else {
                                            COLOR_BASE_WHITE
                                        })
                                        .strong()
                                        .size(12.0),
                                )
                                .fill(if active {
                                    COLOR_BASE_WHITE
                                } else {
                                    COLOR_PLUM_ELEVATED
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if active {
                                        COLOR_BASE_WHITE
                                    } else {
                                        COLOR_PLUM_BORDER
                                    },
                                )),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.editor_mode = mode;
                        }
                    }
                });

                ui.add_space(8.0);

                // Focused Editor Content
                egui::Frame::NONE
                    .fill(COLOR_PLUM_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.editor_mode {
                            ActionEditorMode::Mouse => {
                                ui.horizontal_wrapped(|ui| {
                                    for kind in MouseButtonKind::ALL {
                                        ui.radio_value(
                                            &mut self.mouse_kind,
                                            kind,
                                            kind.default_label(),
                                        );
                                    }
                                    ui.add_space(10.0);
                                    ui.checkbox(&mut self.mouse_hold, "Hold while pressed");
                                    ui.add_space(10.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Apply Mouse")
                                                    .color(COLOR_DETAIL_DARK)
                                                    .strong(),
                                            )
                                            .fill(COLOR_BASE_WHITE),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.settings.bindings.insert(
                                            key.clone(),
                                            BindingConfig::Mouse {
                                                button: self.mouse_kind,
                                                hold: self.mouse_hold,
                                                label: Some(
                                                    self.mouse_kind.default_label().to_string(),
                                                ),
                                                hold_duration_ms: None,
                                                show_hold_ring: Some(self.custom_hold_ring),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                });
                            }
                            ActionEditorMode::Key => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(&mut self.combo_ctrl, "Ctrl");
                                    ui.checkbox(&mut self.combo_alt, "Alt");
                                    ui.checkbox(&mut self.combo_shift, "Shift");
                                    ui.checkbox(&mut self.combo_win, "Win");
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Key:")
                                            .color(COLOR_TEXT_MUTED)
                                            .size(12.0),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.combo_main_key)
                                            .desired_width(96.0),
                                    );
                                    ui.add_space(6.0);
                                    egui::ComboBox::from_id_salt("combo_mode")
                                        .selected_text(match self.combo_hold_mode {
                                            0 => "Tap",
                                            1 => "Hold",
                                            _ => "Hold Mod + Tap Key",
                                        })
                                        .width(148.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.combo_hold_mode, 0, "Tap");
                                            ui.selectable_value(
                                                &mut self.combo_hold_mode,
                                                1,
                                                "Hold",
                                            );
                                            ui.selectable_value(
                                                &mut self.combo_hold_mode,
                                                2,
                                                "Hold Mod + Tap Key",
                                            );
                                        });
                                    ui.add_space(8.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Apply Key")
                                                    .color(COLOR_DETAIL_DARK)
                                                    .strong(),
                                            )
                                            .fill(COLOR_BASE_WHITE),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let mut mods = Vec::new();
                                        if self.combo_ctrl {
                                            mods.push("Ctrl".to_string());
                                        }
                                        if self.combo_alt {
                                            mods.push("Alt".to_string());
                                        }
                                        if self.combo_shift {
                                            mods.push("Shift".to_string());
                                        }
                                        if self.combo_win {
                                            mods.push("Win".to_string());
                                        }
                                        let main_k = self.combo_main_key.trim().to_string();

                                        let new_binding = if self.combo_hold_mode == 2
                                            && !mods.is_empty()
                                            && !main_k.is_empty()
                                        {
                                            let lbl =
                                                format!("{} (Hold) + {}", mods.join("+"), main_k);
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
                            }
                            ActionEditorMode::Macro => {
                                ui.horizontal_wrapped(|ui| {
                                    if self.settings.macros.is_empty() {
                                        ui.label(
                                            egui::RichText::new("No macros defined yet.")
                                                .color(COLOR_TEXT_MUTED),
                                        );
                                    } else {
                                        egui::ComboBox::from_id_salt("bind_macro_select")
                                            .selected_text(&self.selected_macro_to_bind)
                                            .width(180.0)
                                            .show_ui(ui, |ui| {
                                                for m in &self.settings.macros {
                                                    ui.selectable_value(
                                                        &mut self.selected_macro_to_bind,
                                                        m.name.clone(),
                                                        &m.name,
                                                    );
                                                }
                                            });
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Assign Macro")
                                                        .color(COLOR_DETAIL_DARK)
                                                        .strong(),
                                                )
                                                .fill(COLOR_BASE_WHITE),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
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
                                    ui.add_space(10.0);
                                    if ui
                                        .button("Open Macro Studio")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.active_tab = NavTab::Macro;
                                    }
                                });
                            }
                            ActionEditorMode::System => {
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .button("Focus Mode (0.5x)")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.settings.bindings.insert(
                                            key.clone(),
                                            BindingConfig::CursorSpeed {
                                                mode: SpeedKind::Focus,
                                                multiplier: self.settings.cursor.focus_multiplier,
                                                label: Some(format!(
                                                    "Focus ({:.1}x)",
                                                    self.settings.cursor.focus_multiplier
                                                )),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                    if ui
                                        .button("Fast Cursor (2.0x)")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.settings.bindings.insert(
                                            key.clone(),
                                            BindingConfig::CursorSpeed {
                                                mode: SpeedKind::Fast,
                                                multiplier: self.settings.cursor.fast_multiplier,
                                                label: Some(format!(
                                                    "Fast ({:.1}x)",
                                                    self.settings.cursor.fast_multiplier
                                                )),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                    if ui
                                        .button("Toggle Overlay")
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.settings.bindings.insert(
                                            key.clone(),
                                            BindingConfig::ToggleOverlay {
                                                label: Some("Toggle Overlay".to_string()),
                                            },
                                        );
                                        self.apply_live_settings();
                                        self.load_target_into_editor();
                                    }
                                });
                            }
                        }
                    });
            });
    }

    fn render_macro_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new("MACRO STUDIO")
                .color(COLOR_BASE_WHITE)
                .strong()
                .size(16.0),
        );
        ui.add_space(8.0);

        let avail_w = ui.available_width();
        let two_cols = avail_w >= 640.0;
        let list_w = if two_cols {
            (avail_w * 0.28).clamp(180.0, 240.0)
        } else {
            avail_w
        };
        let editor_w = if two_cols {
            (avail_w - list_w - 12.0).max(260.0)
        } else {
            avail_w
        };

        let render_list = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(COLOR_PLUM_SURFACE)
                .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((list_w - 24.0).max(140.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Macro List")
                                    .color(COLOR_BASE_WHITE)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .button("+ New")
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    let n = app.settings.macros.len() + 1;
                                    app.settings.macros.push(MacroDefinition {
                                        name: format!("Macro_{}", n),
                                        ..Default::default()
                                    });
                                    app.selected_macro_idx = app.settings.macros.len() - 1;
                                    app.apply_live_settings();
                                }
                            });
                        });
                        ui.separator();

                        let mut delete_idx = None;
                        for (idx, m) in app.settings.macros.iter().enumerate() {
                            let active = idx == app.selected_macro_idx;
                            ui.horizontal(|ui| {
                                let resp = ui
                                    .selectable_label(
                                        active,
                                        egui::RichText::new(&m.name).color(if active {
                                            COLOR_DETAIL_DARK
                                        } else {
                                            COLOR_BASE_WHITE
                                        }),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if resp.clicked() {
                                    app.selected_macro_idx = idx;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if app.settings.macros.len() > 1
                                            && ui
                                                .small_button("Del")
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                        {
                                            delete_idx = Some(idx);
                                        }
                                    },
                                );
                            });
                        }
                        if let Some(idx) = delete_idx {
                            app.settings.macros.remove(idx);
                            app.selected_macro_idx = app
                                .selected_macro_idx
                                .min(app.settings.macros.len().saturating_sub(1));
                            app.apply_live_settings();
                        }
                    });
                });
        };

        let render_editor = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(COLOR_PLUM_SURFACE)
                .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((editor_w - 28.0).max(220.0));
                        if let Some(macro_def) = app.settings.macros.get_mut(app.selected_macro_idx) {
                            let mut changed = false;

                            ui.horizontal_wrapped(|ui| {
                                ui.label("Name:");
                                if ui.text_edit_singleline(&mut macro_def.name).changed() {
                                    changed = true;
                                }
                                ui.add_space(8.0);
                                if ui
                                    .checkbox(&mut macro_def.hold_to_loop, "Hold to Loop")
                                    .changed()
                                {
                                    changed = true;
                                }
                                ui.add_space(6.0);
                                ui.label("Loop:");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut macro_def.loop_count)
                                            .range(1..=99),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });

                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Key:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.new_macro_step_key)
                                        .desired_width(76.0),
                                );
                                if ui.button("+ Key Tap").clicked()
                                    && !app.new_macro_step_key.trim().is_empty()
                                {
                                    macro_def.steps.push(MacroStep::KeyTap {
                                        key: app.new_macro_step_key.trim().to_string(),
                                    });
                                    changed = true;
                                }
                                if ui.button("+ Key Down").clicked()
                                    && !app.new_macro_step_key.trim().is_empty()
                                {
                                    macro_def.steps.push(MacroStep::KeyDown {
                                        key: app.new_macro_step_key.trim().to_string(),
                                    });
                                    changed = true;
                                }
                                if ui.button("+ Key Up").clicked()
                                    && !app.new_macro_step_key.trim().is_empty()
                                {
                                    macro_def.steps.push(MacroStep::KeyUp {
                                        key: app.new_macro_step_key.trim().to_string(),
                                    });
                                    changed = true;
                                }
                                ui.add_space(6.0);
                                ui.add(
                                    egui::DragValue::new(&mut app.new_macro_step_delay)
                                        .range(1..=5000)
                                        .suffix(" ms"),
                                );
                                if ui.button("+ Delay").clicked() {
                                    macro_def.steps.push(MacroStep::DelayMs {
                                        ms: app.new_macro_step_delay,
                                    });
                                    changed = true;
                                }
                            });

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                egui::ComboBox::from_id_salt("macro_mouse_step")
                                    .selected_text(app.new_macro_step_mouse.default_label())
                                    .show_ui(ui, |ui| {
                                        for k in MouseButtonKind::ALL {
                                            ui.selectable_value(
                                                &mut app.new_macro_step_mouse,
                                                k,
                                                k.default_label(),
                                            );
                                        }
                                    });
                                if ui.button("+ Mouse Click").clicked() {
                                    macro_def.steps.push(MacroStep::MouseClick {
                                        button: app.new_macro_step_mouse,
                                    });
                                    changed = true;
                                }
                                if ui.button("Clear Steps").clicked() {
                                    macro_def.steps.clear();
                                    changed = true;
                                }
                            });

                            ui.separator();

                            if macro_def.steps.is_empty() {
                                ui.add_space(16.0);
                                ui.label(
                                    egui::RichText::new(
                                        "No steps configured yet. Add a key, mouse click, or delay above.",
                                    )
                                    .color(COLOR_TEXT_MUTED),
                                );
                            } else {
                                let mut remove_step = None;
                                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                    for (i, step) in macro_def.steps.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!("{:>2}.", i + 1))
                                                    .color(COLOR_TEXT_MUTED),
                                            );
                                            let desc = match step {
                                                MacroStep::KeyTap { key } => {
                                                    format!("Key Tap: {}", key)
                                                }
                                                MacroStep::KeyDown { key } => {
                                                    format!("Key Down: {}", key)
                                                }
                                                MacroStep::KeyUp { key } => {
                                                    format!("Key Up: {}", key)
                                                }
                                                MacroStep::MouseClick { button } => {
                                                    format!(
                                                        "Mouse Click: {}",
                                                        button.default_label()
                                                    )
                                                }
                                                MacroStep::DelayMs { ms } => {
                                                    format!("Delay: {} ms", ms)
                                                }
                                            };
                                            ui.label(desc);
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .small_button("X")
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .clicked()
                                                    {
                                                        remove_step = Some(i);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                });
                                if let Some(idx) = remove_step {
                                    macro_def.steps.remove(idx);
                                    changed = true;
                                }
                            }

                            if changed {
                                app.apply_live_settings();
                            }
                        }
                    });
                });
        };

        if two_cols {
            ui.horizontal(|ui| {
                render_list(self, ui);
                ui.add_space(12.0);
                render_editor(self, ui);
            });
        } else {
            render_list(self, ui);
            ui.add_space(10.0);
            render_editor(self, ui);
        }
    }

    fn render_overlay_tab(&mut self, ui: &mut egui::Ui, snapshot: &OverlayState) {
        let avail_w = ui.available_width();
        let two_cols = avail_w >= 660.0;
        let left_w = if two_cols {
            (avail_w * 0.56).max(300.0)
        } else {
            avail_w
        };
        let right_w = if two_cols {
            (avail_w - left_w - 12.0).max(220.0)
        } else {
            avail_w
        };

        let render_controls = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(COLOR_PLUM_SURFACE)
                .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((left_w - 28.0).max(220.0));
                        ui.label(
                            egui::RichText::new("HUD & CLICKABLE LINK POP-UP")
                                .color(COLOR_BASE_WHITE)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(6.0);

                        let hover_status = if snapshot.cursor_hovering_link {
                            ("Cursor Link Detection: LINK DETECTED (IDC_HAND)", COLOR_BASE_WHITE)
                        } else {
                            ("Cursor Link Detection: Normal Pointer", COLOR_TEXT_MUTED)
                        };
                        ui.label(
                            egui::RichText::new(hover_status.0)
                                .color(hover_status.1)
                                .size(12.0),
                        );
                        ui.add_space(8.0);

                        let mut changed = false;

                        let mut visible = snapshot.visible;
                        if ui.checkbox(&mut visible, "Show Main Controller HUD").changed() {
                            if let Ok(mut s) = app.overlay_state.write() {
                                s.visible = visible;
                                s.bump_revision();
                            }
                            app.settings.overlay.visible_on_start = visible;
                            changed = true;
                        }

                        if ui
                            .checkbox(
                                &mut app.settings.overlay.cursor_hover_prompt,
                                "Show Clickable Link Pop-up on Link Hover (IDC_HAND)",
                            )
                            .changed()
                        {
                            if let Ok(mut s) = app.overlay_state.write() {
                                s.hover_prompt_enabled = app.settings.overlay.cursor_hover_prompt;
                                s.bump_revision();
                            }
                            changed = true;
                        }

                        let mut drag_unlock = snapshot.overlay_drag_unlocked;
                        let esc_relock =
                            drag_unlock && ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if ui
                            .checkbox(
                                &mut drag_unlock,
                                "Unlock Overlays to Drag Directly on Desktop (Esc to Lock)",
                            )
                            .changed()
                            || esc_relock
                        {
                            if esc_relock {
                                drag_unlock = false;
                            }
                            if let Ok(mut s) = app.overlay_state.write() {
                                s.overlay_drag_unlocked = drag_unlock;
                                s.bump_revision();
                            }
                            if !drag_unlock {
                                changed = true;
                            }
                        }

                        ui.horizontal_wrapped(|ui| {
                            let mut preview_hover = app.demo_force_hover.load(Ordering::Relaxed);
                            if ui
                                .checkbox(&mut preview_hover, "Preview Link Pop-up")
                                .changed()
                            {
                                app.demo_force_hover.store(preview_hover, Ordering::Relaxed);
                            }

                            let mut preview_hold = snapshot.demo_hold_left_click;
                            if ui
                                .checkbox(&mut preview_hold, "Simulate Holding A")
                                .changed()
                            {
                                if let Ok(mut s) = app.overlay_state.write() {
                                    s.demo_hold_left_click = preview_hold;
                                    s.bump_revision();
                                }
                            }
                        });

                        ui.separator();
                        ui.label(
                            egui::RichText::new("MAIN HUD (LEFT / POSITION & SIZE)")
                                .color(COLOR_TEXT_MUTED)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(4.0);

                        changed |= ui
                            .add(
                                egui::Slider::new(&mut app.settings.overlay.hud_scale, 0.55..=1.50)
                                    .step_by(0.05)
                                    .suffix("x")
                                    .text("Main HUD Size"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.background_opacity,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Background Opacity"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.horizontal_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("HUD Horizontal (X)"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.vertical_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("HUD Vertical (Y)"),
                            )
                            .changed();

                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Bottom-Left").clicked() {
                                app.settings.overlay.horizontal_pos = 0.0;
                                app.settings.overlay.vertical_pos = 100.0;
                                changed = true;
                            }
                            if ui.small_button("Top-Left").clicked() {
                                app.settings.overlay.horizontal_pos = 0.0;
                                app.settings.overlay.vertical_pos = 0.0;
                                changed = true;
                            }
                            if ui.small_button("Top-Right").clicked() {
                                app.settings.overlay.horizontal_pos = 100.0;
                                app.settings.overlay.vertical_pos = 0.0;
                                changed = true;
                            }
                            if ui.small_button("Bottom-Right").clicked() {
                                app.settings.overlay.horizontal_pos = 100.0;
                                app.settings.overlay.vertical_pos = 100.0;
                                changed = true;
                            }
                        });

                        ui.separator();
                        ui.label(
                            egui::RichText::new("LINK POP-UP (POSITION, SIZE & HOLD RING)")
                                .color(COLOR_TEXT_MUTED)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(4.0);

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_scale,
                                    0.55..=1.60,
                                )
                                .step_by(0.05)
                                .suffix("x")
                                .text("Pop-up Size"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_background_opacity,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Pop-up Background Opacity"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_horizontal_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Pop-up Horizontal (X)"),
                            )
                            .changed();

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.overlay.hover_vertical_pos,
                                    0.0..=100.0,
                                )
                                .step_by(1.0)
                                .suffix("%")
                                .text("Pop-up Vertical (Y)"),
                            )
                            .changed();

                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Pop-up Bottom-Right").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 100.0;
                                app.settings.overlay.hover_vertical_pos = 100.0;
                                changed = true;
                            }
                            if ui.small_button("Pop-up Bottom-Left").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 0.0;
                                app.settings.overlay.hover_vertical_pos = 100.0;
                                changed = true;
                            }
                            if ui.small_button("Pop-up Top-Right").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 100.0;
                                app.settings.overlay.hover_vertical_pos = 0.0;
                                changed = true;
                            }
                            if ui.small_button("Pop-up Top-Left").clicked() {
                                app.settings.overlay.hover_horizontal_pos = 0.0;
                                app.settings.overlay.hover_vertical_pos = 0.0;
                                changed = true;
                            }
                        });

                        let mut hold_ms = app.settings.overlay.hold_ring_duration_ms as f32;
                        if ui
                            .add(
                                egui::Slider::new(&mut hold_ms, 300.0..=4000.0)
                                    .step_by(50.0)
                                    .suffix(" ms")
                                    .text("Hold Loading Duration"),
                            )
                            .changed()
                        {
                            app.settings.overlay.hold_ring_duration_ms = hold_ms.round() as u64;
                            changed = true;
                        }

                        if ui.small_button("Reset Pop-up Default (Transparent, Bottom-Right)").clicked() {
                            app.settings.overlay.hover_horizontal_pos = 100.0;
                            app.settings.overlay.hover_vertical_pos = 100.0;
                            app.settings.overlay.hover_scale = 0.80;
                            app.settings.overlay.hover_background_opacity = 0.0;
                            changed = true;
                        }

                        if changed {
                            app.apply_live_settings();
                        }
                    });
                });
        };

        let render_preview = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(COLOR_PLUM_SURFACE)
                .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((right_w - 28.0).max(190.0));
                        ui.label(
                            egui::RichText::new("DRAG POSITION CANVAS (MINI SCREEN)")
                                .color(COLOR_TEXT_MUTED)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(6.0);

                        let canvas_w = ui.available_width().max(180.0);
                        let canvas_h = (canvas_w * 0.56).clamp(130.0, 210.0);
                        let (canvas_rect, canvas_resp) = ui.allocate_exact_size(
                            Vec2::new(canvas_w, canvas_h),
                            egui::Sense::click_and_drag(),
                        );
                        let painter = ui.painter_at(canvas_rect);
                        painter.rect(
                            canvas_rect,
                            CornerRadius::same(6),
                            COLOR_PLUM_DEEP,
                            Stroke::new(1.0_f32, COLOR_PLUM_BORDER),
                            StrokeKind::Middle,
                        );

                        // Map real overlay sizes proportionally onto the 16:9 mini-screen
                        let [_, _, ww, wh] = crate::win_input::get_work_area();
                        let sx = canvas_rect.width() / ww.max(640) as f32;
                        let sy = canvas_rect.height() / wh.max(480) as f32;

                        let hud_real = OverlayRenderer::compute_hud_size(
                            &app.settings.overlay,
                            snapshot.combos.len(),
                        );
                        let hover_real = OverlayRenderer::compute_hover_size(&app.settings.overlay);

                        let hud_mini_sz = Vec2::new(
                            (hud_real.x * sx).clamp(24.0, canvas_rect.width() * 0.45),
                            (hud_real.y * sy).clamp(38.0, canvas_rect.height() * 0.85),
                        );
                        let hover_mini_sz = Vec2::new(
                            (hover_real.x * sx).clamp(28.0, canvas_rect.width() * 0.45),
                            (hover_real.y * sy).clamp(14.0, canvas_rect.height() * 0.30),
                        );

                        let pad = 6.0;
                        let hud_avail_w = (canvas_rect.width() - hud_mini_sz.x - pad * 2.0).max(1.0);
                        let hud_avail_h = (canvas_rect.height() - hud_mini_sz.y - pad * 2.0).max(1.0);
                        let hud_box = Rect::from_min_size(
                            Pos2::new(
                                canvas_rect.left()
                                    + pad
                                    + (app.settings.overlay.horizontal_pos / 100.0) * hud_avail_w,
                                canvas_rect.top()
                                    + pad
                                    + (app.settings.overlay.vertical_pos / 100.0) * hud_avail_h,
                            ),
                            hud_mini_sz,
                        );

                        let hov_avail_w =
                            (canvas_rect.width() - hover_mini_sz.x - pad * 2.0).max(1.0);
                        let hov_avail_h =
                            (canvas_rect.height() - hover_mini_sz.y - pad * 2.0).max(1.0);
                        let hover_box = Rect::from_min_size(
                            Pos2::new(
                                canvas_rect.left()
                                    + pad
                                    + (app.settings.overlay.hover_horizontal_pos / 100.0)
                                        * hov_avail_w,
                                canvas_rect.top()
                                    + pad
                                    + (app.settings.overlay.hover_vertical_pos / 100.0)
                                        * hov_avail_h,
                            ),
                            hover_mini_sz,
                        );

                        // Handle dragging HUD or Pop-up box inside mini-canvas
                        let drag_target_id = ui.id().with("mini_canvas_drag_target");
                        if canvas_resp.drag_started() {
                            if let Some(p) = canvas_resp.interact_pointer_pos() {
                                let target = if hover_box.expand(6.0).contains(p) {
                                    1u8
                                } else if hud_box.expand(6.0).contains(p) {
                                    2u8
                                } else {
                                    0u8
                                };
                                ui.data_mut(|d| d.insert_temp(drag_target_id, target));
                            }
                        }
                        if canvas_resp.dragged() {
                            let target =
                                ui.data(|d| d.get_temp::<u8>(drag_target_id)).unwrap_or(0);
                            if let Some(p) = canvas_resp.interact_pointer_pos() {
                                if target == 1 {
                                    let nx = ((p.x - hover_mini_sz.x * 0.5 - canvas_rect.left() - pad)
                                        / hov_avail_w)
                                        .clamp(0.0, 1.0)
                                        * 100.0;
                                    let ny = ((p.y - hover_mini_sz.y * 0.5 - canvas_rect.top() - pad)
                                        / hov_avail_h)
                                        .clamp(0.0, 1.0)
                                        * 100.0;
                                    app.settings.overlay.hover_horizontal_pos = nx.round();
                                    app.settings.overlay.hover_vertical_pos = ny.round();
                                    app.apply_live_settings();
                                } else if target == 2 {
                                    let nx = ((p.x - hud_mini_sz.x * 0.5 - canvas_rect.left() - pad)
                                        / hud_avail_w)
                                        .clamp(0.0, 1.0)
                                        * 100.0;
                                    let ny = ((p.y - hud_mini_sz.y * 0.5 - canvas_rect.top() - pad)
                                        / hud_avail_h)
                                        .clamp(0.0, 1.0)
                                        * 100.0;
                                    app.settings.overlay.horizontal_pos = nx.round();
                                    app.settings.overlay.vertical_pos = ny.round();
                                    app.apply_live_settings();
                                }
                            }
                        }

                        if canvas_resp.hovered() {
                            if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                                if hover_box.expand(6.0).contains(p)
                                    || hud_box.expand(6.0).contains(p)
                                {
                                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                                }
                            }
                        }

                        // Draw Main HUD mini block
                        painter.rect(
                            hud_box,
                            CornerRadius::same(4),
                            with_alpha(COLOR_PLUM_ELEVATED, 0.9),
                            Stroke::new(1.2_f32, COLOR_BASE_WHITE),
                            StrokeKind::Middle,
                        );
                        painter.text(
                            hud_box.center(),
                            Align2::CENTER_CENTER,
                            "HUD",
                            FontId::proportional(9.5),
                            COLOR_BASE_WHITE,
                        );

                        // Draw Link Pop-up mini block
                        painter.rect(
                            hover_box,
                            CornerRadius::same(4),
                            COLOR_BASE_WHITE,
                            Stroke::new(1.0_f32, COLOR_DETAIL_DARK),
                            StrokeKind::Middle,
                        );
                        painter.text(
                            hover_box.center(),
                            Align2::CENTER_CENTER,
                            "LINK",
                            FontId::proportional(8.5),
                            COLOR_DETAIL_DARK,
                        );

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("LIVE LINK POP-UP SCALE PREVIEW")
                                .color(COLOR_TEXT_MUTED)
                                .strong()
                                .size(11.5),
                        );
                        ui.add_space(6.0);

                        let (pv_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 74.0),
                            egui::Sense::hover(),
                        );
                        let pv_painter = ui.painter_at(pv_rect);
                        pv_painter.rect(
                            pv_rect,
                            CornerRadius::same(6),
                            COLOR_PLUM_DEEP,
                            Stroke::new(1.0_f32, COLOR_PLUM_BORDER),
                            StrokeKind::Middle,
                        );

                        let left_btn = snapshot
                            .hover_link_buttons
                            .left_click
                            .unwrap_or(XboxButton::A);
                        let (is_holding, hold_prog) = app.overlay_renderer.current_hover_progress();
                        let show_ring = is_holding && hold_prog > 0.005;
                        let s = app.settings.overlay.hover_scale.clamp(0.55, 1.60);
                        let pop_sz = Vec2::new(
                            (186.0 * s).min(pv_rect.width() - 16.0),
                            (44.0 * s).min(pv_rect.height() - 12.0),
                        );
                        let pop_rect = Rect::from_center_size(pv_rect.center(), pop_sz);
                        let pop_bg_pct = app.settings.overlay.hover_background_opacity.clamp(0.0, 100.0);
                        let pop_cr = CornerRadius::same((7.0 * s).round().clamp(4.0, 12.0) as u8);
                        if pop_bg_pct > 1.0 {
                            let t = pop_bg_pct / 100.0;
                            pv_painter.rect(
                                pop_rect,
                                pop_cr,
                                Color32::from_rgba_unmultiplied(
                                    COLOR_DETAIL_DARK.r(),
                                    COLOR_DETAIL_DARK.g(),
                                    COLOR_DETAIL_DARK.b(),
                                    (t * 255.0).round() as u8,
                                ),
                                Stroke::new(1.0_f32, with_alpha(COLOR_BASE_WHITE, 0.35 * t)),
                                StrokeKind::Middle,
                            );
                        } else if snapshot.overlay_drag_unlocked {
                            pv_painter.rect(
                                pop_rect,
                                pop_cr,
                                Color32::from_rgb(0x1D, 0x12, 0x20),
                                Stroke::new(1.5_f32, COLOR_ACCENT_AMBER),
                                StrokeKind::Middle,
                            );
                        }
                        let icon_sz = (24.0 * s).clamp(15.0, 34.0);
                        let icon_rect = Rect::from_min_size(
                            Pos2::new(
                                pop_rect.right() - 10.0 * s - icon_sz,
                                pop_rect.center().y - icon_sz * 0.5,
                            ),
                            Vec2::splat(icon_sz),
                        );
                        draw_condensed_text(
                            &pv_painter,
                            Pos2::new(icon_rect.left() - 9.0 * s, pop_rect.center().y),
                            Align2::RIGHT_CENTER,
                            if show_ring {
                                "HOLD (DRAG)"
                            } else {
                                "LEFT CLICK"
                            },
                            (14.5 * s).clamp(10.0, 22.0),
                            COLOR_BASE_WHITE,
                            1.0,
                        );
                        draw_xbox_button(
                            &pv_painter,
                            left_btn,
                            icon_rect,
                            &ButtonDrawParams {
                                press_anim: if show_ring { 1.0 } else { 0.0 },
                                hold_progress: hold_prog,
                                show_hold_ring: show_ring,
                                active_double_ring: !show_ring,
                                ..Default::default()
                            },
                        );
                    });
                });
        };

        if two_cols {
            ui.horizontal(|ui| {
                render_controls(self, ui);
                ui.add_space(12.0);
                render_preview(self, ui);
            });
        } else {
            render_controls(self, ui);
            ui.add_space(10.0);
            render_preview(self, ui);
        }
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui) {
        let avail_w = ui.available_width();
        let two_cols = avail_w >= 640.0;
        let col_w = if two_cols {
            ((avail_w - 12.0) * 0.5).max(240.0)
        } else {
            avail_w
        };

        let render_cursor_card = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(COLOR_PLUM_SURFACE)
                .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((col_w - 28.0).max(200.0));
                        ui.label(
                            egui::RichText::new("CURSOR & TRIGGERS")
                                .color(COLOR_BASE_WHITE)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(10.0);

                        let mut changed = false;
                        let mut sim = app.force_demo.load(Ordering::Relaxed);
                        if ui
                            .checkbox(&mut sim, "Force Simulation / Demo Mode")
                            .changed()
                        {
                            app.force_demo.store(sim, Ordering::Relaxed);
                        }
                        ui.add_space(8.0);

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.default_speed,
                                    200.0..=3000.0,
                                )
                                .text("Cursor Speed (px/s)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.focus_multiplier,
                                    0.1..=1.0,
                                )
                                .text("Focus Multiplier (RT)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.fast_multiplier,
                                    1.0..=4.0,
                                )
                                .text("Fast Multiplier (LT)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.left_stick_deadzone,
                                    0.02..=0.45,
                                )
                                .text("Left Stick Deadzone"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.response_curve,
                                    1.0..=3.0,
                                )
                                .text("Response Curve"),
                            )
                            .changed();

                        if changed {
                            app.apply_live_settings();
                        }
                    });
                });
        };

        let render_scroll_card = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(COLOR_PLUM_SURFACE)
                .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((col_w - 28.0).max(200.0));
                        ui.label(
                            egui::RichText::new("SCROLL & POLLING")
                                .color(COLOR_BASE_WHITE)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(10.0);

                        let mut changed = false;
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut app.settings.scroll.speed, 2.0..=50.0)
                                    .text("Right Stick Scroll Speed"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.scroll.right_stick_deadzone,
                                    0.02..=0.45,
                                )
                                .text("Right Stick Deadzone"),
                            )
                            .changed();
                        changed |= ui
                            .checkbox(&mut app.settings.scroll.invert_y, "Invert Vertical Scroll")
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut app.settings.scroll.invert_x,
                                "Invert Horizontal Scroll",
                            )
                            .changed();

                        if changed {
                            app.apply_live_settings();
                        }
                    });
                });
        };

        if two_cols {
            ui.horizontal(|ui| {
                render_cursor_card(self, ui);
                ui.add_space(12.0);
                render_scroll_card(self, ui);
            });
        } else {
            render_cursor_card(self, ui);
            ui.add_space(10.0);
            render_scroll_card(self, ui);
        }
    }

    fn render_footer_bar(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &OverlayState,
        corner: CornerRadius,
    ) {
        egui::Frame::NONE
            .fill(COLOR_PLUM_SURFACE)
            .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 0,
                sw: corner.sw,
                se: corner.se,
            })
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Bottom-right resize grip for easy window resizing
                    let (grip_rect, grip_resp) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::drag());
                    if grip_resp.hovered() || grip_resp.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
                    }
                    if grip_resp.dragged() {
                        ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(
                            egui::ResizeDirection::SouthEast,
                        ));
                    }
                    let grip_col = if grip_resp.hovered() {
                        COLOR_BASE_WHITE
                    } else {
                        COLOR_TEXT_MUTED
                    };
                    for off in [3.0, 7.0, 11.0] {
                        ui.painter().line_segment(
                            [
                                Pos2::new(grip_rect.right() - off, grip_rect.bottom() - 1.0),
                                Pos2::new(grip_rect.right() - 1.0, grip_rect.bottom() - off),
                            ],
                            Stroke::new(1.2_f32, grip_col),
                        );
                    }

                    ui.add_space(6.0);

                    let save_txt = if self.unsaved_changes {
                        "Save settings.json *"
                    } else {
                        "Save settings.json"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(save_txt)
                                    .color(COLOR_DETAIL_DARK)
                                    .strong(),
                            )
                            .fill(COLOR_BASE_WHITE),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.save_to_disk();
                    }

                    ui.add_space(6.0);

                    if ui
                        .button("Reset Defaults")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.settings = AppSettings::default();
                        self.apply_live_settings();
                        self.load_target_into_editor();
                        self.status_banner = Some((
                            "Reset to defaults (click Save to persist)".to_string(),
                            false,
                        ));
                    }

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Poll: {} Hz | HUD: ({:.0}%, {:.0}%) | Speed: {:.0} px/s",
                                self.settings.poll_rate_hz,
                                self.settings.overlay.horizontal_pos,
                                self.settings.overlay.vertical_pos,
                                snapshot.effective_cursor_speed
                            ))
                            .color(COLOR_TEXT_MUTED)
                            .size(11.5),
                        );

                        if let Some((msg, is_err)) = &self.status_banner {
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(msg)
                                    .color(if *is_err {
                                        COLOR_ACCENT_AMBER
                                    } else {
                                        COLOR_BASE_WHITE
                                    })
                                    .size(11.5),
                            );
                        }
                    });
                });
            });
    }
}

fn sample_cubic_bezier(
    p0: Pos2,
    p1: Pos2,
    p2: Pos2,
    p3: Pos2,
    segments: usize,
    out: &mut Vec<Pos2>,
) {
    let steps = segments.max(2);
    let start_idx = if out.is_empty() { 0 } else { 1 };
    for i in start_idx..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let tt = t * t;
        let uu = u * u;
        let uuu = uu * u;
        let ttt = tt * t;
        let x = uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x;
        let y = uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y;
        out.push(Pos2::new(x, y));
    }
}
