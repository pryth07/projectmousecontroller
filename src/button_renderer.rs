use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::overlay_state::{DPadState, XboxButton};

/// GTA 6 / HUD color palette.
pub const COLOR_BASE_WHITE: Color32 = Color32::from_rgb(0xFC, 0xFC, 0xFC);
pub const COLOR_PRESSED_GRAY: Color32 = Color32::from_rgb(0x7A, 0x7A, 0x7A);
pub const COLOR_OUTLINE_DARK: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const COLOR_RING_TRACK: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x4A);
pub const COLOR_TEXT_WHITE: Color32 = Color32::from_rgb(0xFC, 0xFC, 0xFC);

/// Smooth linear interpolation between two colors with global overlay fade alpha applied.
pub fn lerp_color_alpha(a: Color32, b: Color32, t: f32, global_alpha: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let alpha = global_alpha.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    let al = ((a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) * alpha).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

pub fn with_alpha(c: Color32, global_alpha: f32) -> Color32 {
    let a = ((c.a() as f32) * global_alpha.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Draw crisp GTA-6 style HUD text with a tight dark outline/drop shadow for high readability.
pub fn draw_shadowed_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    text_color: Color32,
    global_alpha: f32,
) {
    let shadow_alpha = (225.0 * global_alpha.clamp(0.0, 1.0)).round() as u8;
    let shadow = Color32::from_rgba_unmultiplied(0x0A, 0x0A, 0x0A, shadow_alpha);

    for offset in [
        Vec2::new(1.1, 1.1),
        Vec2::new(-0.9, 0.9),
        Vec2::new(0.9, -0.9),
        Vec2::new(-0.9, -0.9),
        Vec2::new(0.0, 1.4),
    ] {
        painter.text(pos + offset, align, text, font.clone(), shadow);
    }
    painter.text(pos, align, text, font, with_alpha(text_color, global_alpha));
}

/// Draw GTA-6 style outer circular hold-progress track + active `#FCFCFC` arc (`#141414` bordered).
/// Only drawn when `show_hold_ring` is enabled for the button's function.
pub fn draw_gta6_circular_hold_ring(
    painter: &Painter,
    center: Pos2,
    ring_radius: f32,
    progress: f32,
    global_alpha: f32,
) {
    let progress = progress.clamp(0.0, 1.0);
    if global_alpha <= 0.01 {
        return;
    }

    let dark = with_alpha(COLOR_OUTLINE_DARK, global_alpha);
    let track = with_alpha(COLOR_RING_TRACK, global_alpha * 0.88);
    let white = with_alpha(COLOR_BASE_WHITE, global_alpha);

    // Full circular track backing (outer dark stroke + gray track, just like GTA 6 "Y PICK UP")
    painter.circle_stroke(center, ring_radius, Stroke::new(5.6_f32, dark));
    painter.circle_stroke(center, ring_radius, Stroke::new(3.2_f32, track));

    if progress <= 0.005 {
        return;
    }

    let steps = ((progress * 56.0).ceil() as usize).max(4);
    let start_angle = -FRAC_PI_2;
    let sweep = progress * TAU;

    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let frac = i as f32 / steps as f32;
        let angle = start_angle + sweep * frac;
        points.push(Pos2::new(
            center.x + ring_radius * angle.cos(),
            center.y + ring_radius * angle.sin(),
        ));
    }

    painter.add(Shape::line(points.clone(), Stroke::new(3.2_f32, white)));
    if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
        painter.circle_filled(first, 1.6, white);
        painter.circle_filled(last, 1.6, white);
    }
}

/// Draw hold-progress perimeter track around rectangular bumpers/triggers when applicable.
pub fn draw_rect_hold_ring(
    painter: &Painter,
    rect: Rect,
    corner_radius: CornerRadius,
    progress: f32,
    global_alpha: f32,
) {
    let progress = progress.clamp(0.0, 1.0);
    if global_alpha <= 0.01 {
        return;
    }

    let expanded = rect.expand(4.0);
    let dark = with_alpha(COLOR_OUTLINE_DARK, global_alpha);
    let track = with_alpha(COLOR_RING_TRACK, global_alpha * 0.88);
    let white = with_alpha(COLOR_BASE_WHITE, global_alpha);

    let cr = CornerRadius {
        nw: corner_radius.nw.saturating_add(4),
        ne: corner_radius.ne.saturating_add(4),
        sw: corner_radius.sw.saturating_add(2),
        se: corner_radius.se.saturating_add(2),
    };
    painter.rect_stroke(expanded, cr, Stroke::new(5.2_f32, dark), StrokeKind::Middle);
    painter.rect_stroke(expanded, cr, Stroke::new(2.8_f32, track), StrokeKind::Middle);

    if progress <= 0.005 {
        return;
    }

    let r = (cr.nw as f32).min(expanded.width() * 0.5).min(expanded.height() * 0.5);
    let w = expanded.width();
    let h = expanded.height();
    let straight_h = (w - 2.0 * r).max(0.0);
    let straight_v = (h - 2.0 * r).max(0.0);
    let arc_len = FRAC_PI_2 * r;
    let total_len = 2.0 * straight_h + 2.0 * straight_v + 4.0 * arc_len;
    if total_len <= 1.0 {
        return;
    }

    let target_len = total_len * progress;
    let steps = ((progress * 56.0).ceil() as usize).max(6);
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let d = target_len * (i as f32 / steps as f32);
        points.push(sample_rounded_rect_perimeter(expanded, r, d, straight_h, straight_v, arc_len));
    }

    painter.add(Shape::line(points.clone(), Stroke::new(2.8_f32, white)));
    if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
        painter.circle_filled(first, 1.4, white);
        painter.circle_filled(last, 1.4, white);
    }
}

fn sample_rounded_rect_perimeter(
    rect: Rect,
    r: f32,
    mut d: f32,
    straight_h: f32,
    straight_v: f32,
    arc_len: f32,
) -> Pos2 {
    let half_top = straight_h * 0.5;
    if d <= half_top {
        return Pos2::new(rect.center().x + d, rect.top());
    }
    d -= half_top;

    if d <= arc_len && r > 0.0 {
        let a = -FRAC_PI_2 + (d / arc_len) * FRAC_PI_2;
        let c = Pos2::new(rect.right() - r, rect.top() + r);
        return Pos2::new(c.x + r * a.cos(), c.y + r * a.sin());
    }
    d -= arc_len;

    if d <= straight_v {
        return Pos2::new(rect.right(), rect.top() + r + d);
    }
    d -= straight_v;

    if d <= arc_len && r > 0.0 {
        let a = (d / arc_len) * FRAC_PI_2;
        let c = Pos2::new(rect.right() - r, rect.bottom() - r);
        return Pos2::new(c.x + r * a.cos(), c.y + r * a.sin());
    }
    d -= arc_len;

    if d <= straight_h {
        return Pos2::new(rect.right() - r - d, rect.bottom());
    }
    d -= straight_h;

    if d <= arc_len && r > 0.0 {
        let a = FRAC_PI_2 + (d / arc_len) * FRAC_PI_2;
        let c = Pos2::new(rect.left() + r, rect.bottom() - r);
        return Pos2::new(c.x + r * a.cos(), c.y + r * a.sin());
    }
    d -= arc_len;

    if d <= straight_v {
        return Pos2::new(rect.left(), rect.bottom() - r - d);
    }
    d -= straight_v;

    if d <= arc_len && r > 0.0 {
        let a = std::f32::consts::PI + (d / arc_len) * FRAC_PI_2;
        let c = Pos2::new(rect.left() + r, rect.top() + r);
        return Pos2::new(c.x + r * a.cos(), c.y + r * a.sin());
    }
    d -= arc_len;

    Pos2::new((rect.left() + r + d).min(rect.center().x), rect.top())
}

/// Visual parameters for rendering a single button icon.
pub struct ButtonDrawParams {
    pub press_anim: f32,
    pub analog_value: f32,
    pub hold_progress: f32,
    pub show_hold_ring: bool,
    pub global_alpha: f32,
}

/// Render any Xbox button procedurally in GTA 6 HUD style inside `slot_rect`.
pub fn draw_xbox_button(
    painter: &Painter,
    button: XboxButton,
    slot_rect: Rect,
    params: &ButtonDrawParams,
) {
    if params.global_alpha <= 0.01 {
        return;
    }

    let press = params.press_anim.clamp(0.0, 1.0);
    let scale = 1.0 - 0.10 * press;
    let center = slot_rect.center();

    let color_t = match button {
        XboxButton::LT | XboxButton::RT => press.max(params.analog_value.clamp(0.0, 1.0)),
        _ => press,
    };

    let fill = lerp_color_alpha(COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, color_t, params.global_alpha);
    let outline_color = with_alpha(COLOR_OUTLINE_DARK, params.global_alpha);
    let symbol_color = with_alpha(COLOR_OUTLINE_DARK, params.global_alpha);
    let stroke = Stroke::new(1.5_f32, outline_color);

    let should_draw_ring = params.show_hold_ring && (params.hold_progress > 0.0 || press > 0.05);

    match button {
        XboxButton::A | XboxButton::B | XboxButton::X | XboxButton::Y => {
            let base_r = (slot_rect.width().min(slot_rect.height()) * 0.37).min(13.5);
            let r = base_r * scale;

            if should_draw_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 4.4,
                    params.hold_progress,
                    params.global_alpha,
                );
            }

            painter.circle(center, r, fill, stroke);
            let label = match button {
                XboxButton::A => "A",
                XboxButton::B => "B",
                XboxButton::X => "X",
                XboxButton::Y => "Y",
                _ => "",
            };
            painter.text(
                center + Vec2::new(0.0, 0.4),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(13.0 * scale),
                symbol_color,
            );
        }

        XboxButton::LS | XboxButton::RS => {
            let base_r = (slot_rect.width().min(slot_rect.height()) * 0.37).min(13.5);
            let r = base_r * scale;

            if should_draw_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 4.4,
                    params.hold_progress,
                    params.global_alpha,
                );
            }

            painter.circle(center, r, fill, stroke);
            let label = if button == XboxButton::LS { "LS" } else { "RS" };

            let text_y_offset = -2.0 * press;
            painter.text(
                center + Vec2::new(0.0, text_y_offset),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.2 * scale),
                symbol_color,
            );

            if press > 0.05 {
                let arrow_col = with_alpha(COLOR_OUTLINE_DARK, params.global_alpha * press);
                let arrow_y = center.y + r * 0.44;
                let half_w = 3.0 * scale;
                let tip_y = arrow_y + 2.5 * scale;
                painter.add(Shape::line(
                    vec![
                        Pos2::new(center.x - half_w, arrow_y),
                        Pos2::new(center.x, tip_y),
                        Pos2::new(center.x + half_w, arrow_y),
                    ],
                    Stroke::new(1.5_f32, arrow_col),
                ));
            }
        }

        XboxButton::LT | XboxButton::RT => {
            // GTA 6 trigger silhouette: flat bottom, generously rounded top corners (like L2 in ref)
            let base_size = Vec2::new(24.0, 21.0);
            let scaled_size = base_size * scale;
            let rect = Rect::from_center_size(center, scaled_size);
            let cr = CornerRadius {
                nw: (8.0 * scale).round() as u8,
                ne: (8.0 * scale).round() as u8,
                sw: (2.5 * scale).round() as u8,
                se: (2.5 * scale).round() as u8,
            };

            if should_draw_ring {
                draw_rect_hold_ring(
                    painter,
                    Rect::from_center_size(center, base_size),
                    CornerRadius { nw: 8, ne: 8, sw: 3, se: 3 },
                    params.hold_progress,
                    params.global_alpha,
                );
            }

            painter.rect(rect, cr, fill, stroke, StrokeKind::Middle);

            if params.analog_value > 0.02 {
                let bar_w = (rect.width() - 6.0) * params.analog_value.clamp(0.0, 1.0);
                let bar_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + 3.0, rect.bottom() - 3.3),
                    Vec2::new(bar_w.max(1.5), 1.8),
                );
                painter.rect_filled(bar_rect, CornerRadius::same(1), symbol_color);
            }

            let label = if button == XboxButton::LT { "LT" } else { "RT" };
            painter.text(
                center + Vec2::new(0.0, -0.4),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.0 * scale),
                symbol_color,
            );
        }

        XboxButton::LB | XboxButton::RB => {
            let base_size = Vec2::new(30.0, 17.5);
            let scaled_size = base_size * scale;
            let rect = Rect::from_center_size(center, scaled_size);
            let cr = CornerRadius {
                nw: (6.0 * scale).round() as u8,
                ne: (6.0 * scale).round() as u8,
                sw: (3.0 * scale).round() as u8,
                se: (3.0 * scale).round() as u8,
            };

            if should_draw_ring {
                draw_rect_hold_ring(
                    painter,
                    Rect::from_center_size(center, base_size),
                    CornerRadius { nw: 6, ne: 6, sw: 3, se: 3 },
                    params.hold_progress,
                    params.global_alpha,
                );
            }

            painter.rect(rect, cr, fill, stroke, StrokeKind::Middle);
            let label = if button == XboxButton::LB { "LB" } else { "RB" };
            painter.text(
                center,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.5 * scale),
                symbol_color,
            );
        }

        XboxButton::Start => {
            let base_r = (slot_rect.width().min(slot_rect.height()) * 0.36).min(13.0);
            let r = base_r * scale;

            if should_draw_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 4.4,
                    params.hold_progress,
                    params.global_alpha,
                );
            }

            painter.circle(center, r, fill, stroke);
            let half_w = r * 0.45;
            let bar_stroke = Stroke::new(1.6_f32 * scale, symbol_color);
            for dy in [-3.1 * scale, 0.0, 3.1 * scale] {
                painter.line_segment(
                    [
                        Pos2::new(center.x - half_w, center.y + dy),
                        Pos2::new(center.x + half_w, center.y + dy),
                    ],
                    bar_stroke,
                );
            }
        }

        XboxButton::Select => {
            let base_r = (slot_rect.width().min(slot_rect.height()) * 0.36).min(13.0);
            let r = base_r * scale;

            if should_draw_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 4.4,
                    params.hold_progress,
                    params.global_alpha,
                );
            }

            painter.circle(center, r, fill, stroke);
            let box_size = Vec2::new(6.4 * scale, 5.2 * scale);
            let back_rect = Rect::from_center_size(
                center + Vec2::new(-1.6 * scale, -1.5 * scale),
                box_size,
            );
            let front_rect = Rect::from_center_size(
                center + Vec2::new(1.6 * scale, 1.5 * scale),
                box_size,
            );
            let icon_stroke = Stroke::new(1.3_f32 * scale, symbol_color);

            painter.rect_stroke(back_rect, CornerRadius::same(1), icon_stroke, StrokeKind::Middle);
            painter.rect(front_rect, CornerRadius::same(1), fill, icon_stroke, StrokeKind::Middle);
        }

        XboxButton::DPadUp
        | XboxButton::DPadDown
        | XboxButton::DPadLeft
        | XboxButton::DPadRight => {
            let mut single = DPadState::default();
            match button {
                XboxButton::DPadUp => single.up.is_pressed = press > 0.5,
                XboxButton::DPadDown => single.down.is_pressed = press > 0.5,
                XboxButton::DPadLeft => single.left.is_pressed = press > 0.5,
                XboxButton::DPadRight => single.right.is_pressed = press > 0.5,
                _ => {}
            }
            draw_dpad_cluster(
                painter,
                slot_rect,
                &single,
                [
                    if button == XboxButton::DPadUp { press } else { 0.0 },
                    if button == XboxButton::DPadDown { press } else { 0.0 },
                    if button == XboxButton::DPadLeft { press } else { 0.0 },
                    if button == XboxButton::DPadRight { press } else { 0.0 },
                ],
                params.hold_progress,
                params.show_hold_ring,
                params.global_alpha,
            );
        }
    }
}

/// Render the full 4-way `+` D-Pad cluster with `#FCFCFC` fill, `#141414` 1.5px outline,
/// dark highlight on pressed arms, and conditional hold ring.
pub fn draw_dpad_cluster(
    painter: &Painter,
    slot_rect: Rect,
    _dpad: &DPadState,
    arm_press: [f32; 4],
    hold_progress: f32,
    show_hold_ring: bool,
    global_alpha: f32,
) {
    if global_alpha <= 0.01 {
        return;
    }

    let max_press = arm_press.iter().copied().fold(0.0f32, f32::max).clamp(0.0, 1.0);
    let scale = 1.0 - 0.09 * max_press;
    let center = slot_rect.center();

    let base_r = (slot_rect.width().min(slot_rect.height()) * 0.39).min(14.5);
    let r = base_r * scale;
    let w = r * 0.37;

    if show_hold_ring && (hold_progress > 0.0 || max_press > 0.05) {
        draw_gta6_circular_hold_ring(painter, center, base_r + 4.4, hold_progress, global_alpha);
    }

    let base_white = with_alpha(COLOR_BASE_WHITE, global_alpha);
    let outline_dark = with_alpha(COLOR_OUTLINE_DARK, global_alpha);

    let horiz = Rect::from_center_size(center, Vec2::new(r * 2.0, w * 2.0));
    let vert = Rect::from_center_size(center, Vec2::new(w * 2.0, r * 2.0));
    painter.rect_filled(horiz, CornerRadius::same(1), base_white);
    painter.rect_filled(vert, CornerRadius::same(1), base_white);

    let arm_rects = [
        Rect::from_min_max(Pos2::new(center.x - w, center.y - r), Pos2::new(center.x + w, center.y - w)),
        Rect::from_min_max(Pos2::new(center.x - w, center.y + w), Pos2::new(center.x + w, center.y + r)),
        Rect::from_min_max(Pos2::new(center.x - r, center.y - w), Pos2::new(center.x - w, center.y + w)),
        Rect::from_min_max(Pos2::new(center.x + w, center.y - w), Pos2::new(center.x + r, center.y + w)),
    ];

    for (idx, &p) in arm_press.iter().enumerate() {
        if p > 0.02 {
            let arm_fill =
                lerp_color_alpha(COLOR_BASE_WHITE, COLOR_PRESSED_GRAY, p, global_alpha);
            painter.rect_filled(arm_rects[idx], CornerRadius::ZERO, arm_fill);

            let ac = arm_rects[idx].center();
            let arrow_col = with_alpha(COLOR_OUTLINE_DARK, global_alpha * p.clamp(0.0, 1.0));
            let s = 2.4 * scale;
            let pts = match idx {
                0 => vec![
                    Pos2::new(ac.x, ac.y - s),
                    Pos2::new(ac.x + s, ac.y + s * 0.7),
                    Pos2::new(ac.x - s, ac.y + s * 0.7),
                ],
                1 => vec![
                    Pos2::new(ac.x, ac.y + s),
                    Pos2::new(ac.x + s, ac.y - s * 0.7),
                    Pos2::new(ac.x - s, ac.y - s * 0.7),
                ],
                2 => vec![
                    Pos2::new(ac.x - s, ac.y),
                    Pos2::new(ac.x + s * 0.7, ac.y - s),
                    Pos2::new(ac.x + s * 0.7, ac.y + s),
                ],
                _ => vec![
                    Pos2::new(ac.x + s, ac.y),
                    Pos2::new(ac.x - s * 0.7, ac.y - s),
                    Pos2::new(ac.x - s * 0.7, ac.y + s),
                ],
            };
            painter.add(Shape::convex_polygon(pts, arrow_col, Stroke::NONE));
        }
    }

    let contour = vec![
        Pos2::new(center.x - w, center.y - r),
        Pos2::new(center.x + w, center.y - r),
        Pos2::new(center.x + w, center.y - w),
        Pos2::new(center.x + r, center.y - w),
        Pos2::new(center.x + r, center.y + w),
        Pos2::new(center.x + w, center.y + w),
        Pos2::new(center.x + w, center.y + r),
        Pos2::new(center.x - w, center.y + r),
        Pos2::new(center.x - w, center.y + w),
        Pos2::new(center.x - r, center.y + w),
        Pos2::new(center.x - r, center.y - w),
        Pos2::new(center.x - w, center.y - w),
    ];
    painter.add(Shape::closed_line(contour, Stroke::new(1.5_f32, outline_dark)));
}
