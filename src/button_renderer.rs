use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, OnceLock};

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Galley, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextFormat, Ui, Vec2,
};

use crate::overlay_state::{DPadState, XboxButton};

/// Core GTA 6 Action Prompt & Vice Plum palette (3 core + 1 accent).
pub const COLOR_BASE_WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const COLOR_DETAIL_DARK: Color32 = Color32::from_rgb(0x2A, 0x1A, 0x2C);
pub const COLOR_PLUM_DEEP: Color32 = Color32::from_rgb(0x18, 0x0E, 0x1A);
pub const COLOR_PLUM_SURFACE: Color32 = Color32::from_rgb(0x23, 0x15, 0x26);
pub const COLOR_PLUM_ELEVATED: Color32 = Color32::from_rgb(0x2F, 0x1D, 0x33);
pub const COLOR_PLUM_BORDER: Color32 = Color32::from_rgb(0x4D, 0x33, 0x52);
pub const COLOR_TEXT_WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const COLOR_TEXT_MUTED: Color32 = Color32::from_rgb(0xC7, 0xB8, 0xCC);
pub const COLOR_PRESSED_GRAY: Color32 = Color32::from_rgb(0xB8, 0xA6, 0xBE);
pub const COLOR_ACCENT_AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);

const CONDENSED_FAMILY_NAME: &str = "condensed";

static CACHED_FONTS: OnceLock<FontDefinitions> = OnceLock::new();

pub fn condensed_font_family() -> FontFamily {
    FontFamily::Name(CONDENSED_FAMILY_NAME.into())
}

pub fn condensed_font_id(size: f32) -> FontId {
    FontId::new(size, condensed_font_family())
}

fn active_condensed_font_id(painter: &Painter, size: f32) -> FontId {
    let has_condensed = painter.ctx().fonts(|f| f.families().contains(&condensed_font_family()));
    if has_condensed {
        condensed_font_id(size)
    } else {
        FontId::proportional(size)
    }
}

fn build_gta6_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    let condensed_candidates = [
        r"C:\Windows\Fonts\ARIALNB.TTF",
        r"C:\Windows\Fonts\bahnschrift.ttf",
    ];
    let mut condensed_loaded = false;
    for path in condensed_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("gta_condensed".to_owned(), Arc::new(FontData::from_owned(bytes)));
            let mut chain = vec!["gta_condensed".to_owned()];
            if let Some(default_prop) = fonts.families.get(&FontFamily::Proportional) {
                chain.extend(default_prop.iter().cloned());
            }
            fonts.families.insert(condensed_font_family(), chain);
            condensed_loaded = true;
            break;
        }
    }

    if !condensed_loaded {
        let fallback = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts.families.insert(condensed_font_family(), fallback);
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("win_segoe".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.insert(0, "win_segoe".to_owned());
        }
    }

    fonts
}

/// Loads Windows condensed bold typeface (`ARIALNB.TTF`) for authentic GTA 6 action prompt
/// headings/labels, while preserving clean `Segoe UI` fallback for body controls.
pub fn configure_gta6_fonts(ctx: &egui::Context) {
    let already_applied = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::new("gta6_fonts_applied")))
        .unwrap_or(false);
    if already_applied {
        return;
    }

    let fonts = CACHED_FONTS.get_or_init(build_gta6_font_definitions).clone();
    ctx.set_fonts(fonts);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("gta6_fonts_applied"), true));
}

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

/// Layouts uppercase condensed sans-serif text with `0.03em` letter spacing and zero shadow.
pub fn layout_condensed_label(
    painter: &Painter,
    text: &str,
    font_size: f32,
    color: Color32,
    global_alpha: f32,
) -> Arc<Galley> {
    let upper = text.to_ascii_uppercase();
    let mut job = LayoutJob::default();
    job.append(
        &upper,
        0.0,
        TextFormat {
            font_id: active_condensed_font_id(painter, font_size),
            extra_letter_spacing: font_size * 0.03,
            color: with_alpha(color, global_alpha),
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

/// Draws crisp condensed uppercase text with `0.03em` letter-spacing and NO text shadow.
pub fn draw_condensed_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font_size: f32,
    color: Color32,
    global_alpha: f32,
) -> Rect {
    let galley = layout_condensed_label(painter, text, font_size, color, global_alpha);
    let draw_pos = align.anchor_size(pos, galley.size()).min;
    let bounds = Rect::from_min_size(draw_pos, galley.size());
    painter.galley(draw_pos, galley, with_alpha(color, global_alpha));
    bounds
}

/// Draws the transparent white double-ring outline used on Active / Highlighted buttons
/// (matching `L2` and `R3` in the GTA 6 reference layout).
pub fn draw_circular_double_ring(
    painter: &Painter,
    center: Pos2,
    base_radius: f32,
    global_alpha: f32,
) {
    if global_alpha <= 0.01 {
        return;
    }
    let inner_col = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 210), global_alpha);
    let outer_col = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 95), global_alpha);
    painter.circle_stroke(center, base_radius + 3.0, Stroke::new(1.3_f32, inner_col));
    painter.circle_stroke(center, base_radius + 6.0, Stroke::new(1.1_f32, outer_col));
}

pub fn draw_rect_double_ring(
    painter: &Painter,
    rect: Rect,
    corner_radius: CornerRadius,
    global_alpha: f32,
) {
    if global_alpha <= 0.01 {
        return;
    }
    let inner_col = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 210), global_alpha);
    let outer_col = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 95), global_alpha);

    let cr1 = CornerRadius {
        nw: corner_radius.nw.saturating_add(3),
        ne: corner_radius.ne.saturating_add(3),
        sw: corner_radius.sw.saturating_add(3),
        se: corner_radius.se.saturating_add(3),
    };
    let cr2 = CornerRadius {
        nw: corner_radius.nw.saturating_add(6),
        ne: corner_radius.ne.saturating_add(6),
        sw: corner_radius.sw.saturating_add(6),
        se: corner_radius.se.saturating_add(6),
    };

    painter.rect_stroke(rect.expand(3.0), cr1, Stroke::new(1.3_f32, inner_col), StrokeKind::Middle);
    painter.rect_stroke(rect.expand(6.0), cr2, Stroke::new(1.1_f32, outer_col), StrokeKind::Middle);
}

/// Draws a clockwise circular loading-progress hold ring around a badge.
/// Sweeps smoothly from 12 o'clock (`0.0`) to a full circle (`1.0`), and disappears when cancelled/released.
pub fn draw_gta6_circular_hold_ring(
    painter: &Painter,
    center: Pos2,
    ring_radius: f32,
    progress: f32,
    _spin_angle_rad: f32,
    global_alpha: f32,
) {
    let progress = progress.clamp(0.0, 1.0);
    if global_alpha <= 0.01 || progress <= 0.005 {
        return;
    }

    let track = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 70), global_alpha);
    let white = with_alpha(COLOR_BASE_WHITE, global_alpha);
    let stroke_w = (ring_radius * 0.17).clamp(1.8, 3.0);

    painter.circle_stroke(center, ring_radius, Stroke::new(stroke_w * 0.85, track));

    let sweep = progress * TAU;
    let steps = ((progress * 56.0).ceil() as usize).max(6);
    let start_angle = -FRAC_PI_2;

    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let frac = i as f32 / steps as f32;
        let angle = start_angle + sweep * frac;
        points.push(Pos2::new(
            center.x + ring_radius * angle.cos(),
            center.y + ring_radius * angle.sin(),
        ));
    }

    painter.add(Shape::line(points.clone(), Stroke::new(stroke_w, white)));
    if progress < 0.995 {
        if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
            painter.circle_filled(first, stroke_w * 0.5, white);
            painter.circle_filled(last, stroke_w * 0.5, white);
        }
    }
}

/// Draws a clockwise perimeter loading-progress track around rectangular bumpers/triggers.
pub fn draw_rect_hold_ring(
    painter: &Painter,
    rect: Rect,
    corner_radius: CornerRadius,
    progress: f32,
    _spin_angle_rad: f32,
    global_alpha: f32,
) {
    let progress = progress.clamp(0.0, 1.0);
    if global_alpha <= 0.01 || progress <= 0.005 {
        return;
    }

    let expanded = rect.expand(3.5);
    let track = with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 70), global_alpha);
    let white = with_alpha(COLOR_BASE_WHITE, global_alpha);

    let cr = CornerRadius {
        nw: corner_radius.nw.saturating_add(4),
        ne: corner_radius.ne.saturating_add(4),
        sw: corner_radius.sw.saturating_add(3),
        se: corner_radius.se.saturating_add(3),
    };
    painter.rect_stroke(expanded, cr, Stroke::new(2.0_f32, track), StrokeKind::Middle);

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

    let sweep_len = total_len * progress;
    let steps = ((progress * 56.0).ceil() as usize).max(6);
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let d = sweep_len * (i as f32 / steps as f32);
        points.push(sample_rounded_rect_perimeter(expanded, r, d, straight_h, straight_v, arc_len));
    }

    painter.add(Shape::line(points, Stroke::new(2.4_f32, white)));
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

/// Visual parameters for rendering a single GTA 6 flat rounded monochrome button icon.
#[derive(Debug, Clone, Copy)]
pub struct ButtonDrawParams {
    pub press_anim: f32,
    pub analog_value: f32,
    pub hold_progress: f32,
    pub show_hold_ring: bool,
    pub spin_angle_rad: f32,
    pub active_double_ring: bool,
    pub inverted: bool,
    pub global_alpha: f32,
}

impl Default for ButtonDrawParams {
    fn default() -> Self {
        Self {
            press_anim: 0.0,
            analog_value: 0.0,
            hold_progress: 0.0,
            show_hold_ring: false,
            spin_angle_rad: 0.0,
            active_double_ring: false,
            inverted: false,
            global_alpha: 1.0,
        }
    }
}

/// Renders an Xbox button badge in GTA 6 flat monochrome vector style (`24px-28px`):
/// solid `#FFFFFF` shape with rounded corners and thin `#2A1A2C` internal detail lines
/// (or inverted `#2A1A2C` fill with `#FFFFFF` lines when hovered).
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
    let scale = 1.0 - 0.08 * press;
    let center = slot_rect.center();

    let (base_fill, detail_ink) = if params.inverted {
        (COLOR_DETAIL_DARK, COLOR_BASE_WHITE)
    } else {
        (COLOR_BASE_WHITE, COLOR_DETAIL_DARK)
    };

    let fill = with_alpha(base_fill, params.global_alpha);
    let symbol_color = with_alpha(detail_ink, params.global_alpha);
    let rim_stroke = Stroke::new(1.2_f32, symbol_color);
    let should_draw_hold_ring = params.show_hold_ring && params.hold_progress > 0.005;

    let icon_dim = slot_rect.width().min(slot_rect.height()).clamp(14.0, 38.0);
    let unit = icon_dim / 26.0;

    match button {
        XboxButton::A | XboxButton::B | XboxButton::X | XboxButton::Y => {
            let base_r = icon_dim * 0.45;
            let r = base_r * scale;

            if should_draw_hold_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 3.8 * unit,
                    params.hold_progress,
                    params.spin_angle_rad,
                    params.global_alpha,
                );
            } else if params.active_double_ring {
                draw_circular_double_ring(painter, center, base_r, params.global_alpha);
            }

            painter.circle_filled(center, r, fill);
            painter.circle_stroke(center, r, rim_stroke);

            let label = match button {
                XboxButton::A => "A",
                XboxButton::B => "B",
                XboxButton::X => "X",
                XboxButton::Y => "Y",
                _ => "",
            };
            painter.text(
                center + Vec2::new(0.0, 0.5 * unit),
                Align2::CENTER_CENTER,
                label,
                active_condensed_font_id(painter, 14.5 * unit * scale),
                symbol_color,
            );
        }

        XboxButton::LS | XboxButton::RS => {
            let base_r = icon_dim * 0.45;
            let r = base_r * scale;

            if should_draw_hold_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 3.8 * unit,
                    params.hold_progress,
                    params.spin_angle_rad,
                    params.global_alpha,
                );
            } else if params.active_double_ring {
                draw_circular_double_ring(painter, center, base_r, params.global_alpha);
            }

            painter.circle_filled(center, r, fill);
            painter.circle_stroke(center, r, rim_stroke);
            // Thin inner ring echo like L3/R3 stick cap detail
            painter.circle_stroke(
                center,
                r * 0.78,
                Stroke::new(1.0_f32, with_alpha(detail_ink, params.global_alpha * 0.35)),
            );

            let label = if button == XboxButton::LS { "LS" } else { "RS" };
            painter.text(
                center + Vec2::new(0.0, 0.4 * unit),
                Align2::CENTER_CENTER,
                label,
                active_condensed_font_id(painter, 11.5 * unit * scale),
                symbol_color,
            );
        }

        XboxButton::LT | XboxButton::RT => {
            let base_size = Vec2::new(24.0 * unit, 21.0 * unit);
            let scaled_size = base_size * scale;
            let rect = Rect::from_center_size(center, scaled_size);
            let cr = CornerRadius {
                nw: (7.5 * unit * scale).round() as u8,
                ne: (7.5 * unit * scale).round() as u8,
                sw: (3.0 * unit * scale).round() as u8,
                se: (3.0 * unit * scale).round() as u8,
            };

            if should_draw_hold_ring {
                draw_rect_hold_ring(
                    painter,
                    Rect::from_center_size(center, base_size),
                    CornerRadius { nw: 8, ne: 8, sw: 3, se: 3 },
                    params.hold_progress,
                    params.spin_angle_rad,
                    params.global_alpha,
                );
            } else if params.active_double_ring {
                draw_rect_double_ring(
                    painter,
                    Rect::from_center_size(center, base_size),
                    CornerRadius { nw: 8, ne: 8, sw: 3, se: 3 },
                    params.global_alpha,
                );
            }

            painter.rect(rect, cr, fill, rim_stroke, StrokeKind::Middle);

            if params.analog_value > 0.02 {
                let bar_w = (rect.width() - 6.0 * unit) * params.analog_value.clamp(0.0, 1.0);
                let bar_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + 3.0 * unit, rect.bottom() - 3.4 * unit),
                    Vec2::new(bar_w.max(2.0), 1.8 * unit),
                );
                painter.rect_filled(bar_rect, CornerRadius::same(1), symbol_color);
            }

            let label = if button == XboxButton::LT { "LT" } else { "RT" };
            painter.text(
                center + Vec2::new(0.0, -0.3 * unit),
                Align2::CENTER_CENTER,
                label,
                active_condensed_font_id(painter, 11.5 * unit * scale),
                symbol_color,
            );
        }

        XboxButton::LB | XboxButton::RB => {
            let base_size = Vec2::new(26.5 * unit, 17.5 * unit);
            let scaled_size = base_size * scale;
            let rect = Rect::from_center_size(center, scaled_size);
            let cr = CornerRadius {
                nw: (6.0 * unit * scale).round() as u8,
                ne: (6.0 * unit * scale).round() as u8,
                sw: (3.0 * unit * scale).round() as u8,
                se: (3.0 * unit * scale).round() as u8,
            };

            if should_draw_hold_ring {
                draw_rect_hold_ring(
                    painter,
                    Rect::from_center_size(center, base_size),
                    CornerRadius { nw: 6, ne: 6, sw: 3, se: 3 },
                    params.hold_progress,
                    params.spin_angle_rad,
                    params.global_alpha,
                );
            } else if params.active_double_ring {
                draw_rect_double_ring(
                    painter,
                    Rect::from_center_size(center, base_size),
                    CornerRadius { nw: 6, ne: 6, sw: 3, se: 3 },
                    params.global_alpha,
                );
            }

            painter.rect(rect, cr, fill, rim_stroke, StrokeKind::Middle);
            let label = if button == XboxButton::LB { "LB" } else { "RB" };
            painter.text(
                center + Vec2::new(0.0, 0.3 * unit),
                Align2::CENTER_CENTER,
                label,
                active_condensed_font_id(painter, 11.5 * unit * scale),
                symbol_color,
            );
        }

        XboxButton::Start => {
            let base_r = icon_dim * 0.44;
            let r = base_r * scale;

            if should_draw_hold_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 3.8 * unit,
                    params.hold_progress,
                    params.spin_angle_rad,
                    params.global_alpha,
                );
            } else if params.active_double_ring {
                draw_circular_double_ring(painter, center, base_r, params.global_alpha);
            }

            painter.circle_filled(center, r, fill);
            painter.circle_stroke(center, r, rim_stroke);

            let half_w = r * 0.44;
            let bar_stroke = Stroke::new((1.5 * unit * scale).max(1.0), symbol_color);
            for dy in [-3.0 * unit * scale, 0.0, 3.0 * unit * scale] {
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
            let base_r = icon_dim * 0.44;
            let r = base_r * scale;

            if should_draw_hold_ring {
                draw_gta6_circular_hold_ring(
                    painter,
                    center,
                    base_r + 3.8 * unit,
                    params.hold_progress,
                    params.spin_angle_rad,
                    params.global_alpha,
                );
            } else if params.active_double_ring {
                draw_circular_double_ring(painter, center, base_r, params.global_alpha);
            }

            painter.circle_filled(center, r, fill);
            painter.circle_stroke(center, r, rim_stroke);

            let box_size = Vec2::new(6.0 * unit * scale, 4.8 * unit * scale);
            let back_rect = Rect::from_center_size(
                center + Vec2::new(-1.5 * unit * scale, -1.4 * unit * scale),
                box_size,
            );
            let front_rect = Rect::from_center_size(
                center + Vec2::new(1.5 * unit * scale, 1.4 * unit * scale),
                box_size,
            );
            let icon_stroke = Stroke::new((1.2 * unit * scale).max(1.0), symbol_color);

            painter.rect_stroke(back_rect, CornerRadius::same(1), icon_stroke, StrokeKind::Middle);
            painter.rect(front_rect, CornerRadius::same(1), fill, icon_stroke, StrokeKind::Middle);
        }

        XboxButton::DPadUp
        | XboxButton::DPadDown
        | XboxButton::DPadLeft
        | XboxButton::DPadRight => {
            let active_dir = match button {
                XboxButton::DPadUp => 0,
                XboxButton::DPadDown => 1,
                XboxButton::DPadLeft => 2,
                XboxButton::DPadRight => 3,
                _ => 0,
            };
            draw_dpad_single_direction_icon(
                painter,
                slot_rect,
                active_dir,
                params,
            );
        }
    }
}

/// Renders a GTA-6 style directional D-Pad prompt icon where only the target direction arm
/// (`0=Up, 1=Down, 2=Left, 3=Right`) is filled solid white (matching GTA 6 D-Pad prompts).
fn draw_dpad_single_direction_icon(
    painter: &Painter,
    slot_rect: Rect,
    dir_idx: usize,
    params: &ButtonDrawParams,
) {
    let center = slot_rect.center();
    let press = params.press_anim.clamp(0.0, 1.0);
    let scale = 1.0 - 0.08 * press;
    let base_r = slot_rect.width().min(slot_rect.height()).clamp(14.0, 38.0) * 0.44;
    let r = base_r * scale;
    let w = r * 0.36;

    let should_draw_hold_ring = params.show_hold_ring && params.hold_progress > 0.005;
    if should_draw_hold_ring {
        draw_gta6_circular_hold_ring(
            painter,
            center,
            base_r + 4.4,
            params.hold_progress,
            params.spin_angle_rad,
            params.global_alpha,
        );
    } else if params.active_double_ring {
        draw_circular_double_ring(painter, center, base_r, params.global_alpha);
    }

    let (base_fill, detail_ink) = if params.inverted {
        (COLOR_DETAIL_DARK, COLOR_BASE_WHITE)
    } else {
        (COLOR_BASE_WHITE, COLOR_DETAIL_DARK)
    };

    let fill_col = with_alpha(base_fill, params.global_alpha);
    let detail_col = with_alpha(detail_ink, params.global_alpha);

    let horiz = Rect::from_center_size(center, Vec2::new(r * 2.0, w * 2.0));
    let vert = Rect::from_center_size(center, Vec2::new(w * 2.0, r * 2.0));
    painter.rect_filled(horiz, CornerRadius::same(3), fill_col);
    painter.rect_filled(vert, CornerRadius::same(3), fill_col);

    let arm_rects = [
        Rect::from_min_max(Pos2::new(center.x - w, center.y - r), Pos2::new(center.x + w, center.y - w)),
        Rect::from_min_max(Pos2::new(center.x - w, center.y + w), Pos2::new(center.x + w, center.y + r)),
        Rect::from_min_max(Pos2::new(center.x - r, center.y - w), Pos2::new(center.x - w, center.y + w)),
        Rect::from_min_max(Pos2::new(center.x + w, center.y - w), Pos2::new(center.x + r, center.y + w)),
    ];
    // Crisp dark directional indicator inside the target arm so it matches the left-bottom HUD white `+` icon
    let ac = arm_rects[dir_idx].center();
    let s = (w * 0.62).max(2.0);
    let arrow_pts = match dir_idx {
        0 => vec![
            Pos2::new(ac.x, ac.y - s * 0.7),
            Pos2::new(ac.x + s * 0.85, ac.y + s * 0.55),
            Pos2::new(ac.x - s * 0.85, ac.y + s * 0.55),
        ],
        1 => vec![
            Pos2::new(ac.x, ac.y + s * 0.7),
            Pos2::new(ac.x + s * 0.85, ac.y - s * 0.55),
            Pos2::new(ac.x - s * 0.85, ac.y - s * 0.55),
        ],
        2 => vec![
            Pos2::new(ac.x - s * 0.7, ac.y),
            Pos2::new(ac.x + s * 0.55, ac.y - s * 0.85),
            Pos2::new(ac.x + s * 0.55, ac.y + s * 0.85),
        ],
        _ => vec![
            Pos2::new(ac.x + s * 0.7, ac.y),
            Pos2::new(ac.x - s * 0.55, ac.y - s * 0.85),
            Pos2::new(ac.x - s * 0.55, ac.y + s * 0.85),
        ],
    };
    painter.add(Shape::convex_polygon(arrow_pts, detail_col, Stroke::NONE));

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
    painter.add(Shape::closed_line(contour, Stroke::new(1.3_f32, detail_col)));
}

/// Renders the 4-way `+` D-Pad cluster in flat rounded monochrome vector style.
#[allow(clippy::too_many_arguments)]
pub fn draw_dpad_cluster_styled(
    painter: &Painter,
    slot_rect: Rect,
    _dpad: &DPadState,
    arm_press: [f32; 4],
    hold_progress: f32,
    show_hold_ring: bool,
    spin_angle_rad: f32,
    active_double_ring: bool,
    inverted: bool,
    global_alpha: f32,
) {
    if global_alpha <= 0.01 {
        return;
    }

    let center = slot_rect.center();
    let base_r = slot_rect.width().min(slot_rect.height()).clamp(14.0, 38.0) * 0.44;
    let r = base_r;
    let w = r * 0.36;

    if show_hold_ring && hold_progress > 0.005 {
        draw_gta6_circular_hold_ring(
            painter,
            center,
            base_r + 4.4,
            hold_progress,
            spin_angle_rad,
            global_alpha,
        );
    } else if active_double_ring {
        draw_circular_double_ring(painter, center, base_r, global_alpha);
    }

    let (base_fill, detail_ink) = if inverted {
        (COLOR_DETAIL_DARK, COLOR_BASE_WHITE)
    } else {
        (COLOR_BASE_WHITE, COLOR_DETAIL_DARK)
    };

    let fill_col = with_alpha(base_fill, global_alpha);
    let detail_col = with_alpha(detail_ink, global_alpha);

    let horiz = Rect::from_center_size(center, Vec2::new(r * 2.0, w * 2.0));
    let vert = Rect::from_center_size(center, Vec2::new(w * 2.0, r * 2.0));
    painter.rect_filled(horiz, CornerRadius::same(3), fill_col);
    painter.rect_filled(vert, CornerRadius::same(3), fill_col);

    let arm_rects = [
        Rect::from_min_max(Pos2::new(center.x - w, center.y - r), Pos2::new(center.x + w, center.y - w)),
        Rect::from_min_max(Pos2::new(center.x - w, center.y + w), Pos2::new(center.x + w, center.y + r)),
        Rect::from_min_max(Pos2::new(center.x - r, center.y - w), Pos2::new(center.x - w, center.y + w)),
        Rect::from_min_max(Pos2::new(center.x + w, center.y - w), Pos2::new(center.x + r, center.y + w)),
    ];

    for (idx, &p) in arm_press.iter().enumerate() {
        if p > 0.05 {
            let inner = arm_rects[idx].shrink(1.5);
            painter.rect_filled(inner, CornerRadius::same(2), detail_col);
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
    painter.add(Shape::closed_line(contour, Stroke::new(1.3_f32, detail_col)));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionPromptAlignment {
    /// Text on the left (right-aligned toward badge), icon badge on the right.
    LabelLeftIconRight,
    /// Icon badge on the left, text on the right (left-aligned away from badge).
    IconLeftLabelRight,
}

pub struct ActionPromptProps<'a> {
    pub button: XboxButton,
    pub label: &'a str,
    pub alignment: ActionPromptAlignment,
    pub is_selected: bool,
    pub is_pressed: bool,
    pub is_warned: bool,
    pub hold_progress: f32,
    pub show_hold_ring: bool,
    pub spin_angle_rad: f32,
    pub row_width: f32,
}

/// Interactive GTA 6 Action Prompt Button component:
/// - Horizontal flex layout with `11px` gap between condensed uppercase `#FFFFFF` label (`0.03em` tracking, no shadow)
///   and flat rounded `26px` monochrome `#FFFFFF` badge (`#2A1A2C` detail lines).
/// - Default: borderless ghost style (no background box).
/// - Hover: solid `#FFFFFF` background with `#2A1A2C` text & inverted icon + `PointingHand` cursor.
/// - Active / Highlighted: transparent white double-ring outline around the icon (or spinning hold ring).
pub fn draw_gta6_action_prompt_button(ui: &mut Ui, props: &ActionPromptProps<'_>) -> Response {
    let row_h = 34.0;
    let icon_size = 26.0;
    let gap = 11.0;
    let pad_x = 8.0;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(props.row_width, row_h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hovered = resp.hovered();
    let focused = resp.has_focus();
    let painter = ui.painter();

    if hovered {
        painter.rect_filled(rect, CornerRadius::same(6), COLOR_BASE_WHITE);
    } else if focused {
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.5_f32, with_alpha(COLOR_BASE_WHITE, 0.75)),
            StrokeKind::Middle,
        );
    }

    let text_color = if hovered {
        COLOR_DETAIL_DARK
    } else if props.is_warned {
        COLOR_ACCENT_AMBER
    } else {
        COLOR_BASE_WHITE
    };

    let (icon_rect, text_pos, text_align) = match props.alignment {
        ActionPromptAlignment::LabelLeftIconRight => {
            let icon_x = rect.right() - pad_x - icon_size;
            let ir = Rect::from_min_size(
                Pos2::new(icon_x, rect.center().y - icon_size * 0.5),
                Vec2::splat(icon_size),
            );
            let tp = Pos2::new(ir.left() - gap, rect.center().y);
            (ir, tp, Align2::RIGHT_CENTER)
        }
        ActionPromptAlignment::IconLeftLabelRight => {
            let icon_x = rect.left() + pad_x;
            let ir = Rect::from_min_size(
                Pos2::new(icon_x, rect.center().y - icon_size * 0.5),
                Vec2::splat(icon_size),
            );
            let tp = Pos2::new(ir.right() + gap, rect.center().y);
            (ir, tp, Align2::LEFT_CENTER)
        }
    };

    let max_label_w = (props.row_width - pad_x * 2.0 - icon_size - gap).max(40.0);
    let galley = layout_condensed_label(painter, props.label, 14.5, text_color, 1.0);
    let clipped_painter = painter.with_clip_rect(match props.alignment {
        ActionPromptAlignment::LabelLeftIconRight => Rect::from_min_size(
            Pos2::new(text_pos.x - max_label_w, rect.top()),
            Vec2::new(max_label_w, row_h),
        ),
        ActionPromptAlignment::IconLeftLabelRight => Rect::from_min_size(
            Pos2::new(text_pos.x, rect.top()),
            Vec2::new(max_label_w, row_h),
        ),
    });
    let draw_pos = text_align.anchor_size(text_pos, galley.size()).min;
    clipped_painter.galley(draw_pos, galley, text_color);

    draw_xbox_button(
        painter,
        props.button,
        icon_rect,
        &ButtonDrawParams {
            press_anim: if props.is_pressed { 1.0 } else { 0.0 },
            analog_value: if props.is_pressed { 1.0 } else { 0.0 },
            hold_progress: props.hold_progress,
            show_hold_ring: props.show_hold_ring,
            spin_angle_rad: props.spin_angle_rad,
            active_double_ring: !hovered && (props.is_selected || props.is_pressed),
            inverted: hovered,
            global_alpha: 1.0,
        },
    );

    resp
}
