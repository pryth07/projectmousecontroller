use super::*;
use std::{f32::consts::TAU, io::Cursor, sync::mpsc};

const HOLD: f32 = 3.65;
pub(super) const END: f32 = 4.2;
const LEAD_IN: f32 = 0.5;
const FPS: f32 = 60.;

pub(super) fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// tools/orbit-art.cjs writes full, independent RGBA frames (APNG blend SOURCE).
// Decode a few frames ahead, and stop as soon as the intro is skipped.
fn frames() -> impl Iterator<Item = egui::ColorImage> {
    let data = include_bytes!("../../../assets/gesture.png");
    let mut reader = png::Decoder::new(Cursor::new(data)).read_info().unwrap();
    let count = reader.info().animation_control.unwrap().num_frames;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    (0..count).map(move |_| {
        let frame = reader.next_frame(&mut pixels).unwrap();
        egui::ColorImage::from_rgba_unmultiplied(
            [frame.width as usize, frame.height as usize],
            &pixels,
        )
    })
}

pub(super) struct Intro {
    texture: egui::TextureHandle,
    next: mpsc::Receiver<egui::ColorImage>,
    index: usize,
}
impl Intro {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        let mut stream = frames();
        let texture = ctx.load_texture("intro-stick", stream.next().unwrap(), Default::default());
        let (sender, next) = mpsc::sync_channel(5);
        std::thread::spawn(move || {
            for frame in stream {
                if sender.send(frame).is_err() {
                    break;
                }
            }
        });
        Self {
            texture,
            next,
            index: 0,
        }
    }

    pub(super) fn paint(&mut self, ui: &egui::Ui, c: Palette, t: f32) {
        let target = ((t - LEAD_IN).max(0.) * FPS).floor() as usize;
        let mut latest = None;
        while self.index < target {
            let Ok(frame) = self.next.try_recv() else {
                break;
            };
            latest = Some(frame);
            self.index += 1;
        }
        if let Some(frame) = latest {
            self.texture.set(frame, Default::default());
        }
        paint_logo(ui, c, t, self.texture.id(), true);
    }
}

// Opening setup directly or skipping the animation must not replay the gesture.
pub(super) fn show_logo(ui: &egui::Ui, c: Palette, logo: &mut Option<egui::TextureHandle>) {
    let texture = logo.get_or_insert_with(|| {
        let image = image::load_from_memory(include_bytes!("../../../assets/orbit-logo.png"))
            .unwrap()
            .into_rgba8();
        ui.ctx().load_texture(
            "setup-logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                &image,
            ),
            Default::default(),
        )
    });
    paint_logo(ui, c, HOLD, texture.id(), false);
}

fn paint_logo(ui: &egui::Ui, c: Palette, t: f32, texture: egui::TextureId, animated: bool) {
    let bounds = ui.max_rect();
    let p = ui.painter();
    let side = (bounds.height() * 0.36).clamp(112., 242.);
    let center = bounds.center() - Vec2::Y * 22.;
    let r = Rect::from_center_size(center, Vec2::splat(side));
    let ring = Ribbon::new(t, r, bounds.left());
    if animated {
        ring.draw(p, 0., 0.5);
    }
    p.image(
        texture,
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
    if animated {
        ring.draw(p, 0.5, 1.);
    }
    let label = ease((t - 2.73) / 0.48);
    p.text(
        center + Vec2::Y * (side * 0.48 + 12. + (1. - label) * 9.),
        Align2::CENTER_TOP,
        "Orbit",
        FontId::proportional(32.),
        with_alpha(c.text, label),
    );
}

fn gradient(t: f32) -> Color32 {
    let stops = [
        (0., [255, 28, 255]),
        (0.34, [252, 54, 153]),
        (0.68, [255, 105, 117]),
        (1., [255, 202, 106]),
    ];
    let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let i = stops
        .partition_point(|(s, _)| *s < t)
        .clamp(1, stops.len() - 1);
    let (a, x) = stops[i - 1];
    let (b, y) = stops[i];
    theme::mix(color(x), color(y), ((t - a) / (b - a)).clamp(0., 1.))
}
struct Ribbon {
    rect: Rect,
    left: f32,
    head: f32,
    tail: f32,
    growth: f32,
}
impl Ribbon {
    fn new(t: f32, rect: Rect, left: f32) -> Self {
        // Spend half the sweep approaching the stick. Keep the same velocity
        // curve through the bend instead of stopping to start the orbit.
        let progress = (t - (LEAD_IN + 0.14)) / 2.44;
        let sweep = ease(progress);
        Self {
            rect,
            left,
            head: -0.5 + sweep * (0.5 + sweep),
            tail: -0.5 * (1. - ease((progress - 0.20) / 0.55)),
            growth: ease((progress - 0.16) / 0.49),
        }
    }

    fn section(&self, u: f32) -> (Pos2, Vec2, f32) {
        // Same orthographic camera and ring radii as the 3D render.
        let scale = self.rect.width() / 3.35;
        let (s, c) = (-8_f32).to_radians().sin_cos();
        let (sv, cv) = 19_f32.to_radians().sin_cos();
        let angle = if u == 1. { 0. } else { u.max(0.) * TAU };
        let (z, x) = angle.sin_cos();
        let axis = Vec2::new(-c * x, cv * s * x - sv * z);
        let tangent = Vec2::new(c * z, -cv * s * z - sv * x);
        let mid = self.rect.center() - Vec2::Y * (scale * cv * 0.12) + axis * (scale * 1.3075);
        let thin = 1.1;
        let normal = |d: Vec2| Vec2::new(d.y, -d.x).normalized() * thin;
        let radius = scale * 0.2625;
        let full = axis * radius;
        let color = 0.5 + (mid.x - self.rect.center().x) / (scale * 3.06);
        if u < 0. {
            let v = 1. + 2. * u;
            let start = Pos2::new(self.left, mid.y + scale * 1.05);
            let bend = Pos2::new(mid.x, start.y);
            let a = start.lerp(bend, v);
            let b = bend.lerp(mid, v);
            // Offset the control point of each edge as well as its endpoint.
            // The two edges turn up together without pinching at the corner.
            let offset = Vec2::new(full.x, -radius * 0.65);
            let wide = offset * (2. * v * (1. - v)) + full * (v * v);
            let growth = self.growth * ease(v / 0.72);
            let half = normal(b - a) * (1. - growth) + wide * growth;
            return (a.lerp(b, v), half, color - u * 1.75);
        }
        let half = normal(tangent) * (1. - self.growth) + full * self.growth;
        (mid, half, color)
    }
    fn draw(&self, p: &egui::Painter, from: f32, to: f32) {
        let start = if from == 0. { self.tail } else { from };
        // Close once the gap falls below a pixel instead of drawing isolated dots.
        let gap_px = (1. - self.head) * self.rect.width() * p.ctx().pixels_per_point();
        let end = if gap_px < 1. { to } else { self.head.min(to) };
        if end <= start {
            return;
        }
        let mut m = egui::Mesh::default();
        let aa = 0.65 / p.ctx().pixels_per_point();
        let n = ((end - start) * 256.).ceil() as u32;
        for j in 0..=n {
            let u = if j == n {
                end
            } else {
                egui::lerp(start..=end, j as f32 / n as f32)
            };
            let (center, half, g) = self.section(u);
            // Keep a straight leading edge as the line becomes a wide band.
            // Reduce the soft fade to one mesh segment without narrowing the tip.
            let fade = egui::lerp(0.026..=1. / 256., self.growth);
            let tip = ease((self.head - u) / fade);
            let closing = ease((self.head - 0.9) / 0.1);
            let weight = tip + (1. - tip) * closing;
            let edge = half.normalized() * aa;
            let alpha = if u < 0. {
                ease((u - self.tail) / (-self.tail).clamp(0.001, 0.16))
            } else {
                1.
            };
            for (v, opacity) in [
                (half + edge, 0.),
                (half - edge, 1.),
                (edge - half, 1.),
                (-half - edge, 0.),
            ] {
                let col = gradient(g + v.x * 3.35 / (self.rect.width() * 3.06));
                m.colored_vertex(
                    center + v,
                    with_alpha(col, 0.89 * opacity * alpha * weight.sqrt()),
                );
            }
            if j > 0 {
                for i in (j - 1) * 4..(j - 1) * 4 + 3 {
                    m.add_triangle(i, i + 1, i + 4);
                    m.add_triangle(i + 1, i + 5, i + 4);
                }
            }
        }
        p.add(Shape::mesh(m));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gesture_starts_and_ends_in_logo_pose() {
        let start = Instant::now();
        let mut stream = frames();
        let first = stream.next().unwrap();
        assert_eq!(first.size, [320, 320]);
        let mut count = 1;
        let mut moved = false;
        let last = stream
            .inspect(|frame| {
                count += 1;
                moved |= frame.pixels != first.pixels;
            })
            .last()
            .unwrap();
        assert_eq!(count, 112);
        assert!(moved);
        assert!(first.pixels == last.pixels);
        assert_eq!(last.pixels[0], Color32::TRANSPARENT);
        eprintln!("Decoded {count} frames in {:?}", start.elapsed());
    }

    #[test]
    fn ribbon_widens_before_it_turns_around_the_stick() {
        let rect = Rect::from_center_size(Pos2::new(550., 370.), Vec2::splat(242.));
        let ring = |t| Ribbon::new(t, rect, 0.);
        assert_eq!(ring(LEAD_IN).head, -0.5);
        let incoming = ring(1.67);
        assert!(incoming.tail < incoming.head && incoming.head < 0.);
        let (_, width, _) = incoming.section(incoming.head - 0.03);
        assert!(width.y.abs() > 3.);
        assert!(ring(1.86).head.abs() < 0.001);
        assert_eq!(ring(3.09).head, 1.);
        assert_eq!(ring(HOLD).head, 1.);
    }

    #[test]
    fn ribbon_closes_and_widens_to_model_radii() {
        let rect = Rect::from_center_size(Pos2::new(550., 370.), Vec2::splat(242.));
        let ring = |t| Ribbon::new(t, rect, 0.);
        for i in 0..=90 {
            let r = ring(2. + i as f32 / 60.);
            assert_eq!(r.section(0.), r.section(1.));
            let (a, w, _) = r.section(0.);
            let (b, v, _) = r.section(-0.00001);
            assert!(a.distance(b) < 0.01 && (w - v).length() < 0.1);
        }
        let (mid, half, _) = ring(HOLD).section(0.);
        let unit = rect.width() / 3.35 * 8_f32.to_radians().cos();
        assert!(((mid + half).x - rect.center().x + unit * 1.57).abs() < 0.001);
        assert!(((mid - half).x - rect.center().x + unit * 1.045).abs() < 0.001);
    }
}
