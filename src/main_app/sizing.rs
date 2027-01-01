use super::*;
use crate::config::InterfaceSize::{self, *};
use egui::{Event, RawInput, ViewportId};

const CHOICES: [(InterfaceSize, &str); 6] = [
    (Auto, "Auto"),
    (P90, "90%"),
    (P100, "100%"),
    (P115, "115%"),
    (P130, "130%"),
    (P150, "150%"),
];

fn scale(mode: InterfaceSize, size: Vec2) -> f32 {
    let desired = match mode {
        Auto => {
            ((size.x / 1100.).min(size.y / 790.) * 100.)
                .round()
                .clamp(90., 150.)
                / 100.
        }
        P90 => 0.9,
        P100 => 1.,
        P115 => 1.15,
        P130 => 1.3,
        P150 => 1.5,
    };
    // Keep the header and footer usable even when a large preset is selected.
    desired.min((size.x / 520.).min(size.y / 400.).max(0.9))
}

#[derive(Default)]
pub(super) struct Sizing {
    factor: f32,
    pointer: Option<Pos2>,
}

// Secondary windows share egui's zoom factor, so only change the root's input DPI.
// Their initial sizes and positions must still use the original desktop DPI.
pub(crate) fn desktop_ppp(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::new("desktop-ppp")))
        .unwrap_or_else(|| ctx.pixels_per_point())
}

impl Sizing {
    pub(super) fn apply(&mut self, ctx: &egui::Context, input: &mut RawInput, mode: InterfaceSize) {
        if input.viewport_id != ViewportId::ROOT {
            return;
        }
        let Some(info) = input.viewports.get_mut(&ViewportId::ROOT) else {
            return;
        };
        let native = info.native_pixels_per_point.unwrap_or(1.);
        let desktop = native * ctx.zoom_factor();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("desktop-ppp"), desktop));
        let prev = self.factor;
        let k = input
            .screen_rect
            .map_or(prev.max(0.9), |r| scale(mode, r.size()));
        self.factor = k;
        info.native_pixels_per_point = Some(native * k);
        let transform = egui::emath::TSTransform::from_scaling(1. / k);
        for rect in [
            &mut input.screen_rect,
            &mut info.inner_rect,
            &mut info.outer_rect,
        ]
        .into_iter()
        .flatten()
        {
            *rect = transform * *rect;
        }
        if let Some(size) = &mut info.monitor_size {
            *size /= k;
        }
        if prev != k {
            if let Some(pos) = self.pointer {
                input.events.insert(0, Event::PointerMoved(pos));
            }
        }
        for event in &mut input.events {
            match event {
                Event::PointerMoved(pos) | Event::PointerButton { pos, .. } => {
                    self.pointer = Some(*pos);
                    *pos = transform * *pos;
                }
                Event::PointerGone => self.pointer = None,
                Event::Touch { pos, .. } => *pos = transform * *pos,
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta,
                    ..
                } => *delta /= k,
                _ => (),
            }
        }
    }
}

impl MainApp {
    pub(super) fn interface_size_picker(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Interface size");
            if self.sizing.factor > 0. {
                ui.weak(format!("{:.0}% effective", self.sizing.factor * 100.));
            }
        });
        ui.weak("Auto follows the window size. Overlays keep their own scale.");
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in CHOICES {
                if ui
                    .add(Click::new(label, self.settings.interface_size == mode).wide(68., 30.))
                    .clicked()
                    && self.settings.interface_size != mode
                {
                    self.settings.interface_size = mode;
                    self.unsaved_changes = true;
                    self.status_banner = None;
                    ui.ctx().request_repaint();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_and_presets() {
        assert_eq!(scale(Auto, Vec2::new(1100., 790.)), 1.);
        assert_eq!(scale(Auto, Vec2::new(520., 400.)), 0.9);
        assert_eq!(scale(Auto, Vec2::new(1920., 1080.)), 1.37);
        for ((mode, _), expected) in CHOICES.into_iter().zip([1.5, 0.9, 1., 1.15, 1.3, 1.5]) {
            assert_eq!(scale(mode, Vec2::new(2560., 1440.)), expected);
            assert_eq!(
                serde_json::from_str::<InterfaceSize>(&serde_json::to_string(&mode).unwrap())
                    .unwrap(),
                mode
            );
        }
        assert_eq!(scale(P150, Vec2::new(520., 400.)), 1.);
        assert_eq!(
            serde_json::from_str::<AppSettings>("{}")
                .unwrap()
                .interface_size,
            Auto
        );
    }
    #[test]
    fn root_dpi_and_pointer_stay_aligned() {
        let ctx = egui::Context::default();
        let mut sizing = Sizing::default();
        for (mode, k) in [(P150, 1.5), (P100, 1.), (P90, 0.9)] {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 900.))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(1.25);
            if sizing.pointer.is_none() {
                input
                    .events
                    .push(Event::PointerMoved(Pos2::new(450., 225.)));
            }
            sizing.apply(&ctx, &mut input, mode);
            let out = ctx.run(input, |ctx| {
                assert!((ctx.content_rect().width() * k - 1200.).abs() < 0.01);
                assert!((ctx.pointer_hover_pos().unwrap().x * k - 450.).abs() < 0.01);
                assert_eq!(desktop_ppp(ctx), 1.25);
            });
            assert_eq!(out.pixels_per_point, 1.25 * k);
        }
        let mut child = RawInput {
            viewport_id: ViewportId::from_hash_of("HUD"),
            ..Default::default()
        };
        sizing.apply(&ctx, &mut child, P150);
        assert!(child.viewports[&ViewportId::ROOT]
            .native_pixels_per_point
            .is_none());
    }
}
