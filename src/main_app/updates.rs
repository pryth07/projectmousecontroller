use super::*;
use crate::updater::{self, Build, INSTALLED};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

enum Response {
    List(Vec<Build>),
    Download(Vec<u8>),
}

pub(super) struct Updates {
    channel_path: PathBuf,
    beta: bool,
    builds: Vec<Build>,
    last: Option<Instant>,
    job: Option<Receiver<Result<Response, String>>>,
    error: Option<String>,
    open: bool,
    modal: bool,
    selected: Option<Build>,
    downloading: bool,
}

impl Updates {
    pub(super) fn new(channel_path: PathBuf) -> Self {
        let beta = match std::fs::read_to_string(&channel_path).as_deref() {
            Ok("beta") => true,
            Ok("stable") => false,
            _ => INSTALLED.contains('-'),
        };
        Self {
            channel_path,
            beta,
            builds: vec![],
            last: None,
            job: None,
            error: None,
            open: false,
            modal: false,
            selected: None,
            downloading: false,
        }
    }
    fn start(&mut self, target: Option<Build>) {
        self.downloading = target.is_some();
        self.error = None;
        self.last = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let result = if let Some(b) = target {
                updater::download(&b).map(Response::Download)
            } else {
                updater::list().map(Response::List)
            };
            let _ = tx.send(result.map_err(|e| e.to_string()));
        });
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if self.job.is_none()
            && !self.modal
            && !cfg!(test)
            && self
                .last
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(21600))
        {
            self.start(None);
        }
        let Some(job) = &self.job else { return };
        let result = match job.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Update worker stopped".to_owned()),
        };
        self.job = None;
        self.downloading = false;
        match result {
            Ok(Response::List(builds)) => self.builds = builds,
            Ok(Response::Download(bytes)) => {
                let result = std::env::current_exe()
                    .map_err(|e| e.to_string())
                    .and_then(|path| {
                        updater::install(&path, &bytes).map_err(|e| e.to_string())?;
                        let _ = crate::RESTART.set(path);
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        Ok(())
                    });
                self.error = result.err();
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn available(&self) -> impl Iterator<Item = &Build> {
        self.builds.iter().filter(|b| self.beta || !b.beta)
    }
    fn frame(c: Palette) -> egui::Frame {
        egui::Frame::new()
            .fill(c.panel)
            .stroke(Stroke::new(1_f32, c.line))
            .corner_radius(16)
            .inner_margin(18)
    }
    pub(super) fn footer(&mut self, ui: &mut egui::Ui, rect: Rect, c: Palette, narrow: bool) {
        self.poll(ui.ctx());
        let next = self.available().find(|b| b.newer()).cloned();
        let busy = self.job.is_some();
        let r = ui
            .interact(
                rect,
                ui.id().with("installed version"),
                egui::Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if r.clicked() {
            self.open = !self.open
        }
        let hover = components::motion(&r, "active", r.hovered() || self.open);
        let p = ui.painter();
        p.rect_filled(rect, 13, theme::mix(c.panel, c.raised, hover));
        let center = rect.left_center() + Vec2::X * 11.;
        p.text(
            center - Vec2::Y * 8.,
            Align2::LEFT_CENTER,
            format!("v{INSTALLED}"),
            FontId::proportional(13.),
            c.text,
        );
        let hint = if self.downloading {
            "Downloading…"
        } else if busy {
            "Checking…"
        } else if next.is_some() {
            "Update available"
        } else if narrow {
            "Updates"
        } else {
            "Check for updates"
        };
        p.text(
            center + Vec2::Y * 9.,
            Align2::LEFT_CENTER,
            hint,
            FontId::proportional(11.),
            if next.is_some() { c.accent } else { c.muted },
        );
        let mut open = self.open;
        egui::Popup::from_response(&r)
            .open_bool(&mut open)
            .align(egui::RectAlign::TOP_START)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .frame(Self::frame(c))
            .width(284.)
            .show(|ui| {
                c.apply(ui);
                ui.set_width(248.);
                ui.label(
                    egui::RichText::new(format!("Installed  v{INSTALLED}"))
                        .color(c.muted)
                        .size(13.),
                );
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                    for (beta, title) in [(false, "Stable"), (true, "Beta")] {
                        if ui
                            .add(Click::new(title, self.beta == beta).wide(w, 34.))
                            .clicked()
                        {
                            self.beta = beta;
                            if std::fs::write(
                                &self.channel_path,
                                if beta { "beta" } else { "stable" },
                            )
                            .is_err()
                            {
                                self.error = Some("Cannot save update channel.".into());
                            }
                        }
                    }
                });
                ui.add_space(6.);
                if ui
                    .add_enabled(
                        !busy,
                        Click::new("Check for updates", false).wide(248., 32.),
                    )
                    .clicked()
                {
                    self.start(None)
                }
                if ui
                    .add_enabled(
                        self.job.is_none(),
                        Click::new("Other versions", false).wide(248., 32.),
                    )
                    .clicked()
                {
                    self.selected = None;
                    self.modal = true;
                }
                ui.add_space(6.);
                if let Some(err) = &self.error {
                    ui.colored_label(c.accent, err);
                } else if self.job.is_some() {
                    ui.label("Checking GitHub…");
                } else if let Some(build) = next {
                    if ui
                        .add(
                            Click::new(&format!("Update to v{}", build.version), true)
                                .wide(248., 34.),
                        )
                        .clicked()
                    {
                        self.selected = Some(build);
                        self.modal = true;
                    }
                } else {
                    ui.colored_label(
                        c.muted,
                        if self.available().next().is_none() {
                            "No releases on this channel yet."
                        } else {
                            "You're up to date"
                        },
                    );
                }
            });
        self.open = open && !self.modal;
    }

    pub(super) fn dialog(&mut self, ctx: &egui::Context, c: Palette, unsaved: bool) {
        if !self.modal {
            return;
        }
        let mut close = false;
        let response = egui::Modal::new(egui::Id::new("Orbit versions"))
            .frame(Self::frame(c))
            .show(ctx, |ui| {
                c.apply(ui);
                ui.set_width(396.);
                ui.heading("Other versions");
                ui.add_space(6.);
                ui.colored_label(
                    c.muted,
                    format!(
                        "{}   /   Installed v{INSTALLED}",
                        if self.beta { "Beta" } else { "Stable" }
                    ),
                );
                ui.add_space(14.);
                ui.label("Choose a version");
                let choices: Vec<_> = self
                    .available()
                    .filter(|b| b.version.to_string() != INSTALLED)
                    .cloned()
                    .collect();
                ui.add_enabled_ui(!self.downloading && !choices.is_empty(), |ui| {
                    ui.spacing_mut().interact_size.y = 35.;
                    egui::ComboBox::from_id_salt("version list")
                        .width(ui.available_width())
                        .height(150.)
                        .selected_text(
                            self.selected
                                .as_ref()
                                .map(Build::label)
                                .unwrap_or_else(|| "Choose a version".into()),
                        )
                        .show_ui(ui, |ui| {
                            for b in &choices {
                                if ui
                                    .selectable_label(
                                        self.selected
                                            .as_ref()
                                            .is_some_and(|s| s.version == b.version),
                                        b.label(),
                                    )
                                    .clicked()
                                {
                                    self.selected = Some(b.clone());
                                }
                            }
                        });
                });
                ui.add_space(10.);
                if self.downloading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Downloading and verifying…");
                    });
                } else if let Some(e) = &self.error {
                    ui.colored_label(c.accent, e);
                } else if choices.is_empty() {
                    ui.colored_label(c.muted, "No other versions on this channel yet.");
                } else if unsaved {
                    ui.colored_label(c.accent, "Save your changes before restarting Orbit.");
                } else {
                    ui.colored_label(
                        c.muted,
                        "Orbit will restart. Your settings will stay in place.",
                    );
                }
                ui.add_space(12.);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let action = if self.selected.as_ref().is_some_and(Build::newer) {
                        "Update"
                    } else {
                        "Roll back"
                    };
                    if ui
                        .add_enabled(
                            self.selected.is_some() && !unsaved && !self.downloading,
                            Click::new(action, true).wide(104., 34.),
                        )
                        .clicked()
                    {
                        self.start(self.selected.clone());
                    }
                    close = ui
                        .add_enabled(
                            !self.downloading,
                            Click::new("Cancel", false).wide(88., 34.),
                        )
                        .clicked();
                });
            });
        if !self.downloading && (close || response.should_close()) {
            self.modal = false;
            self.selected = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_popup_opens_and_shows_history() {
        for size in [Vec2::new(520., 400.), Vec2::new(1100., 790.)] {
            let ctx = egui::Context::default();
            let c = AppSettings::default().palette();
            let mut state = Updates::new(PathBuf::new());
            let mut frame = |events| {
                let input = egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                };
                ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let rect =
                            Rect::from_min_size(Pos2::new(12., size.y - 48.), Vec2::new(101., 41.));
                        state.footer(ui, rect, c, size.x < 680.);
                    });
                    state.dialog(ctx, c, false);
                })
            };
            let click = |pos| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    },
                ]
            };
            frame(vec![]);
            frame(click(Pos2::new(48., size.y - 25.)));
            frame(vec![]);
            let output = frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Other versions" => {
                        Some(t.pos + t.galley.size() / 2.)
                    }
                    _ => None,
                })
                .expect("open popup");
            frame(click(pos));
            frame(vec![]);
            assert!(state.modal);
        }
    }
}
