use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, OnceLock};

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Galley, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextFormat, Vec2,
};

use crate::overlay_state::XboxButton;

/// Core GTA 6 Action Prompt & Vice Plum palette (3 core + 1 accent).
pub const COLOR_BASE_WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const COLOR_DETAIL_DARK: Color32 = Color32::from_rgb(0x2A, 0x1A, 0x2C);
pub const COLOR_PLUM_SURFACE: Color32 = Color32::from_rgb(0x23, 0x15, 0x26);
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

pub fn active_condensed_font_id(painter: &Painter, size: f32) -> FontId {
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



/// Share vertices across the face and rim so the shell cannot show through.
/// Fade the outside edge over one physical pixel at any display scale.
pub(crate) fn shaded_disc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    top: u8,
    bottom: u8,
    rim: Stroke,
) {
    let pixel = 1.0 / painter.ctx().pixels_per_point();
    let segments = (radius / pixel * 2.0).ceil().clamp(32., 128.) as u32;
    let half = rim.width.max(pixel) * 0.5;
    let face = radius - half;
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(center, Color32::from_gray(top.midpoint(bottom)));
    for i in 0..segments {
        let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / segments as f32);
        let gray = egui::lerp(top as f32..=bottom as f32, (dir.y + 1.0) * 0.5);
        mesh.colored_vertex(
            center + dir * (face - pixel * 0.5),
            Color32::from_gray(gray as u8),
        );
        mesh.colored_vertex(center + dir * (face + pixel * 0.5), rim.color);
        mesh.colored_vertex(center + dir * (radius + half - pixel * 0.5), rim.color);
        mesh.colored_vertex(
            center + dir * (radius + half + pixel * 0.5),
            Color32::TRANSPARENT,
        );
    }
    for i in 0..segments {
        let a = 1 + i * 4;
        let b = 1 + (i + 1) % segments * 4;
        mesh.add_triangle(0, a, b);
        for j in 0..3 {
            mesh.add_triangle(a + j, a + j + 1, b + j);
            mesh.add_triangle(b + j, a + j + 1, b + j + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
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

/// Visual parameters for rendering a single GTA 6 flat rounded monochrome button icon.
#[derive(Debug, Clone, Copy)]
pub struct ButtonDrawParams {
    pub press_anim: f32,
    pub fill: Color32,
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
            fill: COLOR_BASE_WHITE,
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

/// Shared by mapping rows, the live HUD, hover prompts and combo badges.
pub fn draw_xbox_button(
    painter: &Painter,
    button: XboxButton,
    slot: Rect,
    params: &ButtonDrawParams,
) {
    use XboxButton::*;
    if params.global_alpha <= 0.01 {
        return;
    }
    let center = slot.center();
    let dim = slot.width().min(slot.height());
    let unit = dim / 26.0;
    let scale = 1.0 - 0.08 * params.press_anim.clamp(0.0, 1.0);
    let (base_fill, detail) = if params.inverted {
        (COLOR_DETAIL_DARK, COLOR_BASE_WHITE)
    } else {
        (params.fill, COLOR_DETAIL_DARK)
    };
    let fill = with_alpha(base_fill, params.global_alpha);
    let symbol_color = with_alpha(detail, params.global_alpha);
    let rim_stroke = Stroke::new((1.2 * unit).max(0.8), symbol_color);
    let r = dim * 0.45 * scale;
    draw_badge_rings(painter, center, unit, params);

    match button {
        XboxButton::A | XboxButton::B | XboxButton::X | XboxButton::Y => {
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

        XboxButton::Start => {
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

        DPadUp | DPadDown | DPadLeft | DPadRight => {
            draw_dpad_arms(painter, center, unit * scale, params, |arm| arm == button);
        }
        LS | RS | LT | RT | LB | RB => {
            draw_shoulder_or_stick(painter, button, center, unit * scale, fill, symbol_color, params);
        }
    }
}

fn draw_badge_rings(painter: &Painter, center: Pos2, unit: f32, params: &ButtonDrawParams) {
    if params.show_hold_ring && params.hold_progress > 0.005 {
        draw_gta6_circular_hold_ring(painter, center, 15.5 * unit, params.hold_progress,
            params.spin_angle_rad, params.global_alpha);
    } else if params.active_double_ring {
        draw_circular_double_ring(painter, center, 11.5 * unit, params.global_alpha);
    }
}

fn draw_shoulder_or_stick(
    painter: &Painter,
    button: XboxButton,
    center: Pos2,
    scale: f32,
    fill: Color32,
    ink: Color32,
    params: &ButtonDrawParams,
) {
    use XboxButton::*;
    let p = |x, y| center + Vec2::new(x, y) * scale;
    let rim = Stroke::new((1.5 * scale).max(0.8), ink);
    let (label, y, size) = match button {
        LS | RS => {
            painter.add(Shape::convex_polygon(
                vec![p(-3.0, -12.0), p(3.0, -12.0), p(0.0, -8.0)], fill, rim,
            ));
            painter.rect(Rect::from_two_pos(p(-7.0, -5.0), p(7.0, 11.0)),
                CornerRadius::same(2), fill, rim, StrokeKind::Middle);
            painter.rect(Rect::from_two_pos(p(-11.5, -7.0), p(11.5, -2.0)),
                CornerRadius::same(2), fill, rim, StrokeKind::Middle);
            painter.rect_filled(Rect::from_two_pos(p(-6.2, -4.0), p(6.2, 0.0)), 0, fill);
            (if button == LS { "L" } else { "R" }, 2.5, 15.0)
        }
        LT | RT => {
            let mut corners = CornerRadius::same((2.0 * scale).round() as u8);
            let curve = (10.0 * scale).round() as u8;
            if button == LT {
                corners.se = curve;
            } else {
                corners.sw = curve;
            }
            painter.rect(Rect::from_two_pos(p(-11.0, -11.5), p(11.0, 11.5)),
                corners, fill, rim, StrokeKind::Middle);
            if params.analog_value > 0.02 {
                let end = -6.0 + 12.0 * params.analog_value.clamp(0.0, 1.0);
                painter.line_segment([p(-6.0, 8.5), p(end, 8.5)], Stroke::new(1.5 * scale, ink));
            }
            (button.short_name(), -0.5, 15.0)
        }
        LB | RB => {
            let sign = if button == LB { 1.0 } else { -1.0 };
            let points = [(-12.0, 7.0), (-11.0, -2.0), (-9.0, -4.5), (-3.0, -6.5),
                (7.0, -7.0), (10.0, -6.0), (12.0, -3.0), (11.0, 7.0)];
            painter.add(Shape::convex_polygon(
                points.map(|(x, y)| p(sign * x, y)).to_vec(), fill, rim,
            ));
            (button.short_name(), 0.0, 13.5)
        }
        _ => return,
    };
    painter.text(p(0.0, y), Align2::CENTER_CENTER, label,
        active_condensed_font_id(painter, size * scale), ink);
}

fn draw_dpad_arms(
    painter: &Painter,
    center: Pos2,
    scale: f32,
    params: &ButtonDrawParams,
    highlighted: impl Fn(XboxButton) -> bool,
) {
    use XboxButton::*;
    let (fill, ink) = if params.inverted {
        (COLOR_DETAIL_DARK, COLOR_BASE_WHITE)
    } else {
        (params.fill, COLOR_DETAIL_DARK)
    };
    let muted = with_alpha(Color32::from_gray(157), params.global_alpha);
    let mut contour = Vec::with_capacity(12);
    painter.rect_filled(Rect::from_center_size(center, Vec2::splat(8.0 * scale)), 0, muted);
    for (arm, dir) in [(DPadUp, Vec2::UP), (DPadRight, Vec2::RIGHT),
        (DPadDown, Vec2::DOWN), (DPadLeft, Vec2::LEFT)] {
        let across = Vec2::new(-dir.y, dir.x) * (4.0 * scale);
        let edge = center + dir * (12.0 * scale);
        let root = center + dir * (4.0 * scale);
        contour.extend([root - across, edge - across, edge + across]);
        let color = if highlighted(arm) { with_alpha(fill, params.global_alpha) } else { muted };
        painter.rect_filled(Rect::from_two_pos(root - across, edge + across), 0, color);
    }
    painter.add(Shape::closed_line(contour, Stroke::new(
        (1.5 * scale).max(0.8), with_alpha(ink, params.global_alpha),
    )));
}

/// The HUD combines all four directions in one slot, including diagonal presses.
pub fn draw_dpad_cluster_styled(
    painter: &Painter,
    slot: Rect,
    params: &ButtonDrawParams,
    highlighted: impl Fn(XboxButton) -> bool,
) {
    let unit = slot.width().min(slot.height()) / 26.0;
    draw_badge_rings(painter, slot.center(), unit, params);
    draw_dpad_arms(painter, slot.center(), unit, params, highlighted);
}
