use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read, Write},
    path::Path,
    time::Duration,
};

pub const INSTALLED: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "pryth07/projectmousecontroller";
const LIMIT: u64 = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Clone)]
pub struct Build {
    pub version: Version,
    pub beta: bool,
    pub size: u64,
    digest: String,
}

impl Build {
    fn from_release(r: Release) -> Option<Self> {
        let version = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
        if r.draft || !version.build.is_empty() {
            return None;
        }
        let name = format!("Orbit-v{version}-windows-x64.zip");
        let asset = r
            .assets
            .into_iter()
            .find(|a| a.name == name && (1..=LIMIT).contains(&a.size))?;
        let digest = asset.digest?;
        let hash = digest.strip_prefix("sha256:")?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Self {
            beta: r.prerelease || !version.pre.is_empty(),
            version,
            size: asset.size,
            digest,
        })
    }
    pub fn label(&self) -> String {
        format!(
            "v{}  ·  {}  ·  {:.1} MiB",
            self.version,
            if self.beta { "Beta" } else { "Stable" },
            self.size as f64 / 1048576.
        )
    }
    pub fn newer(&self) -> bool {
        self.version > Version::parse(INSTALLED).unwrap()
    }
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut response = ureq::get(url)
        .header("User-Agent", concat!("Orbit/", env!("CARGO_PKG_VERSION")))
        .config()
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .call()?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()?)
}

pub fn list() -> Result<Vec<Build>> {
    let mut builds = Vec::new();
    for page in 1..=10 {
        let bytes = get(
            &format!("https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}"),
            8 * 1024 * 1024,
        )?;
        let releases: Vec<Release> = serde_json::from_slice(&bytes)?;
        let last = releases.len() < 100;
        builds.extend(releases.into_iter().filter_map(Build::from_release));
        if last {
            break;
        }
    }
    builds.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(builds)
}

pub fn download(build: &Build) -> Result<Vec<u8>> {
    let v = &build.version;
    let bytes = get(
        &format!("https://github.com/{REPO}/releases/download/v{v}/Orbit-v{v}-windows-x64.zip"),
        build.size,
    )?;
    unpack(build, bytes)
}

fn unpack(build: &Build, bytes: Vec<u8>) -> Result<Vec<u8>> {
    if bytes.len() as u64 != build.size
        || format!("sha256:{:x}", Sha256::digest(&bytes)) != build.digest
    {
        return Err("ZIP integrity check failed".into());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut exe = Vec::new();
    archive
        .by_name("Orbit.exe")?
        .take(LIMIT + 1)
        .read_to_end(&mut exe)?;
    if exe.len() as u64 > LIMIT || exe.len() < 64 || !exe.starts_with(b"MZ") {
        return Err("Invalid executable".into());
    }
    let offset = u32::from_le_bytes(exe[60..64].try_into()?) as usize;
    if !exe
        .get(offset..)
        .is_some_and(|h| h.starts_with(b"PE\0\0\x64\x86"))
    {
        return Err("Expected a Windows x64 executable".into());
    }
    Ok(exe)
}

// Windows allows renaming the running image. Stage on the same volume before moving it.
pub fn install(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut stage = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing app directory")?)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    let backup = path.with_extension("exe.previous");
    if backup.exists() {
        std::fs::remove_file(&backup)?;
    }
    std::fs::rename(path, &backup)?;
    if let Err(err) = stage.persist_noclobber(path) {
        std::fs::rename(&backup, path)
            .map_err(|_| format!("Restore {} manually", backup.display()))?;
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_filter() {
        let release = |tag: &str, draft| Release {
            tag_name: tag.into(),
            draft,
            prerelease: false,
            assets: vec![Asset {
                name: format!("Orbit-{tag}-windows-x64.zip"),
                size: 1,
                digest: Some(format!("sha256:{}", "a".repeat(64))),
            }],
        };
        assert!(Build::from_release(release("v1.0.0", true)).is_none());
        assert!(Build::from_release(release("v../test", false)).is_none());
        let beta = Build::from_release(release("v1.0.0-beta", false)).unwrap();
        assert!(beta.beta);
        assert!(
            beta.version
                < Build::from_release(release("v1.0.0", false))
                    .unwrap()
                    .version
        );
        assert!(unpack(&beta, vec![1]).is_err());
    }
    #[test]
    fn backup_before_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Orbit.exe");
        std::fs::write(&path, b"old").unwrap();
        install(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(
            std::fs::read(path.with_extension("exe.previous")).unwrap(),
            b"old"
        );
    }
    #[test]
    #[ignore = "requires GitHub"]
    fn check_live_release() {
        let builds = list().unwrap();
        let build = builds.first().unwrap();
        println!("{}", build.label());
        download(build).unwrap();
    }
}

#[cfg(all(test, windows))]
#[test]
fn replace_running_copy() {
    let temp = tempfile::tempdir().unwrap();
    let exe = temp.path().join("Orbit.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let mut child = std::process::Command::new(&exe)
        .args(["--exact", "updater::hold_test_copy", "--ignored"])
        .current_dir(temp.path())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if temp.path().join("ready").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(temp.path().join("ready").exists());
    let result = install(&exe, b"replacement");
    std::fs::write(temp.path().join("done"), []).unwrap();
    assert!(child.wait().unwrap().success());
    result.unwrap();
    assert_eq!(std::fs::read(exe).unwrap(), b"replacement");
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "child of replace_running_copy"]
fn hold_test_copy() {
    if std::env::current_exe().unwrap().file_name().unwrap() != "Orbit.exe" {
        return;
    }
    std::fs::write("ready", []).unwrap();
    for _ in 0..100 {
        if Path::new("done").exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
