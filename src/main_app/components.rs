use super::theme::mix;
use super::*;
use egui::{Response, Sense, Ui, Widget};

pub(super) struct Click<'a> {
    text: &'a str,
    selected: bool,
    size: Option<Vec2>,
}
impl<'a> Click<'a> {
    pub fn new(text: &'a str, selected: bool) -> Self {
        Self {
            text,
            selected,
            size: None,
        }
    }
    pub fn wide(mut self, w: f32, h: f32) -> Self {
        self.size = Some(Vec2::new(w, h));
        self
    }
}
pub(super) fn motion(r: &Response, tag: &str, on: bool) -> f32 {
    r.ctx.animate_bool_with_time(r.id.with(tag), on, 0.13)
}

impl Widget for Click<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = FontId::proportional(13.);
        let label = ui
            .painter()
            .layout_no_wrap(self.text.into(), font, Color32::WHITE);
        let size = self.size.unwrap_or(Vec2::new(label.size().x + 24., 29.));
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        let hover = motion(&r, "hover", r.hovered() || r.has_focus());
        let press = motion(&r, "down", r.is_pointer_button_down_on());
        let selected = motion(&r, "selected", self.selected);
        let v = ui.visuals();
        let fill = mix(
            v.widgets.inactive.bg_fill,
            v.selection.bg_fill,
            0.18 * hover + 0.1 * press + selected,
        );
        let fill = mix(fill, Color32::WHITE, selected * hover * 0.19);
        let ink = mix(
            v.widgets.inactive.fg_stroke.color,
            v.selection.stroke.color,
            selected,
        );
        let p = ui.painter_at(rect);
        p.rect_filled(rect.shrink(press * 1.2 + 0.4 * (1.0 - hover)), 8, fill);
        p.galley_with_override_text_color(rect.center() - label.size() * 0.5, label, ink);
        r.on_hover_cursor(CursorIcon::PointingHand)
    }
}

pub(super) trait MotionUi {
    fn motion_button(&mut self, label: &str) -> Response;
    fn choice(&mut self, label: &str, selected: bool) -> Response;
    fn switch(&mut self, value: &mut bool, label: &str) -> Response;
    fn segment<T: PartialEq>(&mut self, value: &mut T, target: T, label: &str) -> Response;
}
impl MotionUi for Ui {
    fn motion_button(&mut self, label: &str) -> Response {
        self.choice(label, false)
    }
    fn choice(&mut self, label: &str, selected: bool) -> Response {
        self.add(Click::new(label, selected))
    }
    fn segment<T: PartialEq>(&mut self, value: &mut T, target: T, label: &str) -> Response {
        let mut r = self.choice(label, *value == target);
        if r.clicked() && *value != target {
            *value = target;
            r.mark_changed();
        }
        r
    }
    fn switch(&mut self, value: &mut bool, label: &str) -> Response {
        let v = self.visuals();
        let ink = v.widgets.inactive.fg_stroke.color;
        let text = self.painter().layout(
            label.into(),
            FontId::proportional(13.),
            ink,
            (self.available_width() - 46.).max(120.),
        );
        let (rect, mut r) = self.allocate_exact_size(
            Vec2::new(text.size().x + 46., text.size().y.max(24.)),
            Sense::click(),
        );
        if r.clicked() {
            *value = !*value;
            r.mark_changed();
        }
        let t = motion(&r, "switch", *value);
        let hover = motion(&r, "hover", r.hovered() || r.has_focus());
        let c = rect.left_center() + Vec2::X * 17.;
        let v = self.visuals();
        let p = self.painter();
        p.rect_filled(
            Rect::from_center_size(c, Vec2::new(34., 19.)),
            10,
            mix(
                v.widgets.noninteractive.bg_stroke.color,
                v.selection.bg_fill,
                t + hover * 0.18,
            ),
        );
        p.circle_filled(
            c + Vec2::X * (15. * t - 7.5),
            6.4 + hover * 0.6,
            mix(ink, v.selection.stroke.color, t),
        );
        p.galley(
            rect.left_center() + Vec2::new(43., -text.size().y * 0.5),
            text,
            ink,
        );
        r.on_hover_cursor(CursorIcon::PointingHand)
    }
}
