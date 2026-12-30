use crate::button_renderer::lerp_color_alpha;
use crate::main_app::Palette;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

// Physical shortcuts and analog directions have separate settings.
pub const KEYS: [&str; 8] = [
    "LB+RB+Y",
    "LB+RB+Start",
    "LB+RB+B",
    "LB+RB+RS",
    "LB+RB+A",
    "LB+RB+LS",
    "LB+RB+Select",
    "LB+RB+X",
];
pub const NAMES: [&str; 8] = [
    "Up",
    "Up right",
    "Right",
    "Down right",
    "Down",
    "Down left",
    "Left",
    "Up left",
];

#[derive(Clone, Debug, Default)]
pub struct Wheel {
    pub labels: [String; 8],
    pub transparency: f32,
    pub size_percent: f32,
    pub selected: Option<usize>,
}

pub fn direction([x, y]: [f32; 2]) -> Option<usize> {
    if x.hypot(y) < 0.38 {
        return None;
    }
    Some(((x.atan2(y) / FRAC_PI_4).round() as i32).rem_euclid(8) as usize)
}

pub fn hit(rect: Rect, point: Pos2, selected: usize) -> Option<usize> {
    let delta = point - rect.center();
    let i = direction([delta.x, -delta.y])?;
    let slice = Slice::new(
        rect.center(),
        rect.width() * 0.5,
        i,
        if i == selected { 1. } else { 0. },
    );
    let mut inside = false;
    for (a, b) in slice.edge.iter().zip(slice.edge.iter().cycle().skip(1)) {
        if (a.y > point.y) != (b.y > point.y)
            && point.x < a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y)
        {
            inside = !inside;
        }
    }
    inside.then_some(i)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
    Preview,
    Foreground,
}

impl Layer {
    fn fill(self, color: Color32, transparency: f32) -> Color32 {
        match self {
            Self::Preview => color.gamma_multiply(1. - transparency.clamp(0., 100.) / 100.),
            Self::Foreground => Color32::TRANSPARENT,
        }
    }
}

pub(crate) struct Slice {
    pub edge: Vec<Pos2>,
    label: Pos2,
}

impl Slice {
    pub(crate) fn new(c: Pos2, r: f32, i: usize, t: f32) -> Self {
        let angle = i as f32 * FRAC_PI_4 - FRAC_PI_2;
        let inner = r * 0.48;
        let outer = r * (0.914 + 0.068 * t);
        let half = FRAC_PI_4 * 0.5 - 0.014;
        let corner = r * 0.026;
        // Sample a rounded end, a circular arc, then the opposite rounded end.
        // Each outer vertex pairs with an inner vertex for the annular mesh.
        let arc = |radius: f32, sign: f32| {
            let limit = half - corner / radius;
            let mut points = Vec::with_capacity(33);
            let end = |side: f32, k: usize| {
                let u = k as f32 / 4.;
                let a = angle + side * half;
                let tip = c + Vec2::angled(a) * radius;
                let start = c + Vec2::angled(a) * (radius + sign * corner);
                let stop = c + Vec2::angled(angle + side * limit) * radius;
                start.lerp(tip, u).lerp(tip.lerp(stop, u), u)
            };
            for k in 0..4 {
                points.push(end(-1., k));
            }
            for k in 0..=24 {
                points.push(c + Vec2::angled(angle + limit * (k as f32 / 12. - 1.)) * radius);
            }
            for k in (0..4).rev() {
                points.push(end(1., k));
            }
            points
        };
        let mut edge = arc(outer, -1.);
        edge.extend(arc(inner, 1.).into_iter().rev());
        Self {
            edge,
            label: c + Vec2::angled(angle) * ((inner + outer) * 0.5),
        }
    }

    fn draw(self, p: &Painter, fill: Color32, border: Stroke) {
        // A convex fill would bridge the hole in the middle of the wheel.
        if fill.a() > 0 {
            let mut mesh = egui::Mesh::default();
            for &point in &self.edge {
                mesh.colored_vertex(point, fill);
            }
            let last = self.edge.len() as u32 - 1;
            for i in 0..last / 2 {
                mesh.add_triangle(i, i + 1, last - i);
                mesh.add_triangle(i + 1, last - i - 1, last - i);
            }
            p.add(Shape::mesh(mesh));
        }
        if border.width > 0. {
            p.add(Shape::closed_line(self.edge, border));
        }
    }
}

fn center_text(wheel: &Wheel) -> (&str, Option<&'static str>) {
    match wheel.selected.and_then(|i| wheel.labels.get(i)) {
        None => ("LB + RB", Some("Aim to select")),
        Some(label) if label.trim().is_empty() => ("Empty", None),
        Some(label) => (label, Some("Release to press")),
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct Background {
    pub center: Pos2,
    pub radius: f32,
    pub progress: [f32; 8],
    pub base: Color32,
    pub surface: Color32,
    pub alpha: u8,
}

pub fn paint(p: &Painter, rect: Rect, wheel: &Wheel, colors: Palette, layer: Layer) -> Background {
    let preview = layer == Layer::Preview;

    let c = rect.center();
    let r = rect.width() * 0.5;
    let mut frame = Background {
        center: c,
        radius: r,
        progress: [0.; 8],
        base: colors.base,
        surface: colors.panel,
        alpha: ((100. - wheel.transparency.clamp(0., 100.)) * 255. / 100.).round() as u8,
    };
    let scale = r / 165.;
    let line = lerp_color_alpha(colors.line, colors.text, 0.29, 1.);
    let fill = |color| layer.fill(color, wheel.transparency);
    for (i, label) in wheel.labels.iter().enumerate() {
        let id = egui::Id::new(("wheel_focus", preview, i));
        let progress = p
            .ctx()
            .animate_bool_with_time(id, wheel.selected == Some(i), 0.135);
        let t = progress * progress * (3. - 2. * progress);
        frame.progress[i] = t;
        let slice = Slice::new(c, r, i, t);
        let pos = slice.label;
        let bg = lerp_color_alpha(colors.base, colors.panel, t, 1.);
        let border = {
            Stroke::new(
                (1.5_f32 + 1.5 * t) * scale.max(0.65),
                lerp_color_alpha(line, colors.accent, t, 1.),
            )
        };
        slice.draw(p, fill(bg), border);

        if label.is_empty() {
            let ink = lerp_color_alpha(colors.muted, colors.accent, t, 1.);
            if preview {
                for axis in [Vec2::X, Vec2::Y] {
                    let half = axis * r * 0.04;
                    p.line_segment([pos - half, pos + half], Stroke::new(2_f32 * scale, ink));
                }
            } else {
                p.circle_filled(pos, scale * (2.5 + 1.5 * t), ink);
            }
            continue;
        }
        let mut job = egui::text::LayoutJob::simple(
            label.clone(),
            FontId::proportional(r * (0.091 + 0.008 * t)),
            colors.text,
            r * 0.38,
        );
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = true;
        job.halign = egui::Align::Center;
        let galley = p.layout_job(job);
        p.galley(pos - galley.rect.center().to_vec2(), galley, colors.text);
    }
    p.circle(
        c,
        r * 0.457,
        fill(colors.base),
        Stroke::new(1.6_f32 * scale.max(0.65), line),
    );
    let (title, hint) = center_text(wheel);
    let mut job = egui::text::LayoutJob::simple(
        title.to_owned(),
        FontId::proportional(18. * scale),
        colors.text,
        r * 0.76,
    );
    job.wrap.max_rows = 3;
    job.wrap.break_anywhere = true;
    job.halign = egui::Align::Center;
    let title = p.layout_job(job);
    let center = if hint.is_some() {
        c - Vec2::Y * 11. * scale
    } else {
        c
    };
    if let Some(hint) = hint {
        p.text(
            center + Vec2::Y * (title.size().y * 0.5 + 13. * scale),
            Align2::CENTER_CENTER,
            hint,
            FontId::proportional(13.5 * scale),
            colors.accent,
        );
    }
    p.galley(center - title.rect.center().to_vec2(), title, colors.text);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppSettings, CustomTheme, StudioTheme};

    #[test]
    fn slices_match_stick_and_expand_outward() {
        let rect = Rect::from_center_size(Pos2::ZERO, Vec2::splat(240.));
        assert_eq!(hit(rect, rect.center(), 0), None);
        for i in 0..8 {
            let slice = Slice::new(rect.center(), 120., i, 1.);
            assert!(slice.edge.iter().all(|&p| rect.contains(p)));
            let pos = slice.label;
            assert_eq!(direction([pos.x, -pos.y]), Some(i));
            assert_eq!(hit(rect, pos, i), Some(i));
            let tip = rect.center() + pos.to_vec2().normalized() * 114.;
            assert_eq!(hit(rect, tip, i), Some(i));
            assert_eq!(hit(rect, tip, (i + 1) % 8), None);
        }
    }

    #[test]
    fn empty_has_no_release_hint() {
        let mut wheel = Wheel {
            selected: Some(3),
            ..Default::default()
        };
        assert_eq!(center_text(&wheel), ("Empty", None));
        wheel.labels[3] = "Ctrl + W".into();
        assert_eq!(center_text(&wheel), ("Ctrl + W", Some("Release to press")));
    }

    #[test]
    fn zero_background_keeps_theme_borders_opaque() {
        let mut settings = AppSettings::default();
        settings.custom_themes.push(CustomTheme {
            name: "Test".into(),
            colors: [0x212222, 0x324354, 0xabcdef, 0xffffff],
        });
        for theme in [
            StudioTheme::ViceSunset,
            StudioTheme::Monochrome,
            StudioTheme::Custom(0),
        ] {
            settings.theme = theme;
            let colors = settings.palette();
            for layer in [Layer::Preview, Layer::Foreground] {
                let ctx = egui::Context::default();
                let output = ctx.run(Default::default(), |ctx| {
                    let p = ctx.layer_painter(egui::LayerId::background());
                    paint(
                        &p,
                        Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.)),
                        &Wheel {
                            selected: Some(1),
                            transparency: 100.,
                            ..Default::default()
                        },
                        colors,
                        layer,
                    );
                });
                let slices: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| {
                        if let egui::Shape::Path(r) = &s.shape {
                            Some(r)
                        } else {
                            None
                        }
                    })
                    .collect();
                assert_eq!(slices.len(), 8);
                assert!(slices.iter().all(|r| r.fill.a() == 0
                    && matches!(r.stroke.color,egui::epaint::ColorMode::Solid(c) if c.a()==255)));
                assert!(
                    matches!(slices[1].stroke.color,egui::epaint::ColorMode::Solid(c) if c==colors.accent)
                );
            }
        }
    }
}
