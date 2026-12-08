use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
};

use crate::button_renderer::{
    configure_gta6_fonts, draw_condensed_text, draw_dpad_cluster_styled, draw_xbox_button,
    lerp_color_alpha, with_alpha, ButtonDrawParams, COLOR_ACCENT_AMBER, COLOR_BASE_WHITE,
    COLOR_DETAIL_DARK, COLOR_PLUM_BORDER, COLOR_PLUM_SURFACE, COLOR_PRESSED_GRAY,
    COLOR_TEXT_MUTED, COLOR_TEXT_WHITE,
};
use crate::config::OverlaySettings;
use crate::controller::SharedSettings;
use crate::overlay_state::{OverlayState, SharedOverlayState, XboxButton};
use crate::win_input;

pub const HUD_WINDOW_TITLE: &str = "Xbox Controller HUD Overlay";
pub const HOVER_WINDOW_TITLE: &str = "Cursor Link Prompt Overlay";

struct HudAnimState {
    press_anims: HashMap<XboxButton, f32>,
    last_revision: u64,
    last_frame_time: Instant,
    was_visible: Option<bool>,
    was_drag_unlocked: Option<bool>,
    last_size: Vec2,
    last_pos: Pos2,
}

impl HudAnimState {
    fn new() -> Self {
        let mut press_anims = HashMap::new();
        for btn in XboxButton::ALL {
            press_anims.insert(btn, 0.0);
        }
        Self {
            press_anims,
            last_revision: 0,
            last_frame_time: Instant::now(),
            was_visible: None,
            was_drag_unlocked: None,
            last_size: Vec2::ZERO,
            last_pos: Pos2::new(-9999.0, -9999.0),
        }
    }

    fn step(&mut self, shared_state: &SharedOverlayState) -> Option<(OverlayState, bool)> {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_frame_time = now;

        let snapshot = shared_state.read().ok()?.clone();
        let mut is_animating = snapshot.revision != self.last_revision;
        self.last_revision = snapshot.revision;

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
            if btn_state.show_hold_ring && btn_state.hold_progress > 0.0 && btn_state.hold_progress < 1.0 {
                is_animating = true;
            }
        }

        Some((snapshot, is_animating))
    }
}

struct HoverAnimState {
    press_anims: HashMap<XboxButton, f32>,
    hold_started_at: Option<Instant>,
    hold_progress: f32,
    is_holding: bool,
    last_revision: u64,
    last_frame_time: Instant,
    was_visible: Option<bool>,
    was_drag_unlocked: Option<bool>,
    last_size: Vec2,
    last_pos: Pos2,
}

impl HoverAnimState {
    fn new() -> Self {
        let mut press_anims = HashMap::new();
        for btn in XboxButton::ALL {
            press_anims.insert(btn, 0.0);
        }
        Self {
            press_anims,
            hold_started_at: None,
            hold_progress: 0.0,
            is_holding: false,
            last_revision: 0,
            last_frame_time: Instant::now(),
            was_visible: None,
            was_drag_unlocked: None,
            last_size: Vec2::ZERO,
            last_pos: Pos2::new(-9999.0, -9999.0),
        }
    }

    fn step(
        &mut self,
        shared_state: &SharedOverlayState,
        hover_enabled: bool,
        hold_duration_ms: u64,
    ) -> Option<(OverlayState, bool, bool)> {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_frame_time = now;

        let snapshot = shared_state.read().ok()?.clone();
        let mut is_animating = snapshot.revision != self.last_revision;
        self.last_revision = snapshot.revision;

        let visible_now = (hover_enabled && snapshot.cursor_hovering_link) || snapshot.overlay_drag_unlocked;

        let left_btn = snapshot
            .hover_link_buttons
            .left_click
            .unwrap_or(XboxButton::A);
        let left_st = snapshot.button_state(left_btn);
        let left_btn_pressed = visible_now && (left_st.is_pressed || snapshot.demo_hold_left_click);

        let target_press = if left_btn_pressed { 1.0 } else { 0.0 };
        let cur = self.press_anims.entry(left_btn).or_insert(0.0);
        if (*cur - target_press).abs() > 0.003 {
            *cur += (target_press - *cur) * (20.0 * dt).min(1.0);
            is_animating = true;
        } else {
            *cur = target_press;
        }

        // Clockwise loading-progress hold ring: fills 0 -> 100% over hold_duration_ms after 120ms grace,
        // stays full once completed while held, and vanishes immediately on cancel/release.
        if left_btn_pressed {
            let started = *self.hold_started_at.get_or_insert(now);
            let elapsed_ms = now.duration_since(started).as_secs_f32() * 1000.0;
            let grace_ms = if snapshot.demo_hold_left_click { 0.0 } else { 120.0 };
            if elapsed_ms > grace_ms {
                let dur = (hold_duration_ms.max(200)) as f32;
                self.hold_progress = ((elapsed_ms - grace_ms) / dur).clamp(0.0, 1.0);
                self.is_holding = true;
                if self.hold_progress < 1.0 {
                    is_animating = true;
                }
            } else {
                self.hold_progress = 0.0;
                self.is_holding = false;
                is_animating = true;
            }
        } else {
            if self.hold_started_at.is_some() || self.hold_progress > 0.0 {
                is_animating = true;
            }
            self.hold_started_at = None;
            self.hold_progress = 0.0;
            self.is_holding = false;
        }

        Some((snapshot, visible_now, is_animating))
    }
}

/// Shared animation & rendering coordinator for both the Main HUD overlay and the
/// customizable clickable-link prompt viewport.
#[derive(Clone)]
pub struct OverlayRenderer {
    shared_state: SharedOverlayState,
    shared_settings: Option<SharedSettings>,
    hud_anim: Arc<Mutex<HudAnimState>>,
    hover_anim: Arc<Mutex<HoverAnimState>>,
}

impl OverlayRenderer {
    pub fn new(shared_state: SharedOverlayState) -> Self {
        Self {
            shared_state,
            shared_settings: None,
            hud_anim: Arc::new(Mutex::new(HudAnimState::new())),
            hover_anim: Arc::new(Mutex::new(HoverAnimState::new())),
        }
    }

    pub fn with_shared_settings(mut self, shared_settings: SharedSettings) -> Self {
        self.shared_settings = Some(shared_settings);
        self
    }

    pub fn current_hover_progress(&self) -> (bool, f32) {
        self.hover_anim
            .lock()
            .map(|h| (h.is_holding, h.hold_progress))
            .unwrap_or((false, 0.0))
    }

    /// Computes scaled logical size of the Main HUD overlay from `hud_scale` & combo count.
    pub fn compute_hud_size(settings: &OverlaySettings, combo_count: usize) -> Vec2 {
        let s = settings.hud_scale.clamp(0.55, 1.50);
        let base_h = 468.0 + if combo_count > 0 {
            16.0 + combo_count as f32 * 24.0
        } else {
            0.0
        };
        Vec2::new((260.0 * s).round(), (base_h * s).round())
    }

    /// Computes scaled logical size of the clickable-link pop-up from `hover_scale`.
    pub fn compute_hover_size(settings: &OverlaySettings) -> Vec2 {
        let s = settings.hover_scale.clamp(0.55, 1.60);
        Vec2::new((186.0 * s).round(), (44.0 * s).round())
    }

    /// Maps `(horizontal_pos 0..100, vertical_pos 0..100)` into logical coordinates within the work area.
    pub fn compute_overlay_position(
        horizontal_pct: f32,
        vertical_pct: f32,
        overlay_size: Vec2,
        pixels_per_point: f32,
    ) -> Pos2 {
        let ppp = pixels_per_point.max(1.0);
        let [wl, wt, ww, wh] = win_input::get_work_area();
        let left = wl as f32 / ppp;
        let top = wt as f32 / ppp;
        let work_w = ww as f32 / ppp;
        let work_h = wh as f32 / ppp;

        let margin = 16.0;
        let avail_w = (work_w - overlay_size.x - margin * 2.0).max(0.0);
        let avail_h = (work_h - overlay_size.y - margin * 2.0).max(0.0);

        let hx = (horizontal_pct.clamp(0.0, 100.0) / 100.0) * avail_w;
        let vy = (vertical_pct.clamp(0.0, 100.0) / 100.0) * avail_h;

        Pos2::new((left + margin + hx).round(), (top + margin + vy).round())
    }

    /// Converts an overlay window's current screen rect back into `(horizontal_pct, vertical_pct)`.
    fn sync_dragged_position_to_settings(
        title: &str,
        overlay_size: Vec2,
        pixels_per_point: f32,
        shared_settings: &Option<SharedSettings>,
        is_hud: bool,
    ) {
        let Some(shared) = shared_settings else {
            return;
        };
        let Some([wx, wy, _, _]) = win_input::get_window_rect_px(title) else {
            return;
        };
        let ppp = pixels_per_point.max(1.0);
        let [wl, wt, ww, wh] = win_input::get_work_area();
        let left = wl as f32 / ppp;
        let top = wt as f32 / ppp;
        let work_w = ww as f32 / ppp;
        let work_h = wh as f32 / ppp;

        let margin = 16.0;
        let avail_w = (work_w - overlay_size.x - margin * 2.0).max(1.0);
        let avail_h = (work_h - overlay_size.y - margin * 2.0).max(1.0);

        let lx = wx as f32 / ppp;
        let ly = wy as f32 / ppp;
        let hpct = (((lx - left - margin) / avail_w) * 100.0).clamp(0.0, 100.0).round();
        let vpct = (((ly - top - margin) / avail_h) * 100.0).clamp(0.0, 100.0).round();

        if let Ok(mut guard) = shared.write() {
            if is_hud {
                guard.overlay.horizontal_pos = hpct;
                guard.overlay.vertical_pos = vpct;
            } else {
                guard.overlay.hover_horizontal_pos = hpct;
                guard.overlay.hover_vertical_pos = vpct;
            }
        }
    }

    fn show_cursor_hover_viewport_deferred(
        &self,
        ctx: &egui::Context,
        fallback_settings: &OverlaySettings,
    ) {
        let ppp = ctx.pixels_per_point();
        let hover_id = ViewportId::from_hash_of("xbox_cursor_hover_overlay_viewport");
        let hover_size = Self::compute_hover_size(fallback_settings);
        let hover_pos = Self::compute_overlay_position(
            fallback_settings.hover_horizontal_pos,
            fallback_settings.hover_vertical_pos,
            hover_size,
            ppp,
        );

        let (hover_should_show, drag_unlocked_now) = self
            .shared_state
            .read()
            .map(|s| {
                (
                    (fallback_settings.cursor_hover_prompt && s.cursor_hovering_link)
                        || s.overlay_drag_unlocked,
                    s.overlay_drag_unlocked,
                )
            })
            .unwrap_or((false, false));

        let hover_builder = ViewportBuilder::default()
            .with_title(HOVER_WINDOW_TITLE)
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_mouse_passthrough(!drag_unlocked_now)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_visible(hover_should_show)
            .with_position(hover_pos)
            .with_inner_size(hover_size);

        let shared_state = Arc::clone(&self.shared_state);
        let shared_settings = self.shared_settings.clone();
        let hover_anim = Arc::clone(&self.hover_anim);
        let fallback_cfg = fallback_settings.clone();

        ctx.show_viewport_deferred(hover_id, hover_builder, move |vp_ctx, _class| {
            configure_gta6_fonts(vp_ctx);
            let cfg = shared_settings
                .as_ref()
                .and_then(|s| s.read().ok().map(|g| g.overlay.clone()))
                .unwrap_or_else(|| fallback_cfg.clone());

            let Ok(mut anim) = hover_anim.lock() else {
                vp_ctx.request_repaint_after(Duration::from_millis(25));
                return;
            };
            let Some((snapshot, should_show, is_animating)) =
                anim.step(&shared_state, cfg.cursor_hover_prompt, cfg.hold_ring_duration_ms)
            else {
                vp_ctx.request_repaint_after(Duration::from_millis(25));
                return;
            };

            let ppp = vp_ctx.pixels_per_point();
            let desired_size = Self::compute_hover_size(&cfg);
            let desired_pos = Self::compute_overlay_position(
                cfg.hover_horizontal_pos,
                cfg.hover_vertical_pos,
                desired_size,
                ppp,
            );
            let drag_unlocked = snapshot.overlay_drag_unlocked;

            let vis_changed = anim.was_visible != Some(should_show);
            let drag_changed = anim.was_drag_unlocked != Some(drag_unlocked);
            let size_changed = (anim.last_size - desired_size).length_sq() > 0.25;
            let pos_changed = (anim.last_pos - desired_pos).length_sq() > 0.25;

            anim.was_visible = Some(should_show);
            anim.was_drag_unlocked = Some(drag_unlocked);
            anim.last_size = desired_size;
            anim.last_pos = desired_pos;

            let hold_prog = anim.hold_progress;
            let is_holding = anim.is_holding;
            let press = anim.press_anims.clone();
            drop(anim);

            if vis_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::Visible(should_show));
            }
            if drag_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(!drag_unlocked));
            }
            if size_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::InnerSize(desired_size));
            }
            if !drag_unlocked && (pos_changed || vis_changed) {
                vp_ctx.send_viewport_cmd(ViewportCommand::OuterPosition(desired_pos));
            }

            if vis_changed || drag_changed || drag_unlocked {
                win_input::sync_overlay_window_win32(HOVER_WINDOW_TITLE, should_show, !drag_unlocked);
            }

            if drag_unlocked && vp_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                if let Ok(mut st) = shared_state.write() {
                    st.overlay_drag_unlocked = false;
                    st.bump_revision();
                }
            }

            if should_show {
                let moved = render_cursor_hover_panel(
                    vp_ctx,
                    &snapshot,
                    &press,
                    cfg.hover_scale,
                    cfg.hover_background_opacity,
                    is_holding,
                    hold_prog,
                    drag_unlocked,
                );
                if drag_unlocked && moved {
                    Self::sync_dragged_position_to_settings(
                        HOVER_WINDOW_TITLE,
                        desired_size,
                        ppp,
                        &shared_settings,
                        false,
                    );
                }
            }

            if is_animating || drag_unlocked {
                vp_ctx.request_repaint();
            } else if should_show {
                vp_ctx.request_repaint_after(Duration::from_millis(25));
            }
        });

        if hover_should_show {
            ctx.request_repaint_of(hover_id);
        }
    }

    /// Launch/update both autonomous deferred viewports (Main HUD + Link Pop-up).
    pub fn show_secondary_viewports(&mut self, ctx: &egui::Context, settings: &OverlaySettings) {
        let ppp = ctx.pixels_per_point();
        let combo_count = self
            .shared_state
            .read()
            .map(|s| s.combos.len())
            .unwrap_or(0);

        let hud_id = ViewportId::from_hash_of("xbox_hud_overlay_viewport");
        let hud_size = Self::compute_hud_size(settings, combo_count);
        let hud_pos = Self::compute_overlay_position(
            settings.horizontal_pos,
            settings.vertical_pos,
            hud_size,
            ppp,
        );
        let (initial_visible, drag_unlocked_now) = self
            .shared_state
            .read()
            .map(|s| (s.visible, s.overlay_drag_unlocked))
            .unwrap_or((settings.visible_on_start, false));

        let hud_builder = ViewportBuilder::default()
            .with_title(HUD_WINDOW_TITLE)
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_mouse_passthrough(!drag_unlocked_now)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_visible(initial_visible)
            .with_position(hud_pos)
            .with_inner_size(hud_size);

        let shared_state = Arc::clone(&self.shared_state);
        let shared_settings = self.shared_settings.clone();
        let hud_anim = Arc::clone(&self.hud_anim);
        let fallback_cfg = settings.clone();

        ctx.show_viewport_deferred(hud_id, hud_builder, move |vp_ctx, _class| {
            configure_gta6_fonts(vp_ctx);
            let cfg = shared_settings
                .as_ref()
                .and_then(|s| s.read().ok().map(|g| g.overlay.clone()))
                .unwrap_or_else(|| fallback_cfg.clone());

            let Ok(mut anim) = hud_anim.lock() else {
                vp_ctx.request_repaint_after(Duration::from_millis(25));
                return;
            };
            let Some((snapshot, is_animating)) = anim.step(&shared_state) else {
                vp_ctx.request_repaint_after(Duration::from_millis(25));
                return;
            };

            let should_show = snapshot.visible;
            let drag_unlocked = snapshot.overlay_drag_unlocked;
            let ppp = vp_ctx.pixels_per_point();
            let desired_size = Self::compute_hud_size(&cfg, snapshot.combos.len());
            let desired_pos = Self::compute_overlay_position(
                cfg.horizontal_pos,
                cfg.vertical_pos,
                desired_size,
                ppp,
            );

            let vis_changed = anim.was_visible != Some(should_show);
            let drag_changed = anim.was_drag_unlocked != Some(drag_unlocked);
            let size_changed = (anim.last_size - desired_size).length_sq() > 0.25;
            let pos_changed = (anim.last_pos - desired_pos).length_sq() > 0.25;

            anim.was_visible = Some(should_show);
            anim.was_drag_unlocked = Some(drag_unlocked);
            anim.last_size = desired_size;
            anim.last_pos = desired_pos;

            let press = anim.press_anims.clone();
            drop(anim);

            if vis_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::Visible(should_show));
            }
            if drag_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(!drag_unlocked));
            }
            if size_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::InnerSize(desired_size));
            }
            if !drag_unlocked && (pos_changed || vis_changed) {
                vp_ctx.send_viewport_cmd(ViewportCommand::OuterPosition(desired_pos));
            }

            if vis_changed || drag_changed || drag_unlocked {
                win_input::sync_overlay_window_win32(HUD_WINDOW_TITLE, should_show, !drag_unlocked);
            }

            if drag_unlocked && vp_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                if let Ok(mut st) = shared_state.write() {
                    st.overlay_drag_unlocked = false;
                    st.bump_revision();
                }
            }

            if should_show {
                let moved = render_main_hud_panel(
                    vp_ctx,
                    &snapshot,
                    &press,
                    cfg.hud_scale,
                    cfg.background_opacity,
                    drag_unlocked,
                );
                if drag_unlocked && moved {
                    Self::sync_dragged_position_to_settings(
                        HUD_WINDOW_TITLE,
                        desired_size,
                        ppp,
                        &shared_settings,
                        true,
                    );
                }
            }

            if is_animating || drag_unlocked {
                vp_ctx.request_repaint();
            } else {
                vp_ctx.request_repaint_after(Duration::from_millis(25));
            }
        });

        if initial_visible {
            ctx.request_repaint_of(hud_id);
        }

        self.show_cursor_hover_viewport_deferred(ctx, settings);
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
        let size = OverlayRenderer::compute_hud_size(settings, 4);
        let pos = OverlayRenderer::compute_overlay_position(
            settings.horizontal_pos,
            settings.vertical_pos,
            size,
            1.0,
        );
        let viewport = ViewportBuilder::default()
            .with_title(HUD_WINDOW_TITLE)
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
            .with_inner_size(size);

        eframe::NativeOptions {
            viewport,
            ..Default::default()
        }
    }
}

impl eframe::App for OverlayApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        win_input::OVERLAY_CHROMA_KEY_F32
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        configure_gta6_fonts(ctx);
        let Ok(mut anim) = self.renderer.hud_anim.lock() else {
            ctx.request_repaint_after(Duration::from_millis(25));
            return;
        };
        let Some((snapshot, is_animating)) = anim.step(&self.renderer.shared_state) else {
            ctx.request_repaint_after(Duration::from_millis(25));
            return;
        };
        let press = anim.press_anims.clone();
        drop(anim);

        let should_show = snapshot.visible;
        win_input::sync_overlay_window_win32(HUD_WINDOW_TITLE, should_show, true);
        if should_show {
            render_main_hud_panel(
                ctx,
                &snapshot,
                &press,
                self.settings.hud_scale,
                self.settings.background_opacity,
                false,
            );
        }

        self.renderer
            .show_cursor_hover_viewport_deferred(ctx, &self.settings);

        if is_animating {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
    }
}

fn cursor_screen_pos_px() -> Option<[i32; 2]> {
    let mut pt = windows::Win32::Foundation::POINT::default();
    let ok = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }.is_ok();
    ok.then_some([pt.x, pt.y])
}

fn handle_win32_overlay_drag(ui: &egui::Ui, window_title: &str, id_salt: &str) -> bool {
    let drag_resp = ui
        .interact(ui.max_rect(), ui.id().with(id_salt), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab);
    let state_id = ui.id().with(id_salt).with("cursor_px");
    let mut moved = false;

    if drag_resp.drag_started() {
        if let Some(pos) = cursor_screen_pos_px() {
            ui.data_mut(|d| d.insert_temp(state_id, pos));
        }
    } else if drag_resp.dragged() {
        if let Some(now) = cursor_screen_pos_px() {
            let prev = ui.data(|d| d.get_temp::<[i32; 2]>(state_id)).unwrap_or(now);
            let dx = now[0] - prev[0];
            let dy = now[1] - prev[1];
            if dx != 0 || dy != 0 {
                if win_input::move_window_by_delta_win32(window_title, dx, dy).is_some() {
                    moved = true;
                }
            }
            ui.data_mut(|d| d.insert_temp(state_id, now));
        }
    } else {
        ui.data_mut(|d| d.remove::<[i32; 2]>(state_id));
    }

    moved
}

/// Renders the GTA 6-style Controller HUD panel inside a color-key transparent viewport.
/// Returns `true` if actively moved via desktop drag mode.
fn render_main_hud_panel(
    ctx: &egui::Context,
    snapshot: &OverlayState,
    press_anims: &HashMap<XboxButton, f32>,
    hud_scale: f32,
    background_opacity_pct: f32,
    drag_unlocked: bool,
) -> bool {
    let s = hud_scale.clamp(0.55, 1.50);
    let bg_pct = background_opacity_pct.clamp(0.0, 100.0);

    let panel_frame = if bg_pct > 1.0 {
        let t = bg_pct / 100.0;
        let fill = Color32::from_rgb(
            (4.0 + (COLOR_PLUM_SURFACE.r() as f32 - 4.0) * t).round() as u8,
            (3.0 + (COLOR_PLUM_SURFACE.g() as f32 - 3.0) * t).round() as u8,
            (5.0 + (COLOR_PLUM_SURFACE.b() as f32 - 5.0) * t).round() as u8,
        );
        egui::Frame::NONE
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, COLOR_PLUM_BORDER))
            .corner_radius(CornerRadius::same((8.0 * s).round() as u8))
    } else if drag_unlocked {
        egui::Frame::NONE
            .fill(Color32::from_rgb(0x1D, 0x12, 0x20))
            .stroke(Stroke::new(1.5_f32, COLOR_ACCENT_AMBER))
            .corner_radius(CornerRadius::same((8.0 * s).round() as u8))
    } else {
        egui::Frame::NONE
    };

    let mut is_dragging = false;
    egui::CentralPanel::default()
        .frame(panel_frame)
        .show(ctx, |ui| {
            if drag_unlocked {
                is_dragging = handle_win32_overlay_drag(ui, HUD_WINDOW_TITLE, "hud_drag");
            }

            let painter = ui.painter();
            let origin = ui.max_rect().min + Vec2::new(10.0 * s, 8.0 * s);
            let mut y = origin.y;
            let x = origin.x;

            y = draw_hud_header(painter, Pos2::new(x, y), snapshot, s);
            y += 6.0 * s;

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

            let row_h = 26.0 * s;
            let icon_slot_w = 28.0 * s;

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
                        spin_angle_rad: 0.0,
                        active_double_ring: !st.show_hold_ring && press_anim > 0.15,
                        inverted: false,
                        global_alpha: 1.0,
                    },
                );

                let text_pos = Pos2::new(x + icon_slot_w + 10.0 * s, slot.center().y);
                let base_label = if st.action_label.is_empty() {
                    btn.short_name().to_ascii_uppercase()
                } else {
                    st.action_label.to_ascii_uppercase()
                };
                let label =
                    if matches!(btn, XboxButton::LT | XboxButton::RT) && st.analog_value > 0.02 {
                        format!("{} ({:.0}%)", base_label, st.analog_value * 100.0)
                    } else {
                        base_label
                    };

                draw_condensed_text(
                    painter,
                    text_pos,
                    Align2::LEFT_CENTER,
                    &label,
                    13.0 * s,
                    COLOR_TEXT_WHITE,
                    1.0,
                );

                y += row_h + 2.0 * s;
            }

            // D-Pad Cluster row
            {
                let dpad_slot =
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, 28.0 * s));
                let arm_press = [
                    press_anims.get(&XboxButton::DPadUp).copied().unwrap_or(0.0),
                    press_anims.get(&XboxButton::DPadDown).copied().unwrap_or(0.0),
                    press_anims.get(&XboxButton::DPadLeft).copied().unwrap_or(0.0),
                    press_anims.get(&XboxButton::DPadRight).copied().unwrap_or(0.0),
                ];
                let max_dpad = arm_press.iter().copied().fold(0.0f32, f32::max);
                draw_dpad_cluster_styled(
                    painter,
                    dpad_slot,
                    &snapshot.dpad,
                    arm_press,
                    snapshot.dpad.max_hold_progress(),
                    snapshot.dpad.any_show_hold_ring(),
                    0.0,
                    !snapshot.dpad.any_show_hold_ring() && max_dpad > 0.15,
                    false,
                    1.0,
                );

                let active_dir = active_dpad_dir_text(snapshot);
                let dpad_label = if let Some(dir) = active_dir {
                    format!(
                        "{} ({})",
                        snapshot.dpad.cluster_label.to_ascii_uppercase(),
                        dir
                    )
                } else {
                    snapshot.dpad.cluster_label.to_ascii_uppercase()
                };

                draw_condensed_text(
                    painter,
                    Pos2::new(x + icon_slot_w + 10.0 * s, dpad_slot.center().y),
                    Align2::LEFT_CENTER,
                    &dpad_label,
                    13.0 * s,
                    COLOR_TEXT_WHITE,
                    1.0,
                );
                y += 30.0 * s;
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
                        spin_angle_rad: 0.0,
                        active_double_ring: !st.show_hold_ring && press_anim > 0.15,
                        inverted: false,
                        global_alpha: 1.0,
                    },
                );

                draw_condensed_text(
                    painter,
                    Pos2::new(x + icon_slot_w + 10.0 * s, slot.center().y),
                    Align2::LEFT_CENTER,
                    &st.action_label.to_ascii_uppercase(),
                    13.0 * s,
                    COLOR_TEXT_WHITE,
                    1.0,
                );

                y += row_h + 2.0 * s;
            }

            // Thin horizontal divider above Combos section
            if !snapshot.combos.is_empty() {
                y += 4.0 * s;
                let line_col = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 110), 1.0);
                painter.line_segment(
                    [Pos2::new(x, y), Pos2::new(x + 220.0 * s, y)],
                    Stroke::new(1.0_f32, line_col),
                );
                y += 7.0 * s;

                for combo in &snapshot.combos {
                    let combo_row_h = 22.0 * s;
                    let mut cx = x;
                    for (i, &btn) in combo.buttons.iter().enumerate() {
                        if i > 0 {
                            draw_condensed_text(
                                painter,
                                Pos2::new(cx + 3.5 * s, y + combo_row_h * 0.5),
                                Align2::CENTER_CENTER,
                                "+",
                                11.0 * s,
                                COLOR_TEXT_WHITE,
                                1.0,
                            );
                            cx += 8.5 * s;
                        }
                        let mini_w = match btn {
                            XboxButton::LB | XboxButton::RB | XboxButton::LT | XboxButton::RT => {
                                22.0 * s
                            }
                            _ => 18.0 * s,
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
                        draw_mini_combo_badge(painter, btn, mini_slot, p_anim, s);
                        cx += mini_w + 2.0 * s;
                    }

                    draw_condensed_text(
                        painter,
                        Pos2::new(cx + 8.0 * s, y + combo_row_h * 0.5),
                        Align2::LEFT_CENTER,
                        &combo.action_label.to_ascii_uppercase(),
                        12.0 * s,
                        COLOR_TEXT_WHITE,
                        1.0,
                    );

                    y += combo_row_h + 2.0 * s;
                }
            }
        });
    is_dragging
}

/// Renders the compact customizable GTA 6 Action Prompt pop-up when the cursor hovers a clickable link
/// (`IDC_HAND`), showing `LEFT CLICK [A]` and a clockwise loading progress ring only while holding `A`.
fn render_cursor_hover_panel(
    ctx: &egui::Context,
    snapshot: &OverlayState,
    press_anims: &HashMap<XboxButton, f32>,
    hover_scale: f32,
    hover_bg_opacity_pct: f32,
    is_holding: bool,
    hold_progress: f32,
    drag_unlocked: bool,
) -> bool {
    let s = hover_scale.clamp(0.55, 1.60);
    let bg_pct = hover_bg_opacity_pct.clamp(0.0, 100.0);
    let mut is_dragging = false;

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            if drag_unlocked {
                is_dragging = handle_win32_overlay_drag(ui, HOVER_WINDOW_TITLE, "hover_drag");
            }

            let painter = ui.painter();
            let left_btn = snapshot
                .hover_link_buttons
                .left_click
                .unwrap_or(XboxButton::A);
            let press_anim = press_anims.get(&left_btn).copied().unwrap_or(0.0);
            let show_ring = is_holding && hold_progress > 0.005;

            let prompt_label = if show_ring {
                "HOLD (DRAG)"
            } else {
                "LEFT CLICK"
            };

            let container = ui.max_rect().shrink(2.0);
            let cr = CornerRadius::same((7.0 * s).round().clamp(4.0, 12.0) as u8);
            if bg_pct > 1.0 {
                let t = bg_pct / 100.0;
                let pill_bg = Color32::from_rgb(
                    (4.0 + (COLOR_DETAIL_DARK.r() as f32 - 4.0) * t).round() as u8,
                    (3.0 + (COLOR_DETAIL_DARK.g() as f32 - 3.0) * t).round() as u8,
                    (5.0 + (COLOR_DETAIL_DARK.b() as f32 - 5.0) * t).round() as u8,
                );
                let pill_border = if drag_unlocked {
                    COLOR_ACCENT_AMBER
                } else if show_ring {
                    with_alpha(COLOR_BASE_WHITE, 0.55)
                } else {
                    with_alpha(COLOR_BASE_WHITE, 0.28)
                };
                painter.rect_filled(container, cr, pill_bg);
                painter.rect_stroke(
                    container,
                    cr,
                    Stroke::new(if drag_unlocked { 1.5_f32 } else { 1.0_f32 }, pill_border),
                    StrokeKind::Middle,
                );
            } else if drag_unlocked {
                painter.rect_filled(container, cr, Color32::from_rgb(0x1D, 0x12, 0x20));
                painter.rect_stroke(
                    container,
                    cr,
                    Stroke::new(1.5_f32, COLOR_ACCENT_AMBER),
                    StrokeKind::Middle,
                );
            }

            let icon_size = (24.0 * s).clamp(15.0, 36.0);
            let pad_r = 10.0 * s;
            let icon_rect = Rect::from_min_size(
                Pos2::new(
                    container.right() - pad_r - icon_size,
                    container.center().y - icon_size * 0.5,
                ),
                Vec2::splat(icon_size),
            );
            let text_pos = Pos2::new(icon_rect.left() - 9.0 * s, container.center().y);

            draw_condensed_text(
                painter,
                text_pos,
                Align2::RIGHT_CENTER,
                prompt_label,
                (14.5 * s).clamp(10.0, 24.0),
                COLOR_BASE_WHITE,
                1.0,
            );

            draw_xbox_button(
                painter,
                left_btn,
                icon_rect,
                &ButtonDrawParams {
                    press_anim,
                    analog_value: if show_ring { 1.0 } else { press_anim },
                    hold_progress,
                    show_hold_ring: show_ring,
                    spin_angle_rad: 0.0,
                    active_double_ring: !show_ring,
                    inverted: false,
                    global_alpha: 1.0,
                },
            );
        });

    is_dragging
}

fn draw_hud_header(painter: &egui::Painter, origin: Pos2, state: &OverlayState, s: f32) -> f32 {
    let mut y = origin.y;

    let dot_center = Pos2::new(origin.x + 5.0 * s, y + 8.0 * s);
    let dot_fill = if state.controller_connected {
        if state.is_simulation {
            COLOR_ACCENT_AMBER
        } else {
            COLOR_BASE_WHITE
        }
    } else {
        COLOR_TEXT_MUTED
    };
    painter.circle(
        dot_center,
        3.5 * s,
        dot_fill,
        Stroke::new(1.0_f32, COLOR_DETAIL_DARK),
    );

    let mode_tag = if !state.controller_connected {
        "OFFLINE"
    } else if state.is_simulation {
        "DEMO"
    } else {
        "LIVE"
    };

    let title = format!(
        "{} | {} ({:.0} PX/S)",
        mode_tag,
        state.speed_mode.label(),
        state.effective_cursor_speed
    );
    draw_condensed_text(
        painter,
        Pos2::new(origin.x + 14.0 * s, y + 8.0 * s),
        Align2::LEFT_CENTER,
        &title,
        11.5 * s,
        COLOR_TEXT_WHITE,
        1.0,
    );
    y += 19.0 * s;

    let ls_center = Pos2::new(origin.x + 10.0 * s, y + 10.0 * s);
    draw_stick_mini_widget(painter, ls_center, state.left_stick, s);
    draw_condensed_text(
        painter,
        Pos2::new(origin.x + 24.0 * s, y + 10.0 * s),
        Align2::LEFT_CENTER,
        "CURSOR",
        11.0 * s,
        COLOR_TEXT_MUTED,
        1.0,
    );

    let rs_center = Pos2::new(origin.x + 100.0 * s, y + 10.0 * s);
    draw_stick_mini_widget(painter, rs_center, state.right_stick, s);
    draw_condensed_text(
        painter,
        Pos2::new(origin.x + 114.0 * s, y + 10.0 * s),
        Align2::LEFT_CENTER,
        "SCROLL",
        11.0 * s,
        COLOR_TEXT_MUTED,
        1.0,
    );

    y += 22.0 * s;
    y
}

fn draw_stick_mini_widget(painter: &egui::Painter, center: Pos2, axis: [f32; 2], s: f32) {
    let r = 8.0 * s;
    let mag = (axis[0] * axis[0] + axis[1] * axis[1]).sqrt().clamp(0.0, 1.0);
    let ring_fill = lerp_color_alpha(COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, mag * 0.4, 1.0);
    painter.circle(center, r, ring_fill, Stroke::new(1.2_f32, COLOR_DETAIL_DARK));

    let offset = Vec2::new(axis[0], -axis[1]) * (r - 3.0 * s);
    painter.circle_filled(center + offset, 2.4 * s, COLOR_DETAIL_DARK);
}

fn draw_mini_combo_badge(
    painter: &egui::Painter,
    button: XboxButton,
    rect: Rect,
    press_anim: f32,
    s: f32,
) {
    let scale = 1.0 - 0.08 * press_anim.clamp(0.0, 1.0);
    let fill = lerp_color_alpha(COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, press_anim, 1.0);
    let outline = Stroke::new(1.1_f32, COLOR_DETAIL_DARK);

    let scaled = Rect::from_center_size(rect.center(), rect.size() * scale);
    match button {
        XboxButton::LB | XboxButton::RB | XboxButton::LT | XboxButton::RT => {
            painter.rect(scaled, CornerRadius::same(3), fill, outline, StrokeKind::Middle);
        }
        _ => {
            let r = (scaled.width().min(scaled.height()) * 0.46).max(5.0);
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
        FontId::proportional((8.5 * s * scale).max(7.0)),
        COLOR_DETAIL_DARK,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottom_right_prompt_is_anchored_in_bottom_right_quadrant() {
        let [wl, wt, ww, wh] = win_input::get_work_area();
        let cfg = OverlaySettings::default();
        let size = OverlayRenderer::compute_hover_size(&cfg);
        let pos = OverlayRenderer::compute_overlay_position(
            cfg.hover_horizontal_pos,
            cfg.hover_vertical_pos,
            size,
            1.0,
        );
        assert!(pos.x > wl as f32 + ww as f32 * 0.5);
        assert!(pos.y > wt as f32 + wh as f32 * 0.5);
        assert!(pos.x + size.x <= (wl + ww) as f32);
        assert!(pos.y + size.y <= (wt + wh) as f32);
    }
}
