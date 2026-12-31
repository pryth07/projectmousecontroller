use super::*;

impl MainApp {
    pub(super) fn render_xbox_controller_diagram(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        snapshot: &OverlayState,
        warned_triggers: &std::collections::HashSet<String>,
    ) {
        let colors = self.settings.palette();
        let diagram_h = 288.0;
        let desired = Vec2::new(width, diagram_h);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
        let painter = ui.painter_at(rect);

        let scale = (width / 292.0).min(diagram_h / 205.0);
        let cx = rect.center().x;
        let cy = rect.center().y;
        let p = |dx: f32, dy: f32| Pos2::new(cx + dx * scale, cy + dy * scale);
        let material = |r, g, b| {
            if self.settings.theme == StudioTheme::Monochrome {
                Color32::from_gray(g)
            } else {
                Color32::from_rgb(r, g, b)
            }
        };
        let shell_outline = material(30, 23, 35);
        let well_dark = material(28, 27, 32);
        let hover_pos = ui.input(|i| i.pointer.hover_pos());

        // Each shoulder has two contiguous clickable sections under the faceplate.
        let shoulder = |x| Rect::from_center_size(p(x, -81.0), Vec2::new(22.0, 17.0) * scale);
        let lt_rect = shoulder(-73.0);
        let rt_rect = shoulder(73.0);
        let lb_rect = shoulder(-51.0);
        let rb_rect = shoulder(51.0);
        for (side, inner, outer) in [
            (-1.0, XboxButton::LB, XboxButton::LT),
            (1.0, XboxButton::RB, XboxButton::RT),
        ] {
            let q = |x: f32, y| p(x * side, y);
            let tint = |btn, x| {
                if self.selected_target == EditorTarget::Button(btn)
                    || snapshot.button_state(btn).is_pressed
                    || hover_pos.is_some_and(|pt| shoulder(x * side).contains(pt))
                {
                    colors.muted
                } else if warned_triggers.contains(btn.short_name()) {
                    colors.accent
                } else {
                    Color32::from_gray(239)
                }
            };
            let mut cap = vec![q(37.0, -78.0), q(44.0, -87.0)];
            sample_cubic_bezier(
                q(44.0, -87.0),
                q(64.0, -89.0),
                q(81.0, -84.0),
                q(89.0, -64.0),
                16,
                &mut cap,
            );
            painter.add(Shape::convex_polygon(
                cap.clone(),
                tint(inner, 51.0),
                Stroke::NONE,
            ));
            let mut clip = rect;
            if side < 0.0 {
                clip.max.x = q(62.0, 0.0).x;
            } else {
                clip.min.x = q(62.0, 0.0).x;
            }
            painter.with_clip_rect(clip).add(Shape::convex_polygon(
                cap.clone(),
                tint(outer, 73.0),
                Stroke::NONE,
            ));
            painter.add(Shape::closed_line(
                cap,
                Stroke::new(1.8 * scale, shell_outline),
            ));
        }

        let outline = xbox_series_silhouette_points(cx, cy, scale);
        let mut mesh = egui::epaint::Mesh::default();
        mesh.indices = triangulate_polygon(&outline);
        for &pt in &outline {
            mesh.colored_vertex(pt, material(249, 248, 250));
        }
        // Fade the bevel inward along the local normal, including the concave grip edges.
        let n = outline.len();
        for (i, &pt) in outline.iter().enumerate() {
            let tangent = (outline[(i + 1) % n] - outline[(i + n - 1) % n]).normalized();
            let inward = Vec2::new(-tangent.y, tangent.x);
            let shade = if inward.y < -0.2 {
                material(201, 189, 213)
            } else {
                material(228, 216, 247)
            };
            mesh.colored_vertex(pt, shade);
            mesh.colored_vertex(pt + inward * (12.0 * scale), Color32::TRANSPARENT);
            let a = (n + i * 2) as u32;
            let b = (n + (i + 1) % n * 2) as u32;
            mesh.add_triangle(a, b, a + 1);
            mesh.add_triangle(a + 1, b, b + 1);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::closed_line(
            outline,
            Stroke::new(1.8 * scale, shell_outline),
        ));

        // 3. Center Xbox Guide Button
        let guide_pos = p(0.0, -64.0);
        let gr = 9.5 * scale;
        painter.circle_filled(guide_pos, gr, well_dark);
        for side in [-1.0, 1.0] {
            let q = |x: f32, y| guide_pos + Vec2::new(side * x, y) * gr;
            let mut arc = Vec::new();
            sample_cubic_bezier(
                q(-0.77, 0.62),
                q(-0.55, 0.04),
                q(0.28, -0.82),
                q(0.64, -0.74),
                12,
                &mut arc,
            );
            painter.add(Shape::line(arc, Stroke::new(2.2 * scale, Color32::WHITE)));
        }

        // Subtle Share pill dot below View/Menu
        let share_pos = p(0.0, -25.0);
        painter.rect(
            Rect::from_center_size(share_pos, Vec2::new(10.5 * scale, 7.5 * scale)),
            CornerRadius::same(4),
            material(0xFF, 0xFF, 0xFF),
            Stroke::new(1.0_f32, material(0xC2, 0xB8, 0xCE)),
            StrokeKind::Middle,
        );

        // 4. Interactive Hotspots (Triggers, Bumpers, View/Menu, Sticks, D-Pad, ABXY)
        let hotspots: Vec<(XboxButton, Pos2, Vec2, bool)> = vec![
            (XboxButton::LT, lt_rect.center(), lt_rect.size(), false),
            (XboxButton::RT, rt_rect.center(), rt_rect.size(), false),
            (XboxButton::LB, lb_rect.center(), lb_rect.size(), false),
            (XboxButton::RB, rb_rect.center(), rb_rect.size(), false),
            (
                XboxButton::Select,
                p(-18.0, -39.0),
                Vec2::splat(12.0 * scale),
                true,
            ),
            (
                XboxButton::Start,
                p(18.0, -39.0),
                Vec2::splat(12.0 * scale),
                true,
            ),
            (
                XboxButton::LS,
                p(-64.0, -39.0),
                Vec2::splat(31.0 * scale),
                true,
            ),
            (
                XboxButton::RS,
                p(32.0, -2.0),
                Vec2::splat(31.0 * scale),
                true,
            ),
            (
                XboxButton::Y,
                p(64.0, -55.0),
                Vec2::splat(18.0 * scale),
                true,
            ),
            (
                XboxButton::X,
                p(47.0, -39.0),
                Vec2::splat(18.0 * scale),
                true,
            ),
            (
                XboxButton::B,
                p(81.0, -39.0),
                Vec2::splat(18.0 * scale),
                true,
            ),
            (
                XboxButton::A,
                p(64.0, -22.0),
                Vec2::splat(18.0 * scale),
                true,
            ),
            (
                XboxButton::DPadUp,
                p(-33.0, -11.5),
                Vec2::new(12.0, 13.0) * scale,
                false,
            ),
            (
                XboxButton::DPadDown,
                p(-33.0, 13.5),
                Vec2::new(12.0, 13.0) * scale,
                false,
            ),
            (
                XboxButton::DPadLeft,
                p(-45.5, 1.0),
                Vec2::new(13.0, 12.0) * scale,
                false,
            ),
            (
                XboxButton::DPadRight,
                p(-20.5, 1.0),
                Vec2::new(13.0, 12.0) * scale,
                false,
            ),
        ];

        let dpad_center = p(-33.0, 1.0);
        shaded_disc(
            &painter,
            dpad_center,
            19.0 * scale,
            40,
            168,
            Stroke::new(1.5 * scale, well_dark),
        );
        painter.rect_filled(
            Rect::from_center_size(dpad_center, Vec2::splat(12.0 * scale)),
            CornerRadius::ZERO,
            Color32::from_gray(98),
        );

        let mut clicked_btn = None;
        let pointer_pos = resp.interact_pointer_pos();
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
                if is_hovered || is_selected || is_pressed {
                    painter.text(
                        center - Vec2::new(0.0, 9.5 * scale),
                        Align2::CENTER_CENTER,
                        btn.short_name(),
                        active_condensed_font_id(&painter, 8.5 * scale),
                        Color32::WHITE,
                    );
                }
            } else if is_circle {
                let r = size.x * 0.5;
                if is_selected || is_pressed {
                    draw_circular_double_ring(&painter, center, r, 1.0);
                }

                if btn == XboxButton::LS || btn == XboxButton::RS {
                    painter.add(Shape::ellipse_filled(
                        center + Vec2::new(6.0, 2.0) * scale,
                        Vec2::new(21.0, 16.0) * scale,
                        Color32::from_black_alpha(17),
                    ));
                    shaded_disc(
                        &painter,
                        center,
                        r,
                        89,
                        26,
                        Stroke::new(1.3 * scale, well_dark),
                    );
                    let axis = if btn == XboxButton::LS {
                        snapshot.left_stick
                    } else {
                        snapshot.right_stick
                    };
                    let cap_center = center + Vec2::new(axis[0], -axis[1]) * (r * 0.34);
                    let (top, bottom) = if is_pressed || is_hovered {
                        (255, 255)
                    } else {
                        (29, 108)
                    };
                    shaded_disc(
                        &painter,
                        cap_center,
                        r * 0.76,
                        top,
                        bottom,
                        Stroke::new(1.6 * scale, well_dark),
                    );
                    painter.circle_stroke(
                        cap_center,
                        r * 0.66,
                        Stroke::new(scale, Color32::from_white_alpha(71)),
                    );
                } else if matches!(btn, XboxButton::Select | XboxButton::Start) {
                    let active = is_selected || is_pressed || is_hovered;
                    let fill = if active {
                        colors.ink
                    } else {
                        material(0xFF, 0xFF, 0xFF)
                    };
                    let icon_col = if active {
                        Color32::WHITE
                    } else {
                        material(0x6B, 0x5E, 0x76)
                    };
                    painter.circle(
                        center,
                        r,
                        fill,
                        Stroke::new(
                            1.1_f32,
                            if active {
                                Color32::WHITE
                            } else {
                                material(0xC2, 0xB8, 0xCE)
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
                            Rect::from_center_size(
                                center + Vec2::new(-1.0 * scale, -0.9 * scale),
                                bsz,
                            ),
                            CornerRadius::same(1),
                            st,
                            StrokeKind::Middle,
                        );
                        painter.rect(
                            Rect::from_center_size(
                                center + Vec2::new(1.0 * scale, 0.9 * scale),
                                bsz,
                            ),
                            CornerRadius::same(1),
                            fill,
                            st,
                            StrokeKind::Middle,
                        );
                    }
                } else {
                    let (fill, txt_col) = if is_selected || is_pressed || is_hovered {
                        (Color32::WHITE, colors.ink)
                    } else if is_warned {
                        (material(0x52, 0x38, 0x18), colors.accent)
                    } else {
                        (material(0x14, 0x0E, 0x18), Color32::WHITE)
                    };
                    let stroke_col = if is_selected || is_pressed || is_hovered {
                        shell_outline
                    } else if is_warned {
                        colors.accent
                    } else {
                        material(0x88, 0x7D, 0x94)
                    };
                    painter.circle_filled(
                        center + Vec2::splat(scale),
                        r,
                        Color32::from_black_alpha(45),
                    );
                    if is_selected || is_pressed || is_hovered || is_warned {
                        painter.circle(center, r, fill, Stroke::new(scale, stroke_col));
                    } else {
                        shaded_disc(&painter, center, r, 94, 5, Stroke::new(scale, stroke_col));
                    }
                    painter.text(
                        center + Vec2::new(0.0, 0.4),
                        Align2::CENTER_CENTER,
                        btn.short_name(),
                        active_condensed_font_id(&painter, 14.5 * scale),
                        txt_col,
                    );
                }
            } else {
                let arm_fill = if is_selected || is_pressed || is_hovered {
                    Color32::WHITE
                } else {
                    Color32::from_gray(match btn {
                        XboxButton::DPadUp => 60,
                        XboxButton::DPadDown => 189,
                        _ => 104,
                    })
                };
                if is_selected || is_pressed {
                    draw_rect_double_ring(&painter, hit_rect, CornerRadius::same(2), 1.0);
                }
                painter.rect(
                    hit_rect,
                    CornerRadius::same(1),
                    arm_fill,
                    Stroke::new(0.8 * scale, Color32::from_black_alpha(100)),
                    StrokeKind::Inside,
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

/// Share vertices across the face and rim so the shell cannot show through.
/// Fade the outside edge over one physical pixel at any display scale.
fn shaded_disc(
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

/// Mirror the right shoulder, tapered grip and palm arch across the center line.
pub(super) fn xbox_series_silhouette_points(cx: f32, cy: f32, scale: f32) -> Vec<Pos2> {
    let p = |dx: f32, dy: f32| Pos2::new(cx + dx * scale, cy + dy * scale);
    let mut outline_pts: Vec<Pos2> = Vec::new();
    let right_curves = [
        ([0.0, -82.0], [40.0, -82.0], [77.0, -82.0], [88.0, -65.0]),
        ([88.0, -65.0], [98.0, -50.0], [126.0, 31.0], [126.0, 53.0]),
        ([126.0, 53.0], [126.0, 72.0], [119.0, 84.0], [102.0, 88.0]),
        ([102.0, 88.0], [96.0, 90.0], [81.0, 69.0], [68.0, 53.0]),
        ([68.0, 53.0], [59.0, 42.0], [54.0, 38.0], [39.0, 38.0]),
        ([39.0, 38.0], [27.0, 38.0], [13.0, 37.8], [0.0, 37.8]),
    ];

    for (p0, c1, c2, p3) in right_curves {
        sample_cubic_bezier(
            p(p0[0], p0[1]),
            p(c1[0], c1[1]),
            p(c2[0], c2[1]),
            p(p3[0], p3[1]),
            10,
            &mut outline_pts,
        );
    }

    // Mirror left half in reverse order (skip duplicate center seam vertices)
    let mut left_pts = outline_pts.clone();
    left_pts.reverse();
    for pt in left_pts.into_iter().skip(1) {
        let dx = pt.x - cx;
        if dx.abs() > 0.05 {
            outline_pts.push(Pos2::new(cx - dx, pt.y));
        }
    }
    outline_pts
}

/// Ear-clipping triangulation for arbitrary simple polygons (handles concave palm arches
/// and grip tips cleanly without star-fan overlap or diagonal shading streaks).
pub(super) fn triangulate_polygon(pts: &[Pos2]) -> Vec<u32> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }

    // Compute signed area; ensure clockwise or counter-clockwise consistently
    let mut area2 = 0.0f32;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        area2 += a.x * b.y - b.x * a.y;
    }
    let ccw_sign = if area2 >= 0.0 { 1.0f32 } else { -1.0f32 };

    let mut remaining: Vec<usize> = (0..n).collect();
    let mut triangles = Vec::with_capacity((n - 2) * 3);
    let mut guard = n * n;

    let cross = |a: Pos2, b: Pos2, c: Pos2| -> f32 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    };

    let point_in_tri = |p: Pos2, a: Pos2, b: Pos2, c: Pos2| -> bool {
        let c1 = cross(a, b, p) * ccw_sign;
        let c2 = cross(b, c, p) * ccw_sign;
        let c3 = cross(c, a, p) * ccw_sign;
        c1 >= -1e-4 && c2 >= -1e-4 && c3 >= -1e-4
    };

    let mut idx = 0usize;
    while remaining.len() > 3 && guard > 0 {
        guard -= 1;
        let len = remaining.len();
        let prev_i = remaining[(idx + len - 1) % len];
        let curr_i = remaining[idx % len];
        let next_i = remaining[(idx + 1) % len];

        let a = pts[prev_i];
        let b = pts[curr_i];
        let c = pts[next_i];

        if cross(a, b, c) * ccw_sign > 1e-4 {
            let mut has_inside = false;
            for &other in &remaining {
                if other == prev_i || other == curr_i || other == next_i {
                    continue;
                }
                if point_in_tri(pts[other], a, b, c) {
                    has_inside = true;
                    break;
                }
            }
            if !has_inside {
                triangles.push(prev_i as u32);
                triangles.push(curr_i as u32);
                triangles.push(next_i as u32);
                remaining.remove(idx % len);
                if idx >= remaining.len() {
                    idx = 0;
                }
                continue;
            }
        }
        idx = (idx + 1) % len;
    }

    if remaining.len() == 3 {
        triangles.push(remaining[0] as u32);
        triangles.push(remaining[1] as u32);
        triangles.push(remaining[2] as u32);
    }

    triangles
}
