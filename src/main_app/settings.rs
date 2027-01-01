use super::*;

impl MainApp {
    pub(super) fn render_settings_tab(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.palette();
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.heading("Back in Orbit");
                ui.weak("Replay the animation that welcomed you to Orbit.");
            });
            if ui.add(Click::new("Play", true).wide(84., 32.)).clicked() {
                self.welcome.start(false);
            }
        });
        ui.add_space(6.);
        if ui.motion_button("Replay setup wizard").clicked() {
            self.welcome.start(true);
        }
        ui.add_space(14.);
        #[cfg(windows)]
        {
            ui.heading("Windows integration");
            let mut tray = self.desktop.close_to_tray;
            if ui.switch(&mut tray, "Close to system tray").changed() {
                self.desktop.set_tray(tray);
            }
            ui.weak("Keep controller input and overlays active. Right-click the tray icon to exit Orbit.");
            let mut startup = self.desktop.startup;
            if ui.switch(&mut startup, "Run at startup").changed() {
                self.desktop.set_startup(startup);
            }
            ui.weak(if self.desktop.close_to_tray {
                "Start in the tray when you sign in to Windows."
            } else {
                "Open Orbit when you sign in to Windows."
            });
            if let Some(error) = &self.desktop.error {
                ui.colored_label(colors.accent, error);
            }
            ui.add_space(12.);
        }
        self.battery_panel(ui);
        self.profile_panel(ui);
        ui.heading("Input settings");
        if ui
            .switch(
                &mut self.settings.wireless_dongle,
                "Show 2.4 GHz wireless connection",
            )
            .changed()
        {
            self.unsaved_changes = true;
            self.status_banner = None;
        }
        ui.weak("For USB receivers that appear as wired controllers. Battery level depends on device support.");
        ui.add_space(8.0);
        let avail_w = ui.available_width();
        let two_cols = avail_w >= 640.0;
        let col_w = if two_cols {
            ((avail_w - 12.0) * 0.5).max(240.0)
        } else {
            avail_w
        };

        let render_cursor_card = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((col_w - 28.0).max(200.0));
                        ui.label(
                            egui::RichText::new("Cursor & triggers")
                                .color(colors.text)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(10.0);

                        let mut changed = false;
                        let mut sim = app.force_demo.load(Ordering::Relaxed);
                        if ui.switch(&mut sim, "Simulate controller input").changed() {
                            app.force_demo.store(sim, Ordering::Relaxed);
                        }
                        ui.add_space(8.0);

                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.default_speed,
                                    200.0..=3000.0,
                                )
                                .text("Cursor Speed (px/s)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.focus_multiplier,
                                    0.1..=1.0,
                                )
                                .text("Focus Multiplier (RT)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.fast_multiplier,
                                    1.0..=4.0,
                                )
                                .text("Fast Multiplier (LT)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.left_stick_deadzone,
                                    0.02..=0.45,
                                )
                                .text("Left Stick Deadzone"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.cursor.response_curve,
                                    1.0..=3.0,
                                )
                                .text("Response Curve"),
                            )
                            .changed();

                        if changed {
                            app.apply_live_settings();
                        }
                    });
                });
        };

        let render_scroll_card = |app: &mut MainApp, ui: &mut egui::Ui| {
            egui::Frame::NONE
                .fill(colors.panel)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((col_w - 28.0).max(200.0));
                        ui.label(
                            egui::RichText::new("Scrolling & navigation")
                                .color(colors.text)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(10.0);

                        let mut changed = false;
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut app.settings.scroll.speed, 2.0..=50.0)
                                    .text("Right Stick Scroll Speed"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut app.settings.scroll.right_stick_deadzone,
                                    0.02..=0.45,
                                )
                                .text("Right Stick Deadzone"),
                            )
                            .changed();
                        changed |= ui
                            .switch(&mut app.settings.scroll.invert_y, "Invert Vertical Scroll")
                            .changed();
                        changed |= ui
                            .switch(
                                &mut app.settings.scroll.invert_x,
                                "Invert Horizontal Scroll",
                            )
                            .changed();

                        ui.add_space(8.0);
                        ui.separator();
                        ui.label(egui::RichText::new("Alt + Tab").strong());
                        changed |= ui.switch(
                            &mut app.settings.native_alt_tab_dpad,
                            "Use Windows D-pad navigation",
                        ).changed();
                        ui.weak("Avoid sending extra arrow keys in Alt + Tab. Turn off if the selection does not move.");

                        if changed {
                            app.apply_live_settings();
                        }
                    });
                });
        };

        if two_cols {
            ui.horizontal(|ui| {
                render_cursor_card(self, ui);
                ui.add_space(12.0);
                render_scroll_card(self, ui);
            });
        } else {
            render_cursor_card(self, ui);
            ui.add_space(10.0);
            render_scroll_card(self, ui);
        }
    }
}

impl MainApp {
    fn battery_panel(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.palette();
        let Ok(state) = self.overlay_state.read() else {
            return;
        };
        let power = state.power.clone();
        let windows = state.battery.clone();
        drop(state);
        let mut h = power.history.clone();
        let mut reset = false;
        let mut calibrate = false;
        egui::Frame::NONE.fill(colors.panel).corner_radius(14).inner_margin(14).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui|{
                ui.heading("Controller battery");
                ui.segment(&mut h.estimated,true,"Estimate");
                ui.segment(&mut h.estimated,false,"Windows");
            });
            ui.add_space(6.);
            let cycle=&mut h.cycles[h.slot];
            if h.estimated {
                let seconds=cycle.seconds as u64;
                let remaining=(cycle.hours*3600.-cycle.seconds).max(0.) as u64;
                ui.horizontal_wrapped(|ui|{
                    ui.colored_label(colors.accent,egui::RichText::new(cycle.display()).size(18.));
                    ui.label(format!("{}h {:02}m connected    /    ~{}h {:02}m left",seconds/3600,seconds/60%60,remaining/3600,remaining/60%60));
                    ui.weak(if power.connected(){"Tracking"}else{"Paused · controller disconnected"});
                });
                ui.add(egui::ProgressBar::new((cycle.percent()/100.) as f32).fill(colors.accent).desired_height(5.));
                ui.horizontal_wrapped(|ui|{
                    ui.label("Full charge runtime");
                    if ui.add(egui::DragValue::new(&mut cycle.hours).speed(0.1).range(0.1..=500.).suffix(" h").max_decimals(2)).changed(){
                        cycle.calibrated=false;
                    }
                    if cycle.calibrated{ui.weak("Based on your last calibration");}
                });
                ui.horizontal_wrapped(|ui|{
                    reset=ui.motion_button("Fully charged · Reset to 100%").clicked();
                    calibrate=ui.add_enabled(cycle.confirmed_full && !cycle.marked && cycle.seconds>0. && power.connected(),Click::new("LED blinking · Calibrate",false)).clicked();
                });
                ui.weak(if cycle.marked{"Calibration saved. Reset after the next full charge."}else if !cycle.confirmed_full{"Initial estimate. Reset at full charge, then mark the first low battery blink as 15%."}else{"At the first low battery blink, calibrate to set the current estimate to 15%."});
            }else{
                ui.strong(if power.connected(){windows.as_deref().unwrap_or("Reading battery…")}else{"Controller disconnected"});
                ui.weak("Uses XInput or Windows Gaming Input. Some USB receivers always report 100%.");
            }
            ui.switch(&mut h.notify,"Low battery alert at 15% or Windows Low");
            ui.weak(format!("Controller slot {} · Saved automatically on this PC. Time counts only while the app runs and the controller is connected.",h.slot+1));
            if let Some(error)=&power.error{ui.colored_label(colors.accent,error);}
        });
        if reset {
            h.cycles[h.slot].reset();
        }
        if calibrate {
            h.cycles[h.slot].calibrate();
        }
        if h != power.history {
            if let Ok(mut state) = self.overlay_state.write() {
                state.power.set(h);
            }
        }
        ui.add_space(10.);
    }
}
