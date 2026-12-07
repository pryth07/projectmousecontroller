use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2, ViewportBuilder,
    ViewportId, WindowLevel,
};

use crate::button_renderer::{
    draw_dpad_cluster, draw_shadowed_text, draw_xbox_button, lerp_color_alpha, with_alpha,
    ButtonDrawParams, COLOR_BASE_WHITE, COLOR_OUTLINE_DARK, COLOR_PRESSED_GRAY, COLOR_TEXT_WHITE,
};
use crate::config::OverlaySettings;
use crate::overlay_state::{OverlayState, SharedOverlayState, XboxButton};
use crate::win_input;

/// Shared animation & rendering state for both the main HUD overlay and the near-cursor
/// clickable/link hover overlay. Used as secondary viewports from `MainApp` (or standalone).
pub struct OverlayRenderer {
    shared_state: SharedOverlayState,
    press_anims: HashMap<XboxButton, f32>,
    hud_fade_alpha: f32,
    hover_fade_alpha: f32,
    drag_hold_anim: f32,
    last_revision: u64,
    last_frame_time: Instant,
}

impl OverlayRenderer {
    pub fn new(shared_state: SharedOverlayState) -> Self {
        let initial_visible = shared_state.read().map(|s| s.visible).unwrap_or(true);
        let mut press_anims = HashMap::new();
        for btn in XboxButton::ALL {
            press_anims.insert(btn, 0.0);
        }

        Self {
            shared_state,
            press_anims,
            hud_fade_alpha: if initial_visible { 1.0 } else { 0.0 },
            hover_fade_alpha: 0.0,
            drag_hold_anim: 0.0,
            last_revision: 0,
            last_frame_time: Instant::now(),
        }
    }

    /// Advance animation state for this frame; returns `(snapshot, is_animating)`.
    fn step_animations(&mut self) -> Option<(OverlayState, bool)> {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_frame_time = now;

        let snapshot = self.shared_state.read().ok()?.clone();
        let mut is_animating = snapshot.revision != self.last_revision;
        self.last_revision = snapshot.revision;

        let target_hud = if snapshot.visible { 1.0 } else { 0.0 };
        let fade_speed = 9.0 * dt;
        if (self.hud_fade_alpha - target_hud).abs() > 0.002 {
            self.hud_fade_alpha += (target_hud - self.hud_fade_alpha) * fade_speed.min(1.0);
            is_animating = true;
        } else {
            self.hud_fade_alpha = target_hud;
        }

        let target_hover = if snapshot.cursor_hovering_link { 1.0 } else { 0.0 };
        let hover_speed = 14.0 * dt;
        if (self.hover_fade_alpha - target_hover).abs() > 0.002 {
            self.hover_fade_alpha += (target_hover - self.hover_fade_alpha) * hover_speed.min(1.0);
            is_animating = true;
        } else {
            self.hover_fade_alpha = target_hover;
        }

        let press_speed = 20.0 * dt;
        for btn in XboxButton::ALL {
            let btn_state = snapshot.button_state(btn);
            let target = if btn_state.is_pressed { 1.0 } else { 0.0 };
            let cur = self.press_anims.entry(btn).or_insert(0.0);
            if (*cur - target).abs() > 0.003 {
                *cur += (target - *cur) * press_speed.min(1.0);
                is_animating = true;
            } else {
                *cur = target;
            }
            if btn_state.show_hold_ring && btn_state.hold_progress > 0.0 {
                is_animating = true;
            }
        }

        // Smooth drag-hold progress when left-click button is held while hovering a link
        let left_btn_pressed = snapshot
            .hover_link_buttons
            .left_click
            .map(|b| snapshot.button_state(b).is_pressed)
            .unwrap_or(false);
        if snapshot.cursor_hovering_link && left_btn_pressed {
            self.drag_hold_anim = (self.drag_hold_anim + dt * 2.2).min(1.0);
            is_animating = true;
        } else if self.drag_hold_anim > 0.0 {
            self.drag_hold_anim = (self.drag_hold_anim - dt * 5.0).max(0.0);
            is_animating = true;
        }

        Some((snapshot, is_animating))
    }

    /// Compute `(x, y)` in logical points from `horizontal_pos (0..100)` and `vertical_pos (0..100)`.
    /// Default `(0, 100)` places the HUD at Bottom-Left (Kiri Bawah).
    pub fn compute_hud_position(settings: &OverlaySettings, pixels_per_point: f32) -> Pos2 {
        let ppp = pixels_per_point.max(1.0);
        let [wl, wt, ww, wh] = win_input::get_work_area();
        let left = wl as f32 / ppp;
        let top = wt as f32 / ppp;
        let work_w = ww as f32 / ppp;
        let work_h = wh as f32 / ppp;

        let margin = 16.0;
        let avail_w = (work_w - settings.width - margin * 2.0).max(0.0);
        let avail_h = (work_h - settings.height - margin * 2.0).max(0.0);

        let hx = (settings.horizontal_pos.clamp(0.0, 100.0) / 100.0) * avail_w;
        let vy = (settings.vertical_pos.clamp(0.0, 100.0) / 100.0) * avail_h;

        Pos2::new((left + margin + hx).round(), (top + margin + vy).round())
    }

    /// Compute near-cursor logical position for the Click / Drag hover prompt overlay.
    pub fn compute_cursor_prompt_position(
        cursor_px: [i32; 2],
        overlay_size: Vec2,
        pixels_per_point: f32,
    ) -> Pos2 {
        let ppp = pixels_per_point.max(1.0);
        let [wl, wt, ww, wh] = win_input::get_work_area();
        let left = wl as f32 / ppp;
        let top = wt as f32 / ppp;
        let right = left + ww as f32 / ppp;
        let bottom = top + wh as f32 / ppp;

        let cx = cursor_px[0] as f32 / ppp;
        let cy = cursor_px[1] as f32 / ppp;

        let mut x = cx + 22.0;
        let mut y = cy + 16.0;

        if x + overlay_size.x > right - 8.0 {
            x = (cx - overlay_size.x - 18.0).max(left + 8.0);
        }
        if y + overlay_size.y > bottom - 8.0 {
            y = (cy - overlay_size.y - 12.0).max(top + 8.0);
        }

        Pos2::new(x.round(), y.round())
    }

    /// Render the main HUD overlay and the near-cursor hover overlay as secondary transparent viewports.
    pub fn show_secondary_viewports(&mut self, ctx: &egui::Context, settings: &OverlaySettings) {
        let Some((snapshot, is_animating)) = self.step_animations() else {
            return;
        };

        let ppp = ctx.pixels_per_point();

        // 1. Main GTA-6 Style Controller HUD Overlay Viewport
        let hud_id = ViewportId::from_hash_of("xbox_hud_overlay_viewport");
        let hud_pos = Self::compute_hud_position(settings, ppp);
        let hud_visible = self.hud_fade_alpha > 0.01;
        let hud_builder = ViewportBuilder::default()
            .with_title("Xbox Controller HUD Overlay")
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_mouse_passthrough(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_visible(hud_visible)
            .with_position(hud_pos)
            .with_inner_size(Vec2::new(settings.width, settings.height));

        let hud_snapshot = snapshot.clone();
        let hud_press = self.press_anims.clone();
        let hud_alpha = self.hud_fade_alpha;
        let bg_opacity = settings.background_opacity;

        ctx.show_viewport_immediate(hud_id, hud_builder, move |vp_ctx, _class| {
            render_main_hud_panel(vp_ctx, &hud_snapshot, &hud_press, hud_alpha, bg_opacity);
        });

        // 2. Near-Cursor Clickable/Link-Select Overlay Viewport (two prompts: CLICK & DRAG)
        let hover_id = ViewportId::from_hash_of("xbox_cursor_hover_overlay_viewport");
        let hover_size = Vec2::new(260.0, 96.0);
        let hover_pos =
            Self::compute_cursor_prompt_position(snapshot.cursor_screen_pos, hover_size, ppp);
        let hover_visible = settings.cursor_hover_prompt && self.hover_fade_alpha > 0.01;

        let hover_builder = ViewportBuilder::default()
            .with_title("Cursor Link Prompt Overlay")
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_mouse_passthrough(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_visible(hover_visible)
            .with_position(hover_pos)
            .with_inner_size(hover_size);

        let hover_snapshot = snapshot;
        let hover_press = self.press_anims.clone();
        let hover_alpha = self.hover_fade_alpha;
        let drag_prog = self.drag_hold_anim;

        ctx.show_viewport_immediate(hover_id, hover_builder, move |vp_ctx, _class| {
            render_cursor_hover_panel(vp_ctx, &hover_snapshot, &hover_press, hover_alpha, drag_prog);
        });

        if is_animating {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
    }
}

/// Standalone `OverlayApp` wrapper for running the HUD overlay without the configuration window.
#[allow(dead_code)]
pub struct OverlayApp {
    renderer: OverlayRenderer,
    settings: OverlaySettings,
}

#[allow(dead_code)]
impl OverlayApp {
    pub fn new(shared_state: SharedOverlayState, settings: OverlaySettings) -> Self {
        Self {
            renderer: OverlayRenderer::new(shared_state),
            settings,
        }
    }

    pub fn native_options(settings: &OverlaySettings) -> eframe::NativeOptions {
        let pos = OverlayRenderer::compute_hud_position(settings, 1.0);
        let viewport = ViewportBuilder::default()
            .with_title("Xbox Mouse Controller HUD")
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_mouse_passthrough(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_position(pos)
            .with_inner_size(Vec2::new(settings.width, settings.height));

        eframe::NativeOptions {
            viewport,
            ..Default::default()
        }
    }
}

impl eframe::App for OverlayApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let Some((snapshot, is_animating)) = self.renderer.step_animations() else {
            return;
        };
        render_main_hud_panel(
            ctx,
            &snapshot,
            &self.renderer.press_anims,
            self.renderer.hud_fade_alpha,
            self.settings.background_opacity,
        );
        if is_animating {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
    }
}

/// Renders the GTA 6-style Controller HUD panel inside a transparent viewport.
fn render_main_hud_panel(
    ctx: &egui::Context,
    snapshot: &OverlayState,
    press_anims: &HashMap<XboxButton, f32>,
    fade_alpha: f32,
    background_opacity_pct: f32,
) {
    let bg_alpha = ((background_opacity_pct.clamp(0.0, 100.0) / 100.0) * 210.0 * fade_alpha).round() as u8;
    let panel_frame = if bg_alpha > 1 {
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(14, 15, 19, bg_alpha))
            .corner_radius(CornerRadius::same(8))
    } else {
        egui::Frame::NONE
    };

    egui::CentralPanel::default()
        .frame(panel_frame)
        .show(ctx, |ui| {
            if fade_alpha <= 0.01 {
                return;
            }

            let painter = ui.painter();
            let origin = ui.max_rect().min + Vec2::new(10.0, 8.0);
            let mut y = origin.y;
            let x = origin.x;

            y = draw_hud_header(painter, Pos2::new(x, y), snapshot, fade_alpha);
            y += 6.0;

            let ordered_buttons = [
                XboxButton::A,
                XboxButton::B,
                XboxButton::X,
                XboxButton::Y,
                XboxButton::LB,
                XboxButton::RB,
                XboxButton::LT,
                XboxButton::RT,
                XboxButton::LS,
                XboxButton::RS,
            ];

            let row_h = 30.0;
            let icon_slot_w = 38.0;

            for btn in ordered_buttons {
                let st = snapshot.button_state(btn);
                let press_anim = press_anims.get(&btn).copied().unwrap_or(0.0);
                let slot = Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, row_h));

                draw_xbox_button(
                    painter,
                    btn,
                    slot,
                    &ButtonDrawParams {
                        press_anim,
                        analog_value: st.analog_value,
                        hold_progress: st.hold_progress,
                        show_hold_ring: st.show_hold_ring,
                        global_alpha: fade_alpha,
                    },
                );

                let text_pos = Pos2::new(x + icon_slot_w + 9.0, slot.center().y);
                let base_label = if st.action_label.is_empty() {
                    btn.short_name().to_ascii_uppercase()
                } else {
                    st.action_label.to_ascii_uppercase()
                };
                let label = if matches!(btn, XboxButton::LT | XboxButton::RT) && st.analog_value > 0.02 {
                    format!("{} ({:.0}%)", base_label, st.analog_value * 100.0)
                } else {
                    base_label
                };

                draw_shadowed_text(
                    painter,
                    text_pos,
                    Align2::LEFT_CENTER,
                    &label,
                    FontId::proportional(13.0),
                    COLOR_TEXT_WHITE,
                    fade_alpha,
                );

                y += row_h + 2.0;
            }

            // D-Pad Cluster row
            {
                let dpad_slot = Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, 32.0));
                let arm_press = [
                    press_anims.get(&XboxButton::DPadUp).copied().unwrap_or(0.0),
                    press_anims.get(&XboxButton::DPadDown).copied().unwrap_or(0.0),
                    press_anims.get(&XboxButton::DPadLeft).copied().unwrap_or(0.0),
                    press_anims.get(&XboxButton::DPadRight).copied().unwrap_or(0.0),
                ];
                draw_dpad_cluster(
                    painter,
                    dpad_slot,
                    &snapshot.dpad,
                    arm_press,
                    snapshot.dpad.max_hold_progress(),
                    snapshot.dpad.any_show_hold_ring(),
                    fade_alpha,
                );

                let active_dir = active_dpad_dir_text(snapshot);
                let dpad_label = if let Some(dir) = active_dir {
                    format!("{} ({})", snapshot.dpad.cluster_label.to_ascii_uppercase(), dir)
                } else {
                    snapshot.dpad.cluster_label.to_ascii_uppercase()
                };

                draw_shadowed_text(
                    painter,
                    Pos2::new(x + icon_slot_w + 9.0, dpad_slot.center().y),
                    Align2::LEFT_CENTER,
                    &dpad_label,
                    FontId::proportional(13.0),
                    COLOR_TEXT_WHITE,
                    fade_alpha,
                );
                y += 34.0;
            }

            // Menu (Start) & View (Select)
            for btn in [XboxButton::Select, XboxButton::Start] {
                let st = snapshot.button_state(btn);
                let press_anim = press_anims.get(&btn).copied().unwrap_or(0.0);
                let slot = Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, row_h));

                draw_xbox_button(
                    painter,
                    btn,
                    slot,
                    &ButtonDrawParams {
                        press_anim,
                        analog_value: st.analog_value,
                        hold_progress: st.hold_progress,
                        show_hold_ring: st.show_hold_ring,
                        global_alpha: fade_alpha,
                    },
                );

                draw_shadowed_text(
                    painter,
                    Pos2::new(x + icon_slot_w + 9.0, slot.center().y),
                    Align2::LEFT_CENTER,
                    &st.action_label.to_ascii_uppercase(),
                    FontId::proportional(13.0),
                    COLOR_TEXT_WHITE,
                    fade_alpha,
                );

                y += row_h + 2.0;
            }

            // GTA 6 style thin horizontal divider above Combos section
            if !snapshot.combos.is_empty() {
                y += 4.0;
                let line_col = with_alpha(Color32::from_rgba_unmultiplied(252, 252, 252, 145), fade_alpha);
                painter.line_segment(
                    [Pos2::new(x, y), Pos2::new(x + 260.0, y)],
                    Stroke::new(1.0_f32, line_col),
                );
                y += 7.0;

                for combo in &snapshot.combos {
                    let combo_row_h = 24.0;
                    let mut cx = x;
                    for (i, &btn) in combo.buttons.iter().enumerate() {
                        if i > 0 {
                            draw_shadowed_text(
                                painter,
                                Pos2::new(cx + 4.0, y + combo_row_h * 0.5),
                                Align2::CENTER_CENTER,
                                "+",
                                FontId::proportional(11.0),
                                COLOR_TEXT_WHITE,
                                fade_alpha,
                            );
                            cx += 10.0;
                        }
                        let mini_w = match btn {
                            XboxButton::LB | XboxButton::RB | XboxButton::LT | XboxButton::RT => 25.0,
                            _ => 21.0,
                        };
                        let mini_slot = Rect::from_min_size(
                            Pos2::new(cx, y + 1.0),
                            Vec2::new(mini_w, combo_row_h - 2.0),
                        );
                        let p_anim = if combo.is_active {
                            1.0
                        } else {
                            press_anims.get(&btn).copied().unwrap_or(0.0) * 0.5
                        };
                        draw_mini_combo_badge(painter, btn, mini_slot, p_anim, fade_alpha);
                        cx += mini_w + 2.0;
                    }

                    draw_shadowed_text(
                        painter,
                        Pos2::new(cx + 8.0, y + combo_row_h * 0.5),
                        Align2::LEFT_CENTER,
                        &combo.action_label.to_ascii_uppercase(),
                        FontId::proportional(12.0),
                        COLOR_TEXT_WHITE,
                        fade_alpha,
                    );

                    y += combo_row_h + 2.0;
                }
            }
        });
}

/// Renders the TWO near-cursor GTA 6 prompt overlays (`CLICK` and `DRAG`) when hovering
/// a clickable / link-select element (`IDC_HAND`).
fn render_cursor_hover_panel(
    ctx: &egui::Context,
    snapshot: &OverlayState,
    press_anims: &HashMap<XboxButton, f32>,
    fade_alpha: f32,
    drag_hold_progress: f32,
) {
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            if fade_alpha <= 0.01 {
                return;
            }

            let painter = ui.painter();
            let origin = ui.max_rect().min + Vec2::new(6.0, 6.0);

            // Overlay 1: CLICK prompt (Left = A, Middle = LS, Right = RB OR RS [only one])
            let click_box = Rect::from_min_size(origin, Vec2::new(244.0, 40.0));
            let bg_col = Color32::from_rgba_unmultiplied(16, 17, 21, (185.0 * fade_alpha).round() as u8);
            let border_col = Color32::from_rgba_unmultiplied(252, 252, 252, (90.0 * fade_alpha).round() as u8);

            painter.rect_filled(click_box, CornerRadius::same(7), bg_col);
            painter.rect_stroke(
                click_box,
                CornerRadius::same(7),
                Stroke::new(1.0_f32, border_col),
                egui::StrokeKind::Middle,
            );

            draw_shadowed_text(
                painter,
                Pos2::new(click_box.left() + 8.0, click_box.center().y),
                Align2::LEFT_CENTER,
                "CLICK",
                FontId::proportional(12.5),
                COLOR_TEXT_WHITE,
                fade_alpha,
            );

            let mut cx = click_box.left() + 56.0;
            let link_items: [(Option<XboxButton>, &str); 3] = [
                (snapshot.hover_link_buttons.left_click, "L"),
                (snapshot.hover_link_buttons.middle_click, "M"),
                (snapshot.hover_link_buttons.right_click, "R"),
            ];

            for (btn_opt, tag) in link_items {
                if let Some(btn) = btn_opt {
                    let slot = Rect::from_min_size(
                        Pos2::new(cx, click_box.top() + 5.0),
                        Vec2::new(30.0, 30.0),
                    );
                    let press_anim = press_anims.get(&btn).copied().unwrap_or(0.0);
                    draw_xbox_button(
                        painter,
                        btn,
                        slot,
                        &ButtonDrawParams {
                            press_anim,
                            analog_value: if press_anim > 0.1 { 1.0 } else { 0.0 },
                            hold_progress: 0.0,
                            show_hold_ring: false,
                            global_alpha: fade_alpha,
                        },
                    );
                    draw_shadowed_text(
                        painter,
                        Pos2::new(slot.right() + 2.0, slot.center().y),
                        Align2::LEFT_CENTER,
                        tag,
                        FontId::proportional(11.5),
                        COLOR_TEXT_WHITE,
                        fade_alpha,
                    );
                    cx += 56.0;
                }
            }

            // Overlay 2: DRAG prompt (Hold Left Click button -> GTA 6 circular hold progress ring)
            let drag_box = Rect::from_min_size(
                Pos2::new(origin.x, click_box.bottom() + 6.0),
                Vec2::new(172.0, 38.0),
            );
            painter.rect_filled(drag_box, CornerRadius::same(7), bg_col);
            painter.rect_stroke(
                drag_box,
                CornerRadius::same(7),
                Stroke::new(1.0_f32, border_col),
                egui::StrokeKind::Middle,
            );

            if let Some(drag_btn) = snapshot.hover_link_buttons.left_click {
                let slot = Rect::from_min_size(
                    Pos2::new(drag_box.left() + 8.0, drag_box.top() + 4.0),
                    Vec2::new(30.0, 30.0),
                );
                let press_anim = press_anims.get(&drag_btn).copied().unwrap_or(0.0);
                draw_xbox_button(
                    painter,
                    drag_btn,
                    slot,
                    &ButtonDrawParams {
                        press_anim,
                        analog_value: if press_anim > 0.1 { 1.0 } else { 0.0 },
                        hold_progress: drag_hold_progress,
                        show_hold_ring: true,
                        global_alpha: fade_alpha,
                    },
                );
            }

            draw_shadowed_text(
                painter,
                Pos2::new(drag_box.left() + 46.0, drag_box.center().y),
                Align2::LEFT_CENTER,
                "DRAG (HOLD)",
                FontId::proportional(12.5),
                COLOR_TEXT_WHITE,
                fade_alpha,
            );
        });
}

fn draw_hud_header(
    painter: &egui::Painter,
    origin: Pos2,
    state: &OverlayState,
    alpha: f32,
) -> f32 {
    let mut y = origin.y;

    let dot_center = Pos2::new(origin.x + 8.0, y + 9.0);
    let dot_fill = if state.controller_connected {
        if state.is_simulation {
            Color32::from_rgb(0xFC, 0xD3, 0x4D)
        } else {
            Color32::from_rgb(0x4A, 0xDE, 0x80)
        }
    } else {
        COLOR_PRESSED_GRAY
    };
    painter.circle(
        dot_center,
        4.2,
        with_alpha(dot_fill, alpha),
        Stroke::new(1.5_f32, with_alpha(COLOR_OUTLINE_DARK, alpha)),
    );

    let mode_tag = if !state.controller_connected {
        "OFFLINE"
    } else if state.is_simulation {
        "DEMO"
    } else {
        "LIVE"
    };

    let title = format!(
        "{}  •  {} ({:.0} PX/S)",
        mode_tag,
        state.speed_mode.label(),
        state.effective_cursor_speed
    );
    draw_shadowed_text(
        painter,
        Pos2::new(origin.x + 17.0, y + 9.0),
        Align2::LEFT_CENTER,
        &title,
        FontId::proportional(11.0),
        COLOR_TEXT_WHITE,
        alpha,
    );
    y += 20.0;

    let ls_center = Pos2::new(origin.x + 14.0, y + 13.0);
    draw_stick_mini_widget(painter, ls_center, state.left_stick, alpha);
    draw_shadowed_text(
        painter,
        Pos2::new(origin.x + 31.0, y + 13.0),
        Align2::LEFT_CENTER,
        "CURSOR",
        FontId::proportional(11.0),
        COLOR_TEXT_WHITE,
        alpha,
    );

    let rs_center = Pos2::new(origin.x + 122.0, y + 13.0);
    draw_stick_mini_widget(painter, rs_center, state.right_stick, alpha);
    draw_shadowed_text(
        painter,
        Pos2::new(origin.x + 139.0, y + 13.0),
        Align2::LEFT_CENTER,
        "SCROLL",
        FontId::proportional(11.0),
        COLOR_TEXT_WHITE,
        alpha,
    );

    y += 27.0;
    y
}

fn draw_stick_mini_widget(painter: &egui::Painter, center: Pos2, axis: [f32; 2], alpha: f32) {
    let r = 10.0;
    let mag = (axis[0] * axis[0] + axis[1] * axis[1]).sqrt().clamp(0.0, 1.0);
    let ring_fill = lerp_color_alpha(COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, mag * 0.45, alpha);
    let outline = with_alpha(COLOR_OUTLINE_DARK, alpha);
    painter.circle(center, r, ring_fill, Stroke::new(1.5_f32, outline));

    let offset = Vec2::new(axis[0], -axis[1]) * (r - 3.8);
    painter.circle_filled(center + offset, 2.9, outline);
}

fn draw_mini_combo_badge(
    painter: &egui::Painter,
    button: XboxButton,
    rect: Rect,
    press_anim: f32,
    alpha: f32,
) {
    let scale = 1.0 - 0.08 * press_anim.clamp(0.0, 1.0);
    let fill = lerp_color_alpha(COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, press_anim, alpha);
    let outline = Stroke::new(1.3_f32, with_alpha(COLOR_OUTLINE_DARK, alpha));
    let sym = with_alpha(COLOR_OUTLINE_DARK, alpha);

    let scaled = Rect::from_center_size(rect.center(), rect.size() * scale);
    match button {
        XboxButton::LB | XboxButton::RB | XboxButton::LT | XboxButton::RT => {
            painter.rect(scaled, CornerRadius::same(4), fill, outline, egui::StrokeKind::Middle);
        }
        _ => {
            let r = (scaled.width().min(scaled.height()) * 0.46).max(6.0);
            painter.circle(scaled.center(), r, fill, outline);
        }
    }

    let lbl = match button {
        XboxButton::Select => "VW",
        XboxButton::Start => "MN",
        other => other.short_name(),
    };
    painter.text(
        scaled.center(),
        Align2::CENTER_CENTER,
        lbl,
        FontId::proportional(9.2 * scale),
        sym,
    );
}

fn active_dpad_dir_text(state: &OverlayState) -> Option<&'static str> {
    if state.dpad.up.is_pressed {
        Some("UP")
    } else if state.dpad.down.is_pressed {
        Some("DOWN")
    } else if state.dpad.left.is_pressed {
        Some("LEFT")
    } else if state.dpad.right.is_pressed {
        Some("RIGHT")
    } else {
        None
    }
}
