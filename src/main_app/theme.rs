use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub base: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub muted: Color32,
    pub text: Color32,
    pub ink: Color32,
    pub sky: [Color32; 4],
}

pub(super) fn unpack(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub(super) fn pack(c: Color32) -> u32 {
    u32::from_be_bytes([0, c.r(), c.g(), c.b()])
}

pub(super) fn luminance(c: Color32) -> f32 {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| {
        let x = v as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

impl AppSettings {
    pub(crate) fn palette(&self) -> Palette {
        self.palette_for(self.theme)
    }
    pub(super) fn palette_for(&self, preset: StudioTheme) -> Palette {
        if let StudioTheme::Custom(i) = preset {
            if let Some(entry) = self.custom_themes.get(i) {
                return Palette::custom(entry.colors.map(unpack));
            }
        }

        let rgb = unpack;
        match preset {
            StudioTheme::ViceSunset | StudioTheme::Custom(_) => Palette {
                base: rgb(0x110f1d),
                panel: rgb(0x1c192b),
                raised: rgb(0x30293f),
                line: rgb(0x40384e),
                accent: rgb(0xff918c),
                muted: rgb(0xbcb3ce),
                text: rgb(0xfff8f4),
                ink: rgb(0x23132b),
                sky: [0x433777, 0xb9559b, 0xff8a78, 0xffcf93].map(rgb),
            },
            StudioTheme::Monochrome => Palette {
                base: rgb(0x101010),
                panel: rgb(0x1b1b1b),
                raised: rgb(0x303030),
                line: rgb(0x404040),
                accent: rgb(0xeeeeee),
                muted: rgb(0xb5b5b5),
                text: Color32::WHITE,
                ink: rgb(0x121212),
                sky: [0x333333, 0x646464, 0x979797, 0xdadada].map(rgb),
            },
        }
    }
}

pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::button_renderer::lerp_color_alpha(a, b, t, 1.0)
}

impl Palette {
    pub fn custom([base, panel, accent, text]: [Color32; 4]) -> Self {
        let ink = if luminance(accent) > 0.179 {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        Self {
            base,
            panel,
            accent,
            text,
            ink,
            raised: mix(panel, text, 0.09),
            line: mix(panel, text, 0.22),
            muted: mix(panel, text, 0.78),
            sky: [
                mix(base, accent, 0.3),
                mix(panel, accent, 0.65),
                accent,
                mix(accent, Color32::WHITE, 0.45),
            ],
        }
    }

    // Only style this UI subtree. The transparent Windows viewports share its context.
    pub fn apply(self, ui: &mut egui::Ui) {
        let style = ui.style_mut();
        style.animation_time = 0.14;
        style.spacing.item_spacing = Vec2::new(8., 6.);
        style.spacing.interact_size.y = 27.;
        style.spacing.button_padding = Vec2::new(11., 5.);
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(22.));
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.5));
        let v = &mut style.visuals;
        v.panel_fill = self.base;
        v.window_fill = self.panel;
        v.extreme_bg_color = self.base;
        v.faint_bg_color = self.panel;
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.5_f32, self.ink);
        v.slider_trailing_fill = true;
        v.weak_text_color = Some(self.muted);
        v.interact_cursor = Some(CursorIcon::PointingHand);
        let w = &mut v.widgets;
        for (state, bg, fg) in [
            (&mut w.noninteractive, self.panel, self.muted),
            (&mut w.inactive, self.raised, self.text),
            (
                &mut w.hovered,
                mix(self.raised, self.accent, 0.18),
                self.text,
            ),
            (&mut w.active, self.raised, self.text),
            (&mut w.open, self.raised, self.accent),
        ] {
            state.bg_fill = bg;
            state.weak_bg_fill = bg;
            state.fg_stroke = Stroke::new(1.4_f32, fg);
            state.bg_stroke = Stroke::NONE;
            state.corner_radius = CornerRadius::same(7);
            state.expansion = 0.;
        }
        w.noninteractive.bg_stroke = Stroke::new(1_f32, self.line);
    }
}
