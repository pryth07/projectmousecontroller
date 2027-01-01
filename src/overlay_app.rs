use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
};

use crate::button_renderer::{
    configure_gta6_fonts, layout_condensed_label, draw_dpad_cluster_styled, draw_xbox_button,
    lerp_color_alpha, with_alpha, ButtonDrawParams, COLOR_ACCENT_AMBER, COLOR_BASE_WHITE,
    COLOR_DETAIL_DARK, COLOR_PLUM_BORDER, COLOR_PLUM_SURFACE, COLOR_PRESSED_GRAY,
    COLOR_TEXT_MUTED, COLOR_TEXT_WHITE,
};
use crate::config::{HudMode, OverlaySettings};

const DPAD: [XboxButton; 4] = [
    XboxButton::DPadUp, XboxButton::DPadDown, XboxButton::DPadLeft, XboxButton::DPadRight,
];

fn show_button(state: &OverlayState, mode: HudMode, btn: XboxButton) -> bool {
    match mode {
        HudMode::Compact => state.button_state(btn).is_pressed,
        HudMode::Adaptive => state.button_state(btn).action_label != "Unassigned",
        _ => true,
    }
}

fn visible_combos(state: &OverlayState, mode: HudMode)
    -> impl Iterator<Item = &crate::overlay_state::ComboHudEntry>
{
    state.combos.iter().filter(move |combo| match mode {
        HudMode::Compact => combo.is_active,
        HudMode::Adaptive => combo.buttons.iter().any(|&b| state.button_state(b).is_pressed),
        _ => true,
    })
}

fn show_hud(state: &OverlayState, cfg: &OverlaySettings) -> bool {
    if crate::main_app::welcome::ACTIVE.load(std::sync::atomic::Ordering::Relaxed) { return false; }
    if state.overlay_drag_unlocked {
        return true;
    }
    !crate::games::HIDE.load(std::sync::atomic::Ordering::Relaxed) && state.visible && match cfg.hud_mode {
        HudMode::AutoHide => state.last_input.elapsed().as_secs_f32() < cfg.idle_seconds.clamp(1.0, 30.0),
        HudMode::OnDemand => state.button_state(cfg.demand_button).is_pressed,
        HudMode::Compact => XboxButton::ALL.iter().any(|&btn| state.button_state(btn).is_pressed)
            || state.combos.iter().any(|c| c.is_active),
        _ => true,
    }
}
use crate::controller::SharedSettings;
use crate::overlay_state::{OverlayState, SharedOverlayState, XboxButton};
use crate::win_input;

pub const HUD_WINDOW_TITLE: &str = "Orbit Controller HUD";
pub const HOVER_WINDOW_TITLE: &str = "Cursor Link Prompt Overlay";

pub(crate) fn hover_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("xbox_cursor_hover_overlay_viewport")
}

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

        let snapshot = shared_state.write().ok()?.hud_snapshot();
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

    pub fn live_hud_size(settings: &OverlaySettings, state: &OverlayState) -> Vec2 {
        let mode = settings.hud_mode;
        let scale = settings.hud_scale.clamp(0.55, 1.50);
        let rows = XboxButton::ALL.into_iter()
            .filter(|btn| !DPAD.contains(btn) && show_button(state, mode, *btn))
            .count();
        let has_dpad = DPAD.into_iter().any(|btn| show_button(state, mode, btn));
        let combos = visible_combos(state, mode).count();
        // Top and bottom insets, header, then only the rows painted below it.
        let height = 8.0 + HUD_HEADER_HEIGHT + 6.0 + rows as f32 * 28.0
            + if has_dpad { 30.0 } else { 0.0 }
            + if combos > 0 { 11.0 + combos as f32 * 24.0 } else { 0.0 }
            + 8.0;
        Vec2::new((260.0 * scale).round(), (height * scale).round())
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

    fn screen_travel(size: Vec2, ppp: f32) -> Vec2 {
        let [w, h] = win_input::primary_screen_size();
        (Vec2::new(w as f32, h as f32) / ppp.max(1.0) - size).max(Vec2::ZERO)
    }

    fn hud_position(cfg: &OverlaySettings, size: Vec2, ppp: f32) -> Pos2 {
        if cfg.hud_use_work_area {
            return Self::compute_overlay_position(cfg.horizontal_pos, cfg.vertical_pos, size, ppp);
        }
        let travel = Self::screen_travel(size, ppp);
        Pos2::new(
            (travel.x * (cfg.horizontal_pos.clamp(0., 100.) / 100.)).round(),
            (travel.y * (cfg.vertical_pos.clamp(0., 100.) / 100.)).round(),
        )
    }

    pub fn hud_vertical_percent(cfg: &OverlaySettings, size: Vec2, ppp: f32) -> f32 {
        if !cfg.hud_use_work_area {
            return cfg.vertical_pos;
        }
        let y = Self::hud_position(cfg, size, ppp).y;
        (100. * y / Self::screen_travel(size, ppp).y.max(1.)).clamp(0., 100.)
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
        if is_hud {
            let travel = Self::screen_travel(overlay_size, ppp).max(Vec2::splat(1.));
            if let Ok(mut guard) = shared.write() {
                guard.overlay.hud_use_work_area = false;
                guard.overlay.horizontal_pos = (100. * wx as f32 / ppp / travel.x).clamp(0., 100.);
                guard.overlay.vertical_pos = (100. * wy as f32 / ppp / travel.y).clamp(0., 100.);
            }
            return;
        }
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
            guard.overlay.hover_horizontal_pos = hpct;
            guard.overlay.hover_vertical_pos = vpct;
        }
    }

    fn show_radial(&self, ctx: &egui::Context, colors: crate::main_app::Palette) {
        crate::battery::notification(ctx,self.shared_state.clone(),colors);
        let title = "Orbit Radial Menu";
        let id = ViewportId::from_hash_of("radial_menu");
        let percent = self.shared_state.read().ok()
            .and_then(|s| s.wheel.as_ref().map(|w| w.size_percent));
        // Create the viewport hidden, even if the bumpers are already held.
        // Do not let the builder show it before the HWND is ready.
        let requested = percent.is_some();
        #[cfg(windows)]
        if !requested { win_input::hide_radial_background(); }
        let ready = win_input::prepare_radial_window(title);
        let visible = requested && ready;
        if requested && !visible {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let ppp = crate::main_app::desktop_ppp(ctx);
        let [_, _, w, h] = win_input::pointer_work_area(cursor_screen_pos_px().unwrap_or([0, 0]));
        let size = Vec2::splat(wheel_side(percent.unwrap_or(50.0), w.min(h) as f32 / ppp));
        let placement = move |ppp: f32| {
            let cursor = cursor_screen_pos_px().unwrap_or([0, 0]);
            let area = win_input::pointer_work_area(cursor);
            wheel_placement(cursor, area, size.x, ppp)
        };
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_visible(visible)
            .with_position(placement(ppp).0)
            .with_inner_size(size);
        let shared = Arc::clone(&self.shared_state);
        ctx.show_viewport_deferred(id, builder, move |vp, _| {
            configure_gta6_fonts(vp);
            let wheel = shared.read().ok().and_then(|s| s.wheel.clone());
            let show = wheel.is_some() && win_input::prepare_radial_window(title);
            let (started, changed) = vp.data_mut(|data| {
                let key = egui::Id::new("radial_start");
                let old = data.get_temp::<Instant>(key);
                let visibility=key.with("visible");
                let changed = data.get_temp::<bool>(visibility) != Some(show);
                data.insert_temp(visibility,show);
                let started = if show {
                    let start = old.unwrap_or_else(Instant::now);
                    data.insert_temp(key, start);
                    Some(start)
                } else {
                    data.remove::<Instant>(key);
                    None
                };
                (started, changed)
            });
            #[cfg(windows)]
            if !show { win_input::hide_radial_background(); }
            if changed {
                vp.send_viewport_cmd(ViewportCommand::Visible(show));
                win_input::sync_overlay_window_win32(title, show, true);

            }
            if let (Some(wheel), Some(start)) = (wheel, started) {
                let (pos, anchor) = placement(vp.pixels_per_point());
                vp.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
                let t = (start.elapsed().as_secs_f32() / 0.16).min(1.0);
                let ease = 1.0 - (1.0 - t).powi(3);
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(vp, |ui| {
                    let target = ui.max_rect().shrink(4.0);
                    let center = anchor.lerp(target.center(), ease);
                    let rect = Rect::from_center_size(center, target.size() * ease.max(0.05));
                    let frame = crate::radial::paint(ui.painter(), rect, &wheel, colors, crate::radial::Layer::Foreground);
                    #[cfg(windows)]
                    win_input::show_radial_background(title, frame, vp.pixels_per_point());
                });
                vp.request_repaint_after(Duration::from_millis(16));
            }
        });
        if visible { ctx.request_repaint_of(id); }
    }

    fn show_cursor_hover_viewport_deferred(
        &self,
        ctx: &egui::Context,
        fallback_settings: &OverlaySettings,
    ) {
        let ppp = crate::main_app::desktop_ppp(ctx);
        let hover_id = hover_viewport_id();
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
            // A hidden native viewport cannot reliably repaint after a resize.
            // Keep it drawable, with a transparent click-through frame when idle.
            .with_visible(true)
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
            // Check the actual viewport too: native resizing can span several frames.
            let actual = vp_ctx.viewport_rect().size();
            let size_changed = anim.last_size != desired_size
                || (actual - desired_size).abs().max_elem() * ppp > 1.;
            let pos_changed = (anim.last_pos - desired_pos).length_sq() > 0.25;

            anim.was_visible = Some(should_show);
            anim.was_drag_unlocked = Some(drag_unlocked);
            anim.last_size = desired_size;
            anim.last_pos = desired_pos;

            let hold_prog = anim.hold_progress;
            let is_holding = anim.is_holding;
            let press = anim.press_anims.clone();
            drop(anim);

            if drag_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(!drag_unlocked));
            }
            if size_changed {
                vp_ctx.send_viewport_cmd(ViewportCommand::InnerSize(desired_size));
                vp_ctx.request_repaint_after(Duration::from_millis(16));
            }
            if !drag_unlocked && (pos_changed || vis_changed) {
                vp_ctx.send_viewport_cmd(ViewportCommand::OuterPosition(desired_pos));
            }

            if vis_changed || drag_changed || drag_unlocked {
                win_input::sync_overlay_window_win32(HOVER_WINDOW_TITLE, true, !drag_unlocked);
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
                if is_animating || drag_unlocked {
                    vp_ctx.request_repaint();
                } else {
                    vp_ctx.request_repaint_after(Duration::from_millis(25));
                }
            } else {
                #[cfg(windows)]
                win_input::composite_hud(vp_ctx, HOVER_WINDOW_TITLE);
            }
        });

        if hover_should_show {
            ctx.request_repaint_of(hover_id);
        }
    }

    /// Launch/update both autonomous deferred viewports (Main HUD + Link Pop-up).
    pub fn show_secondary_viewports(&mut self, ctx: &egui::Context, settings: &OverlaySettings, colors: crate::main_app::Palette) {
        let ppp = crate::main_app::desktop_ppp(ctx);
        let hud_size = self.shared_state.read()
            .map(|state| Self::live_hud_size(settings, &state))
            .unwrap_or_else(|_| Self::live_hud_size(settings, &OverlayState::default()));

        let hud_id = ViewportId::from_hash_of("xbox_hud_overlay_viewport");
        let hud_pos = Self::hud_position(settings, hud_size, ppp);
        let (initial_visible, drag_unlocked_now) = self
            .shared_state
            .read()
            .map(|s| (show_hud(&s, settings), s.overlay_drag_unlocked))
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

            let should_show = show_hud(&snapshot, &cfg);
            let drag_unlocked = snapshot.overlay_drag_unlocked;
            let ppp = vp_ctx.pixels_per_point();
            let desired_size = Self::live_hud_size(&cfg, &snapshot);
            let desired_pos = Self::hud_position(&cfg, desired_size, ppp);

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
                    cfg.hud_mode,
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

        crate::keyboard::viewport(ctx,self.shared_state.clone(),colors,settings.keyboard);
        self.show_radial(ctx, colors);
        self.show_cursor_hover_viewport_deferred(ctx, settings);
    }
}

/// Standalone `OverlayApp` wrapper for running the HUD overlay without the configuration window.
#[allow(dead_code)]
pub struct OverlayApp {
    renderer: OverlayRenderer,
    colors: crate::main_app::Palette,
    settings: OverlaySettings,
}

#[allow(dead_code)]
impl OverlayApp {
    pub fn new(shared_state: SharedOverlayState, settings: OverlaySettings, colors: crate::main_app::Palette) -> Self {
        Self {
            renderer: OverlayRenderer::new(shared_state),
            colors,
            settings,
        }
    }

    pub fn native_options(settings: &OverlaySettings) -> eframe::NativeOptions {
        let size = OverlayRenderer::live_hud_size(settings, &OverlayState::default());
        let pos = OverlayRenderer::hud_position(settings, size, 1.0);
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
        let size = OverlayRenderer::live_hud_size(&self.settings, &snapshot);
        let pos = OverlayRenderer::hud_position(&self.settings, size, ctx.pixels_per_point());
        if size != anim.last_size || pos != anim.last_pos {
            anim.last_size = size;
            anim.last_pos = pos;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        drop(anim);

        let should_show = show_hud(&snapshot, &self.settings);
        win_input::sync_overlay_window_win32(HUD_WINDOW_TITLE, should_show, true);
        if should_show {
            render_main_hud_panel(
                ctx,
                &snapshot,
                &press,
                self.settings.hud_scale,
                self.settings.hud_mode,
                self.settings.background_opacity,
                false,
            );
        }

        crate::keyboard::viewport(ctx,self.renderer.shared_state.clone(),self.colors,self.settings.keyboard);
        self.renderer.show_radial(ctx, self.colors);
        self.renderer
            .show_cursor_hover_viewport_deferred(ctx, &self.settings);

        if is_animating {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
    }
}

fn wheel_side(percent: f32, available: f32) -> f32 {
    (244.0 * percent.clamp(25.0, 200.0) / 50.0).min(available)
}

// Prefer above the cursor. Flip below near the top, and stay on its monitor.
fn wheel_placement(cursor: [i32; 2], area: [i32; 4], side: f32, ppp: f32) -> (Pos2, Pos2) {
    let [left, top, w, h] = area.map(|v| v as f32 / ppp);
    let [x, y] = cursor.map(|v| v as f32 / ppp);
    let above = y - side - 12.0;
    let origin = Pos2::new(
        (x - side * 0.5).clamp(left, (left + w - side).max(left)),
        (if above >= top { above } else { y + 24.0 }).clamp(top, (top + h - side).max(top)),
    );
    let anchor = Pos2::new((x - origin.x).clamp(0.0, side), (y - origin.y).clamp(0.0, side));
    (origin, anchor)
}

pub(crate) fn cursor_screen_pos_px() -> Option<[i32; 2]> {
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

// Keep white labels legible on light desktops without adding an opaque HUD panel.
fn draw_condensed_text(
    painter: &egui::Painter, pos: Pos2, align: Align2, text: &str,
    size: f32, color: Color32, alpha: f32,
) {
    let label = layout_condensed_label(painter, text, size, color, alpha);
    let origin = align.anchor_size(pos, label.size()).min;
    let outline = with_alpha(COLOR_DETAIL_DARK, 0.85 * alpha);
    let radius = (size * 0.08).max(1. / painter.ctx().pixels_per_point());
    for dir in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        painter.galley_with_override_text_color(origin + dir * radius, label.clone(), outline);
    }
    painter.galley(origin, label, color);
}

/// Renders the controller HUD inside a transparent viewport.
/// Returns `true` if actively moved via desktop drag mode.
fn render_main_hud_panel(
    ctx: &egui::Context,
    snapshot: &OverlayState,
    press_anims: &HashMap<XboxButton, f32>,
    hud_scale: f32,
    mode: HudMode,
    background_opacity_pct: f32,
    drag_unlocked: bool,
) -> bool {
    let s = hud_scale.clamp(0.55, 1.50);
    #[cfg(windows)]
    win_input::composite_hud(ctx, HUD_WINDOW_TITLE);
    let bg_pct = background_opacity_pct.clamp(0.0, 100.0);

    let opacity = bg_pct / 100.;
    let panel_frame = egui::Frame::NONE
        .fill(with_alpha(COLOR_PLUM_SURFACE, opacity))
        .stroke(if drag_unlocked {
            Stroke::new(1.5_f32, COLOR_ACCENT_AMBER)
        } else {
            Stroke::new(1.0_f32, with_alpha(COLOR_PLUM_BORDER, opacity))
        })
        .corner_radius(CornerRadius::same((8.0 * s).round() as u8));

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

            let show_button = |btn| show_button(snapshot, mode, btn);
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
                if !show_button(btn) { continue; }
                let st = snapshot.button_state(btn);
                let press_anim = press_anims.get(&btn).copied().unwrap_or(0.0);
                let slot = Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, row_h));

                draw_xbox_button(
                    painter,
                    btn,
                    slot,
                    &ButtonDrawParams {
                        press_anim,
                        fill: COLOR_BASE_WHITE,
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
            let directions = DPAD;
            if directions.into_iter().any(show_button) {
                let dpad_slot =
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, 28.0 * s));
                let pressed = |btn| press_anims.get(&btn).copied().unwrap_or(0.0);
                let max_dpad = [XboxButton::DPadUp, XboxButton::DPadDown,
                    XboxButton::DPadLeft, XboxButton::DPadRight]
                    .into_iter().map(pressed).fold(0.0f32, f32::max);
                let show_hold_ring = snapshot.dpad.any_show_hold_ring();
                draw_dpad_cluster_styled(
                    painter,
                    dpad_slot,
                    &ButtonDrawParams {
                        hold_progress: snapshot.dpad.max_hold_progress(),
                        show_hold_ring,
                        active_double_ring: !show_hold_ring && max_dpad > 0.15,
                        ..Default::default()
                    },
                    |btn| pressed(btn) > 0.05,
                );

                let dpad_label = directions.into_iter()
                    .find(|&btn| snapshot.button_state(btn).is_pressed)
                    .map(|btn| snapshot.button_state(btn).action_label)
                    .unwrap_or_else(|| snapshot.dpad.cluster_label.clone());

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
                if !show_button(btn) { continue; }
                let st = snapshot.button_state(btn);
                let press_anim = press_anims.get(&btn).copied().unwrap_or(0.0);
                let slot = Rect::from_min_size(Pos2::new(x, y), Vec2::new(icon_slot_w, row_h));

                draw_xbox_button(
                    painter,
                    btn,
                    slot,
                    &ButtonDrawParams {
                        press_anim,
                        fill: COLOR_BASE_WHITE,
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
            let mut combos = visible_combos(snapshot, mode).peekable();
            if combos.peek().is_some() {
                y += 4.0 * s;
                let line_col = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 110), 1.0);
                painter.line_segment(
                    [Pos2::new(x, y), Pos2::new(x + 220.0 * s, y)],
                    Stroke::new(1.0_f32, line_col),
                );
                y += 7.0 * s;

                for combo in combos {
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
                        draw_xbox_button(
                            painter,
                            btn,
                            mini_slot,
                            &ButtonDrawParams {
                                press_anim: p_anim,
                                fill: lerp_color_alpha(
                                    COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, p_anim, 1.0,
                                ),
                                ..Default::default()
                            },
                        );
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
    #[cfg(windows)]
    win_input::composite_hud(ctx, HOVER_WINDOW_TITLE);
    let bg_pct = hover_bg_opacity_pct.clamp(0.0, 100.0);
    let mut is_dragging = false;

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            if drag_unlocked {
                is_dragging = handle_win32_overlay_drag(ui, HOVER_WINDOW_TITLE, "hover_drag");
            }

            let btn = snapshot.hover_link_buttons.left_click.unwrap_or(XboxButton::A);
            paint_link_prompt(ui.painter(), ui.max_rect(), btn, s, bg_pct,
                press_anims.get(&btn).copied().unwrap_or_default(), is_holding,
                hold_progress, drag_unlocked);
        });

    is_dragging
}

pub(crate) fn paint_link_prompt(
    painter: &egui::Painter, rect: Rect, left_btn: XboxButton, s: f32, bg_pct: f32,
    press_anim: f32, is_holding: bool, hold_progress: f32, drag_unlocked: bool,
) {
    let show_ring = is_holding && hold_progress > 0.005;
    let prompt_label = if show_ring { "HOLD (DRAG)" } else { "LEFT CLICK" };
    let container = rect.shrink(2.0 * s);
    let cr = CornerRadius::same((7.0 * s).round() as u8);
    let opacity = (bg_pct / 100.).clamp(0., 1.);
    let border = if drag_unlocked {
        Stroke::new(1.5_f32, COLOR_ACCENT_AMBER)
    } else {
        let strength = if show_ring { 0.55 } else { 0.28 };
        Stroke::new(1_f32, with_alpha(COLOR_BASE_WHITE, opacity * strength))
    };
    painter.rect(container, cr, with_alpha(COLOR_DETAIL_DARK, opacity), border, StrokeKind::Inside);

    let icon_size = 24.0 * s;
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
        14.5 * s,
        COLOR_BASE_WHITE,
        1.0,
    );

    draw_xbox_button(
        painter,
        left_btn,
        icon_rect,
        &ButtonDrawParams {
            press_anim,
            fill: COLOR_BASE_WHITE,
            analog_value: if show_ring { 1.0 } else { press_anim },
            hold_progress,
            show_hold_ring: show_ring,
            spin_angle_rad: 0.0,
            active_double_ring: !show_ring,
            inverted: false,
            global_alpha: 1.0,
        },
    );
}

const HUD_HEADER_HEIGHT: f32 = 61.;

fn draw_hud_header(painter: &egui::Painter, origin: Pos2, state: &OverlayState, s: f32) -> f32 {
    let y = origin.y;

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

    let mode_tag = if state.shifted {
        "SHIFT"
    } else if !state.controller_connected {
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
    for (x, axis, label) in [
        (18., state.left_stick, "CURSOR"),
        (135., state.right_stick, "SCROLL"),
    ] {
        let center = origin + Vec2::new(x, 40.) * s;
        draw_stick_mini_widget(painter, center, axis, s);
        draw_condensed_text(painter, center + Vec2::X * 26. * s,
            Align2::LEFT_CENTER, label, 12. * s, COLOR_TEXT_MUTED, 1.);
    }
    origin.y + HUD_HEADER_HEIGHT * s
}

fn stick_offset(axis: [f32; 2], scale: f32) -> Vec2 {
    let v = Vec2::new(axis[0], -axis[1]);
    let magnitude = v.length().min(1.);
    // Emphasize small motions on the tiny HUD without changing mouse input.
    v.normalized() * (magnitude * (2. - magnitude) * 10.5 * scale)
}

fn draw_stick_mini_widget(painter: &egui::Painter, center: Pos2, axis: [f32; 2], s: f32) {
    use crate::button_renderer::shaded_disc;
    let offset = stick_offset(axis, s);
    let cap = center + offset;
    let ink = COLOR_DETAIL_DARK;
    let rim = Stroke::new(1.2 * s, ink);

    // Recessed socket, sloped boot, then a raised thumb pad with a concave face.
    shaded_disc(painter, center, 17. * s, 18, 72, rim);
    painter.circle_stroke(center, 15.5 * s, Stroke::new(1.3 * s, COLOR_BASE_WHITE));
    shaded_disc(painter, center + offset * 0.45, 10. * s, 107, 35, Stroke::new(s, ink));
    shaded_disc(painter, cap + Vec2::Y * s, 9.4 * s, 150, 60, rim);
    shaded_disc(painter, cap, 9. * s, 255, 165, rim);
    shaded_disc(painter, cap - Vec2::Y * 0.4 * s, 6.3 * s, 124, 240,
        Stroke::new(s, Color32::from_gray(248)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_caps_travel_to_the_rim_and_clamp_diagonals() {
        for scale in [0.55, 1., 1.5] {
            assert_eq!(stick_offset([0., 0.], scale), Vec2::ZERO);
            assert_eq!(stick_offset([0., 1.], scale), -Vec2::Y * (10.5 * scale));
            assert_eq!(stick_offset([0.5, 0.], scale), Vec2::X * (7.875 * scale));
            assert!((stick_offset([1., 1.], scale).length() - 10.5 * scale).abs() < 0.001);
        }
    }

    #[test]
    fn hud_sees_short_flicks_without_changing_live_input() {
        let mut state = OverlayState::default();
        state.controller_connected = true;
        state.is_simulation = false;
        let now = Instant::now();
        state.record_sticks([1., 0.], [0., -1.], now);
        state.record_sticks([0.; 2], [0.; 2], now);
        let hud = state.hud_snapshot();
        assert_eq!(hud.left_stick, [1., 0.]);
        assert_eq!(hud.right_stick, [0., -1.]);
        assert_eq!(state.left_stick, [0.; 2]);
        assert_eq!(state.hud_snapshot().right_stick, [0.; 2]);
    }

    #[test]
    fn link_prompt_repaints_after_settings_change_while_idle() {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let state = OverlayState::new_shared();
        let settings = Arc::new(std::sync::RwLock::new(crate::config::AppSettings::default()));
        let renderer = OverlayRenderer::new(state.clone()).with_shared_settings(settings.clone());
        let cfg = OverlaySettings::default();
        let output = ctx.run(Default::default(), |ctx| {
            renderer.show_cursor_hover_viewport_deferred(ctx, &cfg);
        });
        let viewport = &output.viewport_output[&hover_viewport_id()];
        assert_eq!(viewport.builder.visible, Some(true));
        let paint = viewport.viewport_ui_cb.as_ref().unwrap();
        for (hover, scale, opacity) in [(false, 1., 0.), (true, 1.6, 100.),
                                        (false, 0.55, 50.), (true, 0.55, 50.)] {
            {
                let mut settings = settings.write().unwrap();
                settings.overlay.hover_scale = scale;
                settings.overlay.hover_background_opacity = opacity;
            }
            state.write().unwrap().cursor_hovering_link = hover;
            let frame = ctx.run(Default::default(), |ctx| paint(ctx));
            let has_label = frame.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == "LEFT CLICK"));
            assert_eq!(has_label, hover);
            if hover {
                let fill = with_alpha(COLOR_DETAIL_DARK, opacity / 100.);
                assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Rect(r) if r.fill == fill)));
                assert_eq!(renderer.hover_anim.lock().unwrap().last_size,
                    OverlayRenderer::compute_hover_size(&settings.read().unwrap().overlay));
            }
        }
    }

    #[test]
    fn prompt_scales_and_overlay_fills_use_real_alpha() {
        let ctx = egui::Context::default();
        configure_gta6_fonts(&ctx);
        let state = OverlayState::default();
        for (scale, size) in [(0.55, [102., 24.]), (1., [186., 44.]), (1.6, [298., 70.])] {
            let cfg = OverlaySettings { hover_scale: scale, ..Default::default() };
            assert_eq!(OverlayRenderer::compute_hover_size(&cfg), Vec2::from(size));
        }
        for (pct, alpha) in [(1., 3), (50., 128), (100., 255)] {
            for prompt in [false, true] {
                let output = ctx.run(Default::default(), |ctx| {
                    if prompt {
                        render_cursor_hover_panel(ctx, &state, &HashMap::new(), 1., pct, false, 0., false);
                    } else {
                        render_main_hud_panel(ctx, &state, &HashMap::new(), 1., HudMode::Full, pct, false);
                    }
                });
                let color = if prompt { COLOR_DETAIL_DARK } else { COLOR_PLUM_SURFACE };
                let expected = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
                assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Rect(r) if r.fill == expected)));
            }
        }
    }

    #[test]
    fn hud_bottom_switches_between_work_area_and_screen_edge() {
        let [w, h] = win_input::primary_screen_size();
        let [left, top, _, height] = win_input::get_work_area();
        for ppp in [1.0, 1.25, 1.5] {
            for size in [Vec2::new(200., 90.), Vec2::new(220., 245.)] {
                let mut cfg: OverlaySettings = serde_json::from_str(
                    r#"{"horizontal_pos":0,"vertical_pos":100}"#,
                ).unwrap();
                assert!(cfg.hud_use_work_area);
                let auto = OverlayRenderer::hud_position(&cfg, size, ppp);
                assert_eq!(auto.x, (left as f32 / ppp + 16.).round());
                assert_eq!(auto.y + size.y, ((top + height) as f32 / ppp - 16.).round());
                assert!(OverlayRenderer::hud_vertical_percent(&cfg, size, ppp) < 100.);
                cfg.hud_use_work_area = false;
                let saved = serde_json::to_string(&cfg).unwrap();
                let mut manual: OverlaySettings = serde_json::from_str(&saved).unwrap();
                let edge = OverlayRenderer::hud_position(&manual, size, ppp);
                assert_eq!(edge.x, 0.);
                assert_eq!(edge.y + size.y, (h as f32 / ppp).round());
                manual.horizontal_pos = 100.;
                assert_eq!(OverlayRenderer::hud_position(&manual, size, ppp).x + size.x,
                    (w as f32 / ppp).round());
            }
        }
    }

    #[test]
    fn full_hud_matches_compact_bottom_with_all_rows_visible() {
        let mut state = OverlayState::default();
        state.combos.clear();
        for btn in XboxButton::ALL {
            state.set_button(btn, true, 1.0, 0.0);
        }
        for height in [449.0_f32, 484.0] {
            for scale in [0.55, 1.0, 1.5] {
                let size = |hud_mode| OverlayRenderer::live_hud_size(
                    &OverlaySettings { hud_mode, hud_scale: scale, ..Default::default() },
                    &state,
                );
                let full = size(HudMode::Full);
                assert_eq!(full.y, (height * scale).round());
                assert_eq!(full, size(HudMode::Compact));
            }
            state.combos.push(crate::overlay_state::ComboHudEntry {
                buttons: vec![XboxButton::LB, XboxButton::RB],
                action_label: "Combo".into(),
                is_active: true,
                hold_progress: 0.0,
                show_hold_ring: false,
            });
        }
    }

    #[test]
    fn adaptive_hud_collapses_rows_and_keeps_bottom_anchor() {
        let mut cfg = OverlaySettings::default();
        cfg.hud_mode = HudMode::Adaptive;
        cfg.hud_scale = 1.0;
        let mut state = OverlayState::default();
        state.combos = vec![crate::overlay_state::ComboHudEntry {
            buttons: vec![XboxButton::A, XboxButton::RB],
            action_label: "Combo".into(),
            is_active: false,
            hold_progress: 0.0,
            show_hold_ring: false,
        }];
        for btn in XboxButton::ALL {
            state.set_button_meta(btn, "Unassigned", false);
        }
        state.set_button_meta(XboxButton::A, "Click", false);
        let small = OverlayRenderer::live_hud_size(&cfg, &state);
        state.set_button_meta(XboxButton::Start, "Menu", false);
        state.set_button_meta(XboxButton::DPadUp, "Up", false);
        state.set_button_meta(XboxButton::DPadDown, "Down", false);
        state.set_button(XboxButton::A, true, 1.0, 0.0);
        let large = OverlayRenderer::live_hud_size(&cfg, &state);
        assert_eq!(large.y - small.y, 28.0 + 30.0 + 11.0 + 24.0);
        let top = |size| OverlayRenderer::compute_overlay_position(0.0, 100.0, size, 1.0).y;
        assert!(top(small) > top(large));
        assert_eq!(top(small) + small.y, top(large) + large.y);
    }

    #[test]
    fn wheel_tracks_cursor_and_stays_on_its_monitor() {
        assert_eq!(wheel_side(50.0, 1080.0), 244.0);
        assert_eq!(wheel_side(200.0, 1080.0), 976.0);
        assert_eq!(wheel_side(200.0, 720.0), 720.0);
        let monitor = [-1920, 0, 1920, 1080];
        let (pos, anchor) = wheel_placement([-960, 900], monitor, 244.0, 1.5);
        assert_eq!(pos, Pos2::new(-762.0, 344.0));
        assert_eq!(anchor, Pos2::new(122.0, 244.0));
        let (pos, anchor) = wheel_placement([-2, 5], monitor, 244.0, 1.0);
        assert_eq!(pos, Pos2::new(-244.0, 29.0));
        assert_eq!(anchor.y, 0.0);
    }

    #[test]
    fn compact_hud_moves_down_when_pressed_rows_disappear() {
        let cfg = OverlaySettings {
            hud_mode: HudMode::Compact,
            hud_scale: 1.0,
            ..Default::default()
        };
        let mut state = OverlayState::default();
        state.set_button(XboxButton::A, true, 1.0, 0.0);
        state.set_button(XboxButton::Start, true, 1.0, 0.0);
        state.set_button(XboxButton::DPadRight, true, 1.0, 0.0);
        let large = OverlayRenderer::live_hud_size(&cfg, &state);
        state.set_button(XboxButton::Start, false, 0.0, 0.0);
        state.set_button(XboxButton::DPadRight, false, 0.0, 0.0);
        let small = OverlayRenderer::live_hud_size(&cfg, &state);
        let top = |size| OverlayRenderer::compute_overlay_position(0.0, 100.0, size, 1.0).y;
        assert_eq!(large.y - small.y, 28.0 + 30.0);
        assert_eq!(top(small) - top(large), 58.0);
    }

    #[test]
    #[cfg(windows)]
    fn transparent_overlays_composite_after_painting_labels() {
        let ctx = egui::Context::default();
        configure_gta6_fonts(&ctx);
        let state = OverlayState::default();
        for prompt in [false, true] {
            let output = ctx.run(Default::default(), |ctx| {
                if prompt {
                    render_cursor_hover_panel(ctx, &state, &HashMap::new(), 1., 0., false, 0., false);
                } else {
                    render_main_hud_panel(ctx, &state, &HashMap::new(), 1., HudMode::Full, 0., false);
                }
            });
            let mut callbacks = 0;
            let mut outlined = false;
            for shape in output.shapes {
                match shape.shape {
                    egui::Shape::Callback(_) => callbacks += 1,
                    egui::Shape::Text(label) => {
                        assert_eq!(callbacks, 1);
                        outlined |= label.override_text_color.is_some();
                    }
                    _ => {}
                }
            }
            assert!(outlined);
            assert_eq!(callbacks, 2);
        }
    }

    #[test]
    fn hud_renders_all_modes_and_compact_omits_idle_rows() {
        let ctx = egui::Context::default();
        configure_gta6_fonts(&ctx);
        let mut state = OverlayState::default();
        state.set_button(XboxButton::A, true, 1.0, 0.0);
        let mut full = 0;
        for mode in [HudMode::Full, HudMode::Compact, HudMode::Adaptive,
            HudMode::AutoHide, HudMode::OnDemand] {
            let output = ctx.run(Default::default(), |ctx| {
                render_main_hud_panel(ctx, &state, &HashMap::new(), 0.9, mode, 0.0, false);
            });
            assert!(!output.shapes.is_empty());
            if mode == HudMode::Full { full = output.shapes.len(); }
            if mode == HudMode::Compact { assert!(output.shapes.len() < full); }
        }
    }

    #[test]
    fn smart_modes_respect_activity_and_manual_visibility() {
        let mut cfg = OverlaySettings::default();
        let mut state = OverlayState::default();
        cfg.hud_mode = HudMode::AutoHide;
        state.last_input = Instant::now() - Duration::from_secs(5);
        assert!(!show_hud(&state, &cfg));
        state.last_input = Instant::now();
        assert!(show_hud(&state, &cfg));
        cfg.hud_mode = HudMode::Compact;
        assert!(!show_hud(&state, &cfg));
        state.set_button(XboxButton::A, true, 1.0, 0.0);
        assert!(show_hud(&state, &cfg));
        cfg.hud_mode = HudMode::OnDemand;
        assert!(!show_hud(&state, &cfg));
        state.set_button(cfg.demand_button, true, 1.0, 0.0);
        assert!(show_hud(&state, &cfg));
        state.visible = false;
        assert!(!show_hud(&state, &cfg));
    }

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
