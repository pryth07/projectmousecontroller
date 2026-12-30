use super::theme::mix;
use super::*;
use egui::Painter;

pub fn mark(p: &Painter, c: Pos2, pal: Palette) {
    for i in 0..7 {
        let dy = i as f32 * 4. - 12.;
        let dx = (196. - dy * dy).sqrt();
        p.rect_filled(
            Rect::from_center_size(c + Vec2::Y * dy, Vec2::new(2. * dx, 3.)),
            2,
            mix(pal.sky[3], pal.accent, i as f32 / 6.),
        );
    }
}

fn palm(p: &Painter, base: Pos2, h: f32, side: f32, color: Color32) {
    let crown = base + Vec2::new(0.12 * side, -1.) * h;
    let trunk = |t: f32| base.lerp(crown, t) - Vec2::X * (side * h * 0.13 * t * (1. - t));
    for i in 0..16 {
        let t = i as f32 / 16.;
        p.line_segment(
            [trunk(t), trunk(t + 0.0625)],
            Stroke::new(h * (0.048 - 0.029 * t), color),
        );
    }
    for (dx, dy, lift) in [
        (-0.45, 0.08, 0.18),
        (-0.29, 0.32, 0.1),
        (-0.37, -0.12, 0.13),
        (-0.16, -0.21, 0.08),
        (0.17, -0.24, 0.06),
        (0.40, -0.08, 0.16),
        (0.46, 0.16, 0.2),
        (0.21, 0.35, 0.1),
        (0.06, 0.31, 0.04),
    ] {
        let leaf = |t: f32| crown + Vec2::new(dx * side * t, dy * t - 4. * lift * t * (1. - t)) * h;
        for j in 0..18 {
            let t = j as f32 / 18.;
            let a = leaf(t);
            let b = leaf(t + 1. / 18.);
            let tip = b + Vec2::new(dx * 0.15, 0.065 + 0.014 * (j as f32 * 7.).sin())
                * (h * (1. - t).sqrt());
            // Taper the leaflets with strokes. Acute polygon joins can spike past the crown.
            let bend = a.lerp(tip, 0.55) - Vec2::Y * h * 0.012;
            p.line_segment(
                [a, bend],
                Stroke::new((h * 0.018 * (1. - t)).max(0.8), color),
            );
            p.line_segment(
                [bend, tip],
                Stroke::new((h * 0.009 * (1. - t)).max(0.7), color),
            );
            p.line_segment([a, b], Stroke::new((h * 0.023 * (1. - t)).max(0.8), color));
        }
    }
}

/// A panoramic dusk illustration. Side scrims keep mapping labels readable.
pub fn coast(p: &Painter, r: Rect, pal: Palette, stage: bool) {
    let p = p.with_clip_rect(r.shrink(1.));
    let w = r.width();
    let h = r.height();
    let at = |x: f32, y: f32| r.min + Vec2::new(x * w, y * h);
    let mut mesh = egui::Mesh::default();
    for (i, (y, color)) in [
        (0., pal.sky[0]),
        (0.37, pal.sky[1]),
        (0.63, pal.sky[2]),
        (0.76, pal.sky[3]),
        (0.77, pal.sky[1]),
        (1., pal.panel),
    ]
    .into_iter()
    .enumerate()
    {
        mesh.colored_vertex(at(0., y), color);
        mesh.colored_vertex(at(1., y), color);
        if i > 0 {
            let b = i as u32 * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b, b + 1, b - 1);
        }
    }
    p.add(Shape::mesh(mesh));
    let sun = at(if stage { 0.665 } else { 0.56 }, 0.48);
    let rad = h * if stage { 0.19 } else { 0.235 };
    // A single smooth disc with horizontal bands below the equator.
    p.circle_filled(sun, rad, pal.sky[3]);
    for j in 1..9 {
        let v = j as f32 / 9.;
        let half = rad * (1. - v * v).sqrt();
        p.rect_filled(
            Rect::from_center_size(
                sun + Vec2::Y * (rad * v),
                Vec2::new(half * 2., rad * v * 0.07),
            ),
            0,
            mix(pal.sky[1], pal.sky[2], v),
        );
    }
    for layer in 0..2 {
        let count = (w / 13.) as usize;
        for i in 0..count {
            let seed = (i * 317 + layer * 193 + 33) % 97;
            let x = i as f32 / count as f32;
            let y = 0.76 - (0.05 + (seed * seed % 79) as f32 / 440.) * (1. - layer as f32 * 0.4);
            let b = Rect::from_min_max(at(x, y), at(x, 0.77) + Vec2::X * (14. + (seed % 9) as f32));
            let col = mix(pal.sky[0], pal.panel, 0.22 + 0.48 * layer as f32);
            p.rect_filled(b, 0, col);
            if seed % 3 == 0 {
                p.line_segment(
                    [b.center_top(), b.center_top() - Vec2::Y * (h * 0.06)],
                    Stroke::new(1_f32, col),
                );
            }
            for k in 0..4 {
                if (seed + k) % 3 != 0 {
                    p.rect_filled(
                        Rect::from_min_size(
                            b.min + Vec2::new(3., 3. + k as f32 * 4.),
                            Vec2::new(4., 1.),
                        ),
                        0,
                        with_alpha(pal.sky[3], 0.55),
                    );
                }
            }
        }
    }
    for i in 0..80 {
        let pos = at(
            (i * 31 % 79) as f32 / 79.,
            0.78 + (i * 13 % 23) as f32 / 110.,
        );
        p.line_segment(
            [pos, pos + Vec2::X * (4. + (i % 19) as f32)],
            Stroke::new(1_f32, with_alpha(pal.sky[3], 0.28)),
        );
    }
    for (x, height, d) in [
        (0.19, 0.74, 1.),
        (0.30, 0.49, -1.),
        (0.80, 0.78, -1.),
        (0.76, 0.41, 1.),
    ] {
        palm(&p, at(x, 1.06), h * height, d, pal.base);
    }
    if stage {
        let mut fade = egui::Mesh::default();
        for (i, (x, a)) in [
            (0., 1.),
            (0.18, 0.94),
            (0.26, 0.74),
            (0.36, 0.12),
            (0.5, 0.0),
            (0.64, 0.12),
            (0.74, 0.74),
            (0.82, 0.94),
            (1., 1.),
        ]
        .into_iter()
        .enumerate()
        {
            for y in [0., 1.] {
                fade.colored_vertex(at(x, y), with_alpha(pal.panel, a));
            }
            if i > 0 {
                let b = i as u32 * 2;
                fade.add_triangle(b - 2, b - 1, b);
                fade.add_triangle(b, b + 1, b - 1);
            }
        }
        p.add(Shape::mesh(fade));
    }
}
