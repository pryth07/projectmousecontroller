use super::*;
use std::{collections::HashMap, io::Write, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: u64,
    pub name: String,
    pub cover: Option<String>,
    pub icon: Option<String>,
    pub steam: Option<u32>,
}
#[derive(Default)]
pub struct Catalog {
    by_exe: HashMap<String, Vec<(String, Arc<App>)>>,
    pub count: usize,
}

impl Catalog {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut db = Self::default();
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            name: String,
            executables: Option<Vec<serde_json::Value>>,
            cover_image_hash: Option<String>,
            icon_hash: Option<String>,
            third_party_skus: Option<Vec<serde_json::Value>>,
        }
        let rows: Vec<Entry> = serde_json::from_slice(bytes)?;
        for row in rows {
            let (Ok(id), Some(files)) = (row.id.parse(), row.executables) else {
                continue;
            };
            if row.name.trim().is_empty() {
                continue;
            }
            let valid = |s: &String| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
            let steam = row.third_party_skus.as_ref().and_then(|skus| {
                skus.iter().find(|s| s["distributor"] == "steam")?["id"]
                    .as_str()?
                    .parse()
                    .ok()
            });
            let app = Arc::new(App {
                id,
                name: row.name,
                cover: row.cover_image_hash.filter(valid),
                icon: row.icon_hash.filter(valid),
                steam,
            });
            let mut added = false;
            for file in files {
                if file["os"] != "win32" || file["is_launcher"] == true {
                    continue;
                }
                let Some(path) = file["name"].as_str() else {
                    continue;
                };
                let suffix = key(path.trim()).trim_start_matches('\\').to_string();
                if !suffix.ends_with(".exe") {
                    continue;
                }
                let exe = suffix.rsplit('\\').next().unwrap();
                db.by_exe
                    .entry(exe.into())
                    .or_default()
                    .push((suffix, app.clone()));
                added = true;
            }
            db.count += usize::from(added);
        }
        if db.count == 0 {
            return Err("No usable Windows entries".into());
        }
        Ok(db)
    }
    pub fn lookup(&self, path: &str) -> Option<&Arc<App>> {
        let entries = self.by_exe.get(path.rsplit('\\').next()?)?;
        let mut best = None;
        let mut length = 0;
        let mut ambiguous = false;
        for (suffix, app) in entries {
            if suffix.len() < length
                || !path
                    .strip_suffix(suffix)
                    .is_some_and(|p| p.is_empty() || p.ends_with('\\'))
            {
                continue;
            }
            if suffix.len() > length {
                length = suffix.len();
                best = Some(app);
                ambiguous = false;
            } else if best.is_some_and(|a| a.id != app.id) {
                ambiguous = true
            }
        }
        if ambiguous {
            None
        } else {
            best
        }
    }
    fn fetch(path: &Path) -> Result<Self> {
        let data = ureq::get("https://discord.com/api/v10/applications/detectable")
            .header("User-Agent", concat!("Orbit/", env!("CARGO_PKG_VERSION")))
            .config()
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .call()?
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_vec()?;
        let db = Self::parse(&data)?;
        if db.count < 1000 {
            return Err("Incomplete Discord catalog".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        tmp.write_all(&data)?;
        tmp.persist(path)?;
        Ok(db)
    }
}
pub fn worker(running: Arc<AtomicBool>) -> std::sync::mpsc::Receiver<Catalog> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let path = Path::new("./discord-games.json");
        let week = Duration::from_secs(7 * 86400);
        let mut next = Instant::now();
        if let Some(db) = fs::read(path).ok().and_then(|b| Catalog::parse(&b).ok()) {
            let age = path
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .unwrap_or(week);
            next += week.saturating_sub(age);
            let _ = tx.send(db);
        }
        while running.load(Ordering::Relaxed) {
            let refresh = {
                let mut s = STATE.lock().unwrap();
                let go =
                    std::mem::take(&mut s.refresh) || (s.options.enabled && Instant::now() >= next);
                s.downloading = go;
                go
            };
            if refresh {
                let result = Catalog::fetch(path);
                next = Instant::now()
                    + if result.is_ok() {
                        week
                    } else {
                        Duration::from_secs(3600)
                    };
                let mut s = STATE.lock().unwrap();
                s.downloading = false;
                s.offline = result.is_err();
                if let Ok(db) = result {
                    if tx.send(db).is_err() {
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    rx
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suffix_priority_and_ambiguity() {
        let db=Catalog::parse(br#"[
 {"id":"1","name":"A","executables":[{"os":"win32","name":"play.exe"},{"os":"win32","name":"start.exe","is_launcher":true}]},
 {"id":"2","name":"B","executables":[{"os":"win32","name":"Two/PLAY.exe"},{"os":"win32","name":"dup.exe"}]},
 {"id":"3","name":"C","executables":[{"os":"win32","name":"dup.exe"}]}]"#).unwrap();
        assert_eq!(db.lookup(&key("C:/Two/play.exe")).unwrap().id, 2);
        assert_eq!(db.lookup(&key("C:/NotTwo/play.exe")).unwrap().id, 1);
        assert!(db.lookup("dup.exe").is_none());
        assert!(db.lookup("start.exe").is_none());
        assert!(Catalog::parse(b"[]").is_err());
    }
    #[test]
    #[ignore = "requires public Discord API"]
    fn live_discord_cache() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("games.json");
        let db = Catalog::fetch(&path).unwrap();
        println!("Windows games {}", db.count);
        let offline = Catalog::parse(&fs::read(path).unwrap()).unwrap();
        let app = offline
            .lookup(&key("D:/Path of Exile 2/PathOfExile.exe"))
            .unwrap();
        assert_eq!(app.name, "Path of Exile 2");
        assert!(app.cover.is_some());
    }
}
