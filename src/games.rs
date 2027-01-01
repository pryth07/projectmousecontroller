use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};

mod catalog;
use catalog::Catalog;
mod artwork;
pub use artwork::load;
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub excluded: bool,
    pub pause: Option<bool>,
    pub hide: Option<bool>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub enabled: bool,
    pub pause: bool,
    pub hide: bool,
    pub fullscreen: bool,
    pub artwork: bool,
    pub rules: BTreeMap<String, Rule>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            enabled: true,
            pause: true,
            hide: true,
            fullscreen: false,
            artwork: true,
            rules: Default::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub path: String,
    pub name: String,
    pub id: Option<u32>,
    pub discord: Option<Arc<catalog::App>>,
}
pub struct Session {
    pub game: Game,
    pub since: Instant,
    pub focused: bool,
    pid: u32,
}
#[derive(Default)]
pub struct Runtime {
    pub options: Options,
    pub session: Option<Session>,
    pub disabled: bool,
    pub refresh: bool,
    pub rescan: bool,
    pub downloading: bool,
    pub offline: bool,
    pub discord_count: usize,
    pub count: usize,
    pub error: Option<String>,
}
pub static STATE: LazyLock<Mutex<Runtime>> = LazyLock::new(Default::default);
pub static PAUSE: AtomicBool = AtomicBool::new(false);
pub static HIDE: AtomicBool = AtomicBool::new(false);
pub static WAITING: AtomicBool = AtomicBool::new(false);
impl Runtime {
    pub fn policy(&self) -> (bool, bool) {
        let Some(s) = self
            .session
            .as_ref()
            .filter(|s| s.focused && self.options.enabled)
        else {
            return (self.disabled, false);
        };
        let r = self.options.rules.get(&s.game.path);
        (
            self.disabled || r.and_then(|r| r.pause).unwrap_or(self.options.pause),
            r.and_then(|r| r.hide).unwrap_or(self.options.hide),
        )
    }
    pub fn publish(&self) {
        let (pause, hide) = self.policy();
        PAUSE.store(pause, Ordering::Relaxed);
        HIDE.store(hide, Ordering::Relaxed);
    }
    pub fn save(&mut self) {
        if self.session.as_ref().is_some_and(|s| {
            !self.options.enabled
                || self
                    .options
                    .rules
                    .get(&s.game.path)
                    .is_some_and(|r| r.excluded)
        }) {
            self.session = None;
        }
        self.publish();
        self.error = save(&self.options)
            .err()
            .map(|e| format!("Cannot save games.json: {e}"));
    }
    fn observe(&mut self, hit: Option<(u32, Game)>, alive: bool) {
        if let Some((pid, game)) = hit {
            let since = self
                .session
                .as_ref()
                .filter(|s| s.pid == pid && s.game.path == game.path)
                .map_or_else(Instant::now, |s| s.since);
            self.session = Some(Session {
                game,
                pid,
                since,
                focused: true,
            });
        } else if !alive || !self.options.enabled {
            self.session = None;
        } else if let Some(s) = &mut self.session {
            s.focused = false;
        }
    }
}
fn save(options: &Options) -> std::io::Result<()> {
    fs::write("games.json.tmp", serde_json::to_vec_pretty(options)?)?;
    fs::rename("games.json.tmp", "games.json")
}
pub fn key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}
fn field<'a>(data: &'a str, label: &str) -> impl Iterator<Item = &'a str> {
    let tag = format!("\"{label}\"");
    data.lines().filter_map(move |line| {
        line.trim()
            .strip_prefix(&tag)?
            .trim()
            .strip_prefix('"')?
            .split('"')
            .next()
    })
}
pub fn steam() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let path: String = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .ok()?
            .get_value("SteamPath")
            .ok()?;
        Some(path.into())
    }
    #[cfg(not(windows))]
    {
        None
    }
}
fn library() -> Vec<Game> {
    let Some(root) = steam() else { return vec![] };
    let folders = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut roots = vec![root];
    for path in field(&folders, "path") {
        let p = PathBuf::from(path.replace("\\\\", "\\"));
        if !roots.contains(&p) {
            roots.push(p)
        }
    }
    let mut games = vec![];
    for root in roots {
        let apps = root.join("steamapps");
        for file in fs::read_dir(&apps).into_iter().flatten().flatten() {
            let p = file.path();
            if p.extension().is_none_or(|e| e != "acf") {
                continue;
            }
            let Ok(data) = fs::read_to_string(p) else {
                continue;
            };
            if let (Some(dir), Some(name), Some(id)) = (
                field(&data, "installdir").next(),
                field(&data, "name").next(),
                field(&data, "appid").next().and_then(|v| v.parse().ok()),
            ) {
                if !dir.is_empty() && ![228980, 431960, 250820].contains(&id) {
                    games.push(Game {
                        path: key(&apps.join("common").join(dir).to_string_lossy()) + "\\",
                        name: name.into(),
                        id: Some(id),
                        discord: None,
                    });
                }
            };
        }
    }
    games
}
fn detect(path: &str, full: bool, options: &Options, steam: &[Game], db: &Catalog) -> Option<Game> {
    if !options.enabled {
        return None;
    }
    let rule = options.rules.get(path);
    if rule.is_some_and(|r| r.excluded) {
        return None;
    }
    let exe = path.rsplit('\\').next()?;
    let app = db.lookup(path);
    let installed = steam.iter().find(|g| path.starts_with(&g.path));
    let known = match exe {
        "pathofexile2.exe" | "pathofexile2_x64.exe" | "pathofexile2steam.exe" => {
            Some(("Path of Exile 2", 2694490))
        }
        "pathofexile.exe" | "pathofexile_x64.exe" => Some(("Path of Exile", 238960)),
        "cs2.exe" => Some(("Counter-Strike 2", 730)),
        "eldenring.exe" => Some(("ELDEN RING", 1245620)),
        "gta5.exe" => Some(("Grand Theft Auto V", 271590)),
        "rdr2.exe" => Some(("Red Dead Redemption 2", 1174180)),
        "dota2.exe" => Some(("Dota 2", 570)),
        "cyberpunk2077.exe" => Some(("Cyberpunk 2077", 1091500)),
        "valorant-win64-shipping.exe" => Some(("VALORANT", 0)),
        "fortniteclient-win64-shipping.exe" => Some(("Fortnite", 0)),
        "league of legends.exe" => Some(("League of Legends", 0)),
        "minecraft.windows.exe" => Some(("Minecraft", 0)),
        "genshinimpact.exe" => Some(("Genshin Impact", 0)),
        _ => None,
    };
    let manual = rule.map(|r| r.name.trim()).filter(|s| !s.is_empty());
    if manual.is_none()
        && ([
            "explorer.exe",
            "steam.exe",
            "orbit.exe",
            "applicationframehost.exe",
            "chrome.exe",
            "msedge.exe",
            "firefox.exe",
            "discord.exe",
            "gamebar.exe",
        ]
        .contains(&exe)
            || app.is_none()
                && [
                    "launcher",
                    "crashhandler",
                    "crashreport",
                    "unins",
                    "helper",
                    "setup",
                    "anticheat",
                ]
                .iter()
                .any(|p| exe.contains(p)))
    {
        return None;
    }
    let name = manual
        .or_else(|| app.map(|a| a.name.as_str()))
        .or_else(|| installed.map(|g| g.name.as_str()))
        .or_else(|| known.map(|k| k.0))
        .or_else(|| (full && options.fullscreen).then_some(exe.trim_end_matches(".exe")))?;
    Some(Game {
        path: path.into(),
        name: name.into(),
        discord: app.cloned(),
        id: installed
            .and_then(|g| g.id)
            .or_else(|| app.and_then(|a| a.steam))
            .or_else(|| known.map(|k| k.1).filter(|id| *id != 0)),
    })
}
#[cfg(windows)]
fn process(pid: u32) -> Option<String> {
    use windows::{
        core::PWSTR,
        Win32::{Foundation::CloseHandle, System::Threading::*},
    };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        let result =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        result.ok()?;
        Some(key(&String::from_utf16_lossy(&buf[..n as usize])))
    }
}
#[cfg(windows)]
fn foreground() -> (u32, bool) {
    use windows::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    unsafe {
        let w = GetForegroundWindow();
        if w.0.is_null() {
            return (0, false);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        let mut r = RECT::default();
        let mut m = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let full = GetWindowRect(w, &mut r).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            && r == m.rcMonitor;
        (pid, full)
    }
}
#[cfg(not(windows))]
fn foreground() -> (u32, bool) {
    (0, false)
}
#[cfg(not(windows))]
fn process(_: u32) -> Option<String> {
    None
}
pub fn start(running: Arc<AtomicBool>) {
    let mut state = STATE.lock().unwrap();
    match fs::read("games.json").and_then(|b| Ok(serde_json::from_slice(&b)?)) {
        Ok(o) => state.options = o,
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            state.error = Some(format!("Cannot read games.json: {e}"))
        }
        _ => (),
    }
    drop(state);
    std::thread::spawn(move || {
        let rx = catalog::worker(running.clone());
        let mut db = Catalog::default();
        let mut steam = library();
        while running.load(Ordering::Relaxed) {
            if let Ok(updated) = rx.try_recv() {
                db = updated;
            }
            let enabled = STATE.lock().unwrap().options.enabled;
            let (pid, full) = if enabled { foreground() } else { (0, false) };
            let path = process(pid);
            let refresh = {
                let mut state = STATE.lock().unwrap();
                state.count = steam.len();
                state.discord_count = db.count;
                let hit = path
                    .as_ref()
                    .and_then(|p| detect(p, full, &state.options, &steam, &db))
                    .map(|game| (pid, game));
                let alive = state
                    .session
                    .as_ref()
                    .is_some_and(|s| s.pid != pid && process(s.pid).as_ref() == Some(&s.game.path));
                state.observe(hit, alive);
                state.publish();
                std::mem::take(&mut state.rescan)
            };
            if refresh {
                steam = library();
            }
            std::thread::sleep(Duration::from_millis(160));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_and_manual_mapping_are_independent() {
        let mut state = Runtime::default();
        let game = detect(
            "pathofexile2.exe",
            false,
            &state.options,
            &[],
            &Catalog::default(),
        )
        .unwrap();
        assert_eq!(game.name, "Path of Exile 2");
        state.observe(Some((11, game.clone())), false);
        let start = state.session.as_ref().unwrap().since;
        assert_eq!(state.policy(), (true, true));
        state.observe(None, true);
        assert_eq!(state.policy(), (false, false));
        state.disabled = true;
        assert_eq!(state.policy(), (true, false));
        state.disabled = false;
        state
            .options
            .rules
            .entry(game.path.clone())
            .or_default()
            .pause = Some(false);
        state.observe(Some((11, game)), true);
        assert_eq!(state.session.as_ref().unwrap().since, start);
        assert_eq!(state.policy(), (false, true));
        state.observe(None, false);
        assert!(state.session.is_none());
        assert_eq!(state.policy(), (false, false));
    }
    #[test]
    fn steam_manual_fullscreen_and_exclusions() {
        let mut opts = Options::default();
        let path = key("C:/Games/Test/Bin/Play.exe");
        let games = [Game {
            path: key("C:/Games/Test/"),
            name: "Steam name".into(),
            id: Some(42),
            discord: None,
        }];
        assert_eq!(
            detect(&path, false, &opts, &games, &Catalog::default())
                .unwrap()
                .id,
            Some(42)
        );
        assert!(detect(&path, true, &opts, &[], &Catalog::default()).is_none());
        opts.fullscreen = true;
        assert!(detect("explorer.exe", true, &opts, &[], &Catalog::default()).is_none());
        assert!(detect(&path, true, &opts, &[], &Catalog::default()).is_some());
        opts.rules.entry(path.clone()).or_default().name = "Manual name".into();
        assert_eq!(
            detect(&path, false, &opts, &games, &Catalog::default())
                .unwrap()
                .name,
            "Manual name"
        );
        opts.rules.get_mut(&path).unwrap().excluded = true;
        assert!(detect(&path, true, &opts, &games, &Catalog::default()).is_none());
        opts.enabled = false;
        assert!(detect("cs2.exe", true, &opts, &games, &Catalog::default()).is_none());
    }
}
