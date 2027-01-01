use super::*;

impl MainApp {
    pub(super) fn render_appearance(&mut self, ui: &mut egui::Ui) {
        self.interface_size_picker(ui);
        ui.add_space(14.);
        ui.heading("Theme");
        ui.label("Choose a theme for Orbit. The analog wheel follows this theme. The main HUD keeps its own colors.");

        if let Some(mut editor) = self.theme_editor.take() {
            match editor.show(ui, &self.settings) {
                Decision::Keep => self.theme_editor = Some(editor),
                Decision::Cancel => (),
                Decision::Save => {
                    editor.commit(&mut self.settings);
                    self.unsaved_changes = true;
                    self.status_banner = Some((
                        "Preset applied. Use Save settings to keep it.".into(),
                        false,
                    ));
                }
            }
            return;
        }
        ui.add_space(8.);
        if ui.choice("+ Add custom theme", true).clicked() {
            self.theme_editor = Some(ThemeEditor::new(&self.settings, None));
        }
        for i in 0..self.settings.custom_themes.len() {
            ui.horizontal_wrapped(|ui| {
                let item = &self.settings.custom_themes[i];
                swatches(ui, item.colors.map(theme::unpack));
                let id = StudioTheme::Custom(i);
                if ui.choice(&item.name, self.settings.theme == id).clicked() {
                    self.settings.theme = id;
                    self.unsaved_changes = true;
                    self.status_banner = None;
                }
                if ui.motion_button("Edit / Rename").clicked() {
                    self.theme_editor = Some(ThemeEditor::new(&self.settings, Some(i)));
                }
            });
        }
        ui.add_space(12.);
        let width = (ui.available_width() - 20.) * 0.5;
        ui.horizontal(|ui| {
            for (preset, title, description) in [
                (
                    StudioTheme::ViceSunset,
                    "Vice Sunset",
                    "Coral, peach and midnight violet",
                ),
                (
                    StudioTheme::Monochrome,
                    "Monochrome",
                    "Graphite, silver and white",
                ),
            ] {
                let pal = self.settings.palette_for(preset);
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(width, width * 0.49 + 106.),
                    egui::Sense::click(),
                );
                let r = response.on_hover_cursor(CursorIcon::PointingHand);
                if r.clicked() && self.settings.theme != preset {
                    self.settings.theme = preset;
                    self.unsaved_changes = true;
                    self.status_banner = None;
                }
                let active = self.settings.theme == preset;
                let hover = components::motion(&r, "highlight", r.hovered() || r.has_focus());
                let accent = self.settings.palette().accent;
                let p = ui.painter();
                p.rect(
                    rect,
                    14,
                    pal.panel,
                    Stroke::new(
                        1.5_f32,
                        theme::mix(pal.line, accent, if active { 1. } else { hover * 0.55 }),
                    ),
                    StrokeKind::Inside,
                );
                let banner = Rect::from_min_size(
                    rect.min + Vec2::splat(12.),
                    Vec2::new(width - 24., width * 0.49),
                );
                scenery::coast(p, banner, pal, false);
                let pos = banner.left_bottom() + Vec2::new(5., 13.);
                p.text(
                    pos,
                    Align2::LEFT_TOP,
                    title,
                    FontId::proportional(18.),
                    pal.text,
                );
                p.text(
                    pos + Vec2::Y * 28.,
                    Align2::LEFT_TOP,
                    description,
                    FontId::proportional(12.),
                    pal.muted,
                );
                for (i, color) in [pal.sky[0], pal.sky[1], pal.accent, pal.sky[3]]
                    .into_iter()
                    .enumerate()
                {
                    p.circle_filled(pos + Vec2::new(6. + 20. * i as f32, 60.), 6., color);
                }
                let c = Pos2::new(rect.right() - 30., pos.y + 10.);
                p.circle_stroke(c, 9., Stroke::new(1.5_f32, pal.muted));
                if active {
                    p.circle_filled(c, 5.5, pal.accent);
                }
            }
        });
    }
}

use crate::config::CustomTheme;
use theme::{luminance, pack, unpack};

const LABELS: [&str; 4] = ["Base", "Surface", "Accent", "Text"];
enum Decision {
    Keep,
    Cancel,
    Save,
}
pub(super) struct ThemeEditor {
    index: Option<usize>,
    name: String,
    colors: [Color32; 4],
    hex: [String; 4],
    anchor: usize,
}

fn parse(s: &str) -> Option<Color32> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok().map(unpack)
}
fn hex(c: Color32) -> String {
    format!("#{:06X}", pack(c))
}
fn swatches(ui: &mut egui::Ui, colors: [Color32; 4]) {
    let (r, response) = ui.allocate_exact_size(Vec2::new(88., 22.), egui::Sense::hover());
    for (i, c) in colors.into_iter().enumerate() {
        let pos = r.left_center() + Vec2::X * (11. + 22. * i as f32);
        ui.painter().circle(
            pos,
            9.,
            c,
            Stroke::new(1_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
    }
    response.on_hover_text(colors.map(hex).join("  "));
}

// Keep the chosen channel exact. Shift the surrounding hues and adapt lightness
// so that the text sits on the opposite side of the brightness range.
fn suggestion(anchor: usize, color: Color32, offset: f32) -> [Color32; 4] {
    use egui::ecolor::Hsva;
    let src = Hsva::from(color);
    let hue = if src.s < 0.04 { 0.6 } else { src.h };
    let dark = match anchor {
        3 => luminance(color) > 0.179,
        _ => luminance(color) <= 0.179,
    };
    let background = if anchor == 2 { hue + offset } else { hue };
    let accent = if anchor == 2 { hue } else { hue + offset };
    let hsv = |h: f32, s, v| Color32::from(Hsva::new(h.rem_euclid(1.), s, v, 1.));
    let mut palette = if dark {
        [
            hsv(background, 0.38, 0.11),
            hsv(background, 0.29, 0.19),
            hsv(accent, 0.48, 1.),
            hsv(background, 0.03, 1.),
        ]
    } else {
        [
            hsv(background, 0.05, 0.96),
            Color32::WHITE,
            hsv(accent, 0.82, 0.51),
            hsv(background, 0.32, 0.08),
        ]
    };
    palette[anchor] = color;
    if anchor < 2 {
        let other = 1 - anchor;
        palette[other] = theme::mix(
            color,
            if (anchor == 0) == dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            0.09,
        );
        palette[3] = if dark { Color32::WHITE } else { Color32::BLACK };
    }
    palette
}

impl ThemeEditor {
    pub(super) fn new(settings: &AppSettings, index: Option<usize>) -> Self {
        let p = settings.palette();
        let (name, colors) = if let Some(i) = index {
            let item = &settings.custom_themes[i];
            (item.name.clone(), item.colors.map(unpack))
        } else {
            let name = (settings.custom_themes.len() + 1..)
                .map(|n| format!("Custom preset {n}"))
                .find(|name| {
                    !settings
                        .custom_themes
                        .iter()
                        .any(|item| item.name.eq_ignore_ascii_case(name))
                })
                .unwrap();
            (name, [p.base, p.panel, p.accent, p.text])
        };
        Self {
            index,
            name,
            colors,
            hex: colors.map(hex),
            anchor: 2,
        }
    }
    fn commit(self, settings: &mut AppSettings) {
        let item = CustomTheme {
            name: self.name.trim().into(),
            colors: self.colors.map(pack),
        };
        let i = if let Some(i) = self.index {
            settings.custom_themes[i] = item;
            i
        } else {
            settings.custom_themes.push(item);
            settings.custom_themes.len() - 1
        };
        settings.theme = StudioTheme::Custom(i);
    }
    fn show(&mut self, ui: &mut egui::Ui, settings: &AppSettings) -> Decision {
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Preset name");
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .desired_width(220.)
                    .char_limit(30),
            );
        });
        let name = self.name.trim();
        let valid_name = !name.is_empty()
            && !["Vice Sunset", "Monochrome"]
                .iter()
                .any(|s| s.eq_ignore_ascii_case(name))
            && !settings
                .custom_themes
                .iter()
                .enumerate()
                .any(|(i, p)| Some(i) != self.index && p.name.eq_ignore_ascii_case(name));
        if !valid_name {
            ui.label("Enter a unique preset name.");
        }
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            for (i, label) in LABELS.iter().enumerate() {
                ui.allocate_ui(Vec2::new(156., 56.), |ui| {
                    ui.vertical(|ui| {
                        ui.strong(*label);
                        ui.horizontal(|ui| {
                            let mut rgb =
                                [self.colors[i].r(), self.colors[i].g(), self.colors[i].b()];
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                self.colors[i] = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                self.hex[i] = hex(self.colors[i]);
                                self.anchor = i;
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.hex[i])
                                        .desired_width(94.)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .changed()
                            {
                                if let Some(c) = parse(&self.hex[i]) {
                                    self.colors[i] = c;
                                    self.anchor = i;
                                }
                            }
                        });
                    });
                });
            }
        });
        let invalid = self.hex.iter().position(|s| parse(s).is_none());
        if let Some(i) = invalid {
            ui.label(format!("{} needs six HEX digits, e.g. #FF918C.", LABELS[i]));
        }
        ui.add_space(8.);
        ui.strong(format!(
            "Suggestions based on {}  ·  {}",
            LABELS[self.anchor],
            hex(self.colors[self.anchor])
        ));
        ui.horizontal_wrapped(|ui| {
            for (label, offset) in [("Tonal", 0.), ("Analogous", 0.09), ("Complementary", 0.5)] {
                let colors = suggestion(self.anchor, self.colors[self.anchor], offset);
                ui.allocate_ui_with_layout(
                    Vec2::new(232., 32.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        swatches(ui, colors);
                        if ui.motion_button(label).clicked() {
                            self.colors = colors;
                            self.hex = colors.map(hex);
                        }
                    },
                );
            }
        });
        ui.add_space(10.);
        let pal = Palette::custom(self.colors);
        let (r, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 118.), egui::Sense::hover());
        let p = ui.painter();
        p.rect(
            r,
            12,
            pal.base,
            Stroke::new(1_f32, settings.palette().line),
            StrokeKind::Inside,
        );
        let panel = r.shrink(16.);
        p.rect_filled(panel, 9, pal.panel);
        let x = panel.left() + 16.;
        p.text(
            Pos2::new(x, panel.center().y - 12.),
            Align2::LEFT_CENTER,
            "Desktop mapping",
            FontId::proportional(18.),
            pal.text,
        );
        p.text(
            Pos2::new(x, panel.center().y + 14.),
            Align2::LEFT_CENTER,
            "Controller preview",
            FontId::proportional(13.),
            pal.muted,
        );
        let pill =
            Rect::from_center_size(panel.right_center() - Vec2::X * 68., Vec2::new(104., 32.));
        p.rect_filled(pill, 16, pal.accent);
        p.text(
            pill.center(),
            Align2::CENTER_CENTER,
            "Controls",
            FontId::proportional(14.),
            pal.ink,
        );
        let l = luminance(pal.text);
        if [pal.base, pal.panel].iter().any(|&c| {
            let b = luminance(c);
            (l.max(b) + 0.05) / (l.min(b) + 0.05) < 4.5
        }) {
            ui.label("Low contrast. Text may be difficult to read on Base or Surface.");
        }
        ui.add_space(8.);
        let mut decision = Decision::Keep;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    valid_name && invalid.is_none(),
                    Click::new("Apply preset", true),
                )
                .clicked()
            {
                decision = Decision::Save;
            }
            if ui.motion_button("Cancel").clicked() {
                decision = Decision::Cancel;
            }
        });
        ui.small("Use Save settings after applying to keep your preset.");
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_and_suggestions_preserve_selected_channel() {
        let c = unpack(0x00acfd);
        assert_eq!(parse(" #00acFD "), Some(c));
        assert_eq!(parse("00acfd"), Some(c));
        assert_eq!(hex(c), "#00ACFD");
        for invalid in ["#abc", "+12345", "#11223344", "gg0011"] {
            assert_eq!(parse(invalid), None);
        }
        for anchor in 0..4 {
            for offset in [0., 0.09, 0.5] {
                assert_eq!(suggestion(anchor, c, offset)[anchor], c);
            }
        }
    }
    #[test]
    fn preset_names_edit_and_reload() {
        let mut cfg = AppSettings::default();
        let mut draft = ThemeEditor::new(&cfg, None);
        assert_eq!(draft.name, "Custom preset 1");
        draft.colors[2] = unpack(0x23acce);
        draft.commit(&mut cfg);
        let second = ThemeEditor::new(&cfg, None);
        assert_eq!(second.name, "Custom preset 2");
        second.commit(&mut cfg);
        let mut edited = ThemeEditor::new(&cfg, Some(0));
        edited.name = " Lagoon ".into();
        edited.commit(&mut cfg);
        let restored: AppSettings =
            serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(restored.custom_themes.len(), 2);
        assert_eq!(ThemeEditor::new(&restored, None).name, "Custom preset 3");
        assert_eq!(restored.custom_themes[0].name, "Lagoon");
        assert_eq!(restored.palette().accent, unpack(0x23acce));
        assert_eq!(restored.theme, StudioTheme::Custom(0));
    }
}
