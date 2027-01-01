use super::*;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
#[derive(Default)]
pub(super) struct Profiles {
    dialog: Option<(bool, Receiver<Result<Option<PathBuf>, String>>)>,
    pending: Option<(PathBuf, AppSettings)>,
    message: String,
}

#[cfg(windows)]
pub(super) fn choose(export: bool, game: bool) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows::{
        core::{w, PWSTR},
        Win32::UI::Controls::Dialogs::*,
    };
    let mut buf = vec![0u16; 32768];
    if export {
        for (dst, c) in buf.iter_mut().zip("controller-profile.json".encode_utf16()) {
            *dst = c;
        }
    }
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: if game { w!("Game executable (*.exe)\0*.exe\0") } else { w!("Controller profile (*.json)\0*.json\0") },
        lpstrDefExt: if game { w!("exe") } else { w!("json") },
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_EXPLORER
            | if export {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    unsafe {
        let ok = if export {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        };
        if !ok.as_bool() {
            let err = CommDlgExtendedError();
            return if err.0 == 0 {
                Ok(None)
            } else {
                Err(format!("File dialog failed ({})", err.0))
            };
        }
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(Some(std::ffi::OsString::from_wide(&buf[..end]).into()))
}
#[cfg(not(windows))]
pub(super) fn choose(_: bool, _: bool) -> Result<Option<PathBuf>, String> {
    Err("Requires Windows".into())
}

fn decode(bytes: &[u8]) -> Result<AppSettings, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if !value.get("bindings").is_some_and(|b| b.is_object()) {
        return Err("Missing controller bindings".into());
    }
    let settings: AppSettings = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if settings.bindings.len() != settings.parsed_bindings().len()
        || settings
            .wheel_actions
            .keys()
            .any(|s| !crate::radial::NAMES.contains(&s.as_str()))
        || settings
            .shift_bindings
            .keys()
            .chain(settings.bindings.keys())
            .any(|key| {
                key.split('+')
                    .any(|s| XboxButton::from_config_str(s).is_none())
            })
        || matches!(settings.theme,StudioTheme::Custom(i) if i>=settings.custom_themes.len())
        || settings.controller_index > 3
        || !(0. ..1.).contains(&settings.cursor.left_stick_deadzone)
        || !(0. ..1.).contains(&settings.scroll.right_stick_deadzone)
    {
        return Err("Invalid controls, theme or controller settings".into());
    }
    Ok(settings)
}

impl Profiles {
    fn file(
        &mut self,
        path: &Path,
        export: bool,
        settings: &AppSettings,
    ) -> Result<String, String> {
        if export {
            settings.save(path)?;
            Ok(format!("Exported to {}", path.display()))
        } else {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            self.pending = Some((path.to_owned(), decode(&bytes)?));
            Ok(String::new())
        }
    }
}
impl MainApp {
    pub(super) fn profile_panel(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.palette();
        egui::Frame::NONE.fill(colors.panel).stroke(Stroke::new(1_f32,colors.line)).corner_radius(14).inner_margin(14).show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.heading("Controller profile");
        ui.label(
            "JSON includes mappings, layers, macros, wheel, overlays, themes and input settings.",
        );
        if let Some((export, rx)) = &self.profiles.dialog {
            ui.label("Choose a file in the Windows dialog…");
            let export = *export;
            let result=match rx.try_recv(){
                Ok(result)=>Some(result),
                Err(mpsc::TryRecvError::Empty)=>None,
                Err(mpsc::TryRecvError::Disconnected)=>Some(Err("File dialog closed unexpectedly".into())),
            };
            if let Some(result) = result {
                self.profiles.dialog = None;
                self.profiles.message = match result {
                    Ok(Some(path)) => self
                        .profiles
                        .file(&path, export, &self.settings)
                        .unwrap_or_else(|e| format!("Profile error: {e}")),
                    Ok(None) => String::new(),
                    Err(e) => e,
                };
            }
        } else if let Some((path, cfg)) = &self.profiles.pending {
            ui.label(format!(
                "{}   ·   {} bindings   ·   {} macros   ·   {} wheel slots",
                path.display(),
                cfg.bindings.len(),
                cfg.macros.len(),
                cfg.wheel_actions.len()
            ));
            ui.label("Replace current settings, including unsaved edits? Only apply trusted profiles. Save settings to keep the import.");
            ui.horizontal(|ui| {
                if ui.choice("Apply profile", true).clicked() {
                    let (_, cfg) = self.profiles.pending.take().unwrap();
                    self.settings = cfg;
                    self.edit_shift = false;
                    self.selected_target = EditorTarget::Button(XboxButton::A);
                    self.selected_macro_idx = 0;
                    self.selected_macro_to_bind = self
                        .settings
                        .macros
                        .first()
                        .map(|m| m.name.clone())
                        .unwrap_or_default();
                    self.theme_editor = None;
                    self.apply_live_settings();
                    self.load_target_into_editor();
                    self.status_banner = None;
                    self.profiles.message = "Profile applied. Save settings to keep it.".into();
                } else if ui.motion_button("Cancel").clicked() {
                    self.profiles.pending = None;
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                for (label, export) in [("Import profile", false), ("Export profile", true)] {
                    if ui.motion_button(label).clicked() {
                        let (tx, rx) = mpsc::channel();
                        self.profiles.dialog = Some((export, rx));
                        self.profiles.message.clear();
                        std::thread::spawn(move || {
                            let _ = tx.send(choose(export, false));
                        });
                    }
                }
            });
        }
        if !self.profiles.message.is_empty() {
            ui.label(&self.profiles.message);
        }
        ui.add_space(8.);
        ui.separator();
        ui.add_space(4.);
        ui.heading("Virtual keyboard");
        ui.label("Assign via Speed / System. D-pad or left stick to move, A to type, B to close.");
        let key = "LB+RB+X";
        if self.settings.radial_enabled && !self.settings.bindings.contains_key(key) {
            if ui.motion_button("Assign keyboard to LB + RB + X").clicked() {
                self.settings
                    .bindings
                    .insert(key.into(), BindingConfig::Keyboard { label: None });
                self.apply_live_settings();
                self.load_target_into_editor();
                self.status_banner = None;
            }
        }
        for (key, action) in &self.settings.bindings {
            if matches!(action, BindingConfig::Keyboard { .. }) {
                ui.strong(format!("Keyboard shortcut   {key}"));
            }
        }
        });
        ui.add_space(12.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_roundtrip_and_invalid_input() {
        let mut cfg = AppSettings::default();
        cfg.wheel_actions
            .insert("Right".into(), BindingConfig::Keyboard { label: None });
        cfg.theme = StudioTheme::Monochrome;
        let mut profiles = Profiles::default();
        let path = std::env::temp_dir().join(format!(
            "xbox-studio-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        profiles.file(&path, true, &cfg).unwrap();
        profiles
            .file(&path, false, &AppSettings::default())
            .unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            serde_json::to_value(cfg).unwrap(),
            serde_json::to_value(profiles.pending.unwrap().1).unwrap()
        );
        assert!(decode(b"{}").is_err());
        assert!(decode(br#"{ "bindings": { "Invalid": {} } }"#).is_err());
        assert!(decode(br#"{ "bindings": {} }"#).is_ok());
    }
}
