//! Updater: kijkt op GitHub of er een nieuwere wrapper is en installeert die in de huidige map.
//!
//! Werkwijze:
//! 1. `check`: de GitHub-API geeft de laatste release, met de zip en zijn SHA256 (`digest`).
//! 2. `install`: zip downloaden, SHA256 controleren, uitpakken in `.update\` naast de exe.
//! 3. `apply`: de draaiende exe hernoemen naar `<naam>.old` (Windows staat dat toe), de nieuwe exe
//!    op zijn plek zetten en de andere bestanden (plugin, changelog, licentie) overschrijven.
//!    Instellingen, servers en thumbnails staan niet in de zip en blijven dus staan.
//! 4. De app start de nieuwe exe en sluit zichzelf; bij de volgende start ruimt `cleanup` `.old` op.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const REPO: &str = "KevinVermln/ACRustServerWrapper";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Versie waarmee vergeleken wordt. `WRAPPER_PRETEND_VERSION=0.5.0` doet alsof dit een oudere
/// wrapper is, om de updatebalk te testen.
pub fn current() -> String {
    std::env::var("WRAPPER_PRETEND_VERSION").ok().filter(|v| parse_version(v).is_some()).unwrap_or_else(|| CURRENT.to_string())
}
const EXE_NAME: &str = "ACServerWrapper.exe";
const STAGING: &str = ".update";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// Releasepagina op GitHub (wat is er nieuw).
    pub page: String,
    pub zip_url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// "v0.6.1" of "0.6.1-beta" → (0, 6, 1).
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0));
    Some(v)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn parse_release(v: &serde_json::Value) -> Option<Release> {
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let asset = v["assets"].as_array()?.iter().find(|a| {
        let n = a["name"].as_str().unwrap_or("");
        n.starts_with("ACServerWrapper-") && n.ends_with(".zip")
    })?;
    Some(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        page: v["html_url"].as_str().unwrap_or("").to_string(),
        zip_url: asset["browser_download_url"].as_str()?.to_string(),
        size: asset["size"].as_u64().unwrap_or(0),
        sha256: asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_string),
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(60))
        .user_agent("ac-server-wrapper")
        .build()
}

/// Laatste release op GitHub.
pub fn fetch_latest() -> Result<Release, String> {
    let v: serde_json::Value = agent()
        .get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| t!("upd.err_check", err = e))?
        .into_json()
        .map_err(|e| t!("upd.err_check", err = e))?;
    parse_release(&v).ok_or_else(|| t!("upd.err_no_zip").to_string())
}

/// Voortgang van de download, gedeeld met de UI.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed).max(1);
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).min(1.0)
    }
}

fn download(r: &Release, p: &Progress) -> Result<Vec<u8>, String> {
    let resp = agent().get(&r.zip_url).call().map_err(|e| t!("upd.err_download", err = e))?;
    let total = resp.header("Content-Length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(r.size);
    p.total.store(total, Ordering::Relaxed);
    let mut reader = resp.into_reader();
    let mut bytes = Vec::with_capacity(total as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| t!("upd.err_download", err = e))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        p.done.store(bytes.len() as u64, Ordering::Relaxed);
    }
    Ok(bytes)
}

fn verify(bytes: &[u8], expected: Option<&str>) -> Result<(), String> {
    let Some(expected) = expected else { return Err(t!("upd.err_no_digest").to_string()) };
    let hash: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if hash.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(t!("upd.err_hash").to_string())
    }
}

/// Relatief pad zonder `..`, schijfletter of begin-slash.
fn safe_rel(s: &str) -> Option<PathBuf> {
    let p = PathBuf::from(s);
    if s.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(p)
}

/// Pakt de zip uit in `staging`. De zip heeft een hoofdmap (`ACServerWrapper\`); alles daaronder
/// komt relatief in `staging`. PowerShell 5 schrijft backslashes in de namen; die worden slashes.
/// Geeft de relatieve paden terug.
fn stage(bytes: &[u8], staging: &Path) -> Result<Vec<PathBuf>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| t!("upd.err_zip", err = e))?;
    let names: Vec<String> = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().map(|f| f.name().replace('\\', "/")))
        .collect();
    // De hoofdmap is de map van de kortste ACServerWrapper.exe.
    let exe = names
        .iter()
        .filter(|n| n.rsplit('/').next() == Some(EXE_NAME))
        .min_by_key(|n| n.len())
        .ok_or_else(|| t!("upd.err_no_exe").to_string())?;
    let prefix = exe[..exe.len() - EXE_NAME.len()].to_string();
    let _ = std::fs::remove_dir_all(staging);
    let mut out = Vec::new();
    for (i, name) in names.iter().enumerate() {
        if name.ends_with('/') {
            continue;
        }
        let Some(rel) = name.strip_prefix(&prefix).and_then(safe_rel) else { continue };
        let mut f = zip.by_index(i).map_err(|e| t!("upd.err_zip", err = e))?;
        let dest = staging.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| t!("upd.err_write", path = parent.display(), err = e))?;
        }
        let mut file = std::fs::File::create(&dest).map_err(|e| t!("upd.err_write", path = dest.display(), err = e))?;
        std::io::copy(&mut f, &mut file).map_err(|e| t!("upd.err_write", path = dest.display(), err = e))?;
        out.push(rel);
    }
    Ok(out)
}

fn old_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

/// Zet de uitgepakte bestanden op hun plek. De nieuwe exe komt op de plek van de draaiende exe
/// (`exe`, ook als die anders heet). Geeft bestanden terug die niet overschreven konden worden.
fn apply(staging: &Path, rels: &[PathBuf], target: &Path, exe: &Path) -> Result<Vec<String>, String> {
    let new_exe = staging.join(EXE_NAME);
    let old = old_path(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| t!("upd.err_replace", path = exe.display(), err = e))?;
    if let Err(e) = std::fs::copy(&new_exe, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(t!("upd.err_replace", path = exe.display(), err = e).to_string());
    }
    let mut skipped = Vec::new();
    for rel in rels.iter().filter(|r| r.as_os_str() != EXE_NAME) {
        let dest = target.join(rel);
        let ok = dest.parent().map(|p| std::fs::create_dir_all(p).is_ok()).unwrap_or(true)
            && std::fs::copy(staging.join(rel), &dest).is_ok();
        if !ok {
            skipped.push(rel.display().to_string());
        }
    }
    let _ = std::fs::remove_dir_all(staging);
    Ok(skipped)
}

/// Downloadt, controleert en installeert `r` naast `exe`.
pub fn install(r: &Release, exe: &Path, p: &Progress) -> Result<Vec<String>, String> {
    let dir = exe.parent().ok_or("no exe folder")?;
    if !crate::server::assetto_download::is_writable(dir) {
        return Err(t!("upd.err_readonly", path = dir.display()).to_string());
    }
    let bytes = download(r, p)?;
    verify(&bytes, r.sha256.as_deref())?;
    let staging = dir.join(STAGING);
    let rels = stage(&bytes, &staging)?;
    apply(&staging, &rels, dir, exe)
}

/// Bij het starten: resten van een vorige update opruimen.
pub fn cleanup(exe: &Path) {
    let _ = std::fs::remove_file(old_path(exe));
    if let Some(dir) = exe.parent() {
        let _ = std::fs::remove_dir_all(dir.join(STAGING));
    }
}

/// Start de (nieuwe) exe opnieuw, in dezelfde map.
pub fn restart(exe: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Stand van de updater, gedeeld tussen UI en achtergrondthreads.
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    CheckFailed(String),
    Installing(Release, Arc<Progress>),
    /// Geïnstalleerd; lijst met bestanden die niet vervangen konden worden.
    Installed(Release, Vec<String>),
    InstallFailed(Release, String),
}

pub type Shared = Arc<Mutex<State>>;

pub fn lock(s: &Shared) -> std::sync::MutexGuard<'_, State> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start_check(s: &Shared, repaint: impl Fn() + Send + 'static) {
    *lock(s) = State::Checking;
    let s = s.clone();
    std::thread::spawn(move || {
        let st = match fetch_latest() {
            Ok(r) if is_newer(&r.version, &current()) => State::Available(r),
            Ok(_) => State::UpToDate,
            Err(e) => State::CheckFailed(e),
        };
        *lock(&s) = st;
        repaint();
    });
}

pub fn start_install(s: &Shared, r: Release, exe: PathBuf, repaint: impl Fn() + Send + 'static) {
    let p = Arc::new(Progress::default());
    *lock(s) = State::Installing(r.clone(), p.clone());
    let s = s.clone();
    std::thread::spawn(move || {
        let st = match install(&r, &exe, &p) {
            Ok(skipped) => State::Installed(r, skipped),
            Err(e) => State::InstallFailed(r, e),
        };
        *lock(&s) = st;
        repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v0.6.10"), Some((0, 6, 10)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("0.7.0-beta"), Some((0, 7, 0)));
        assert!(is_newer("v0.6.10", "0.6.9"));
        assert!(is_newer("0.7.0", "0.6.12"));
        assert!(!is_newer("0.6.1", "0.6.1"));
        assert!(!is_newer("0.6.0", "0.6.1"));
        assert!(!is_newer("rubbish", "0.6.1"));
    }

    #[test]
    fn parses_github_release() {
        let v = serde_json::json!({
            "tag_name": "v0.6.2", "html_url": "https://example/rel", "draft": false, "prerelease": false,
            "assets": [
                {"name": "other.txt", "browser_download_url": "x"},
                {"name": "ACServerWrapper-0.6.2.zip", "size": 10, "digest": "sha256:abc",
                 "browser_download_url": "https://example/z.zip"}
            ]
        });
        let r = parse_release(&v).unwrap();
        assert_eq!(r.version, "0.6.2");
        assert_eq!(r.zip_url, "https://example/z.zip");
        assert_eq!(r.sha256.as_deref(), Some("abc"));
        let mut pre = v.clone();
        pre["prerelease"] = serde_json::json!(true);
        assert!(parse_release(&pre).is_none());
    }

    fn release_zip() -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("ACServerWrapper\\ACServerWrapper.exe", "new exe"),
                ("ACServerWrapper\\CHANGELOG.md", "new log"),
                ("ACServerWrapper\\plugins\\RubberbandPlugin\\RubberbandPlugin.dll", "new dll"),
                ("ACServerWrapper\\..\\..\\evil.txt", "no"),
            ] {
                z.start_file(name, opt).unwrap();
                z.write_all(data.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn verify_requires_matching_digest() {
        let ok = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify(b"abc", Some(ok)).is_ok());
        assert!(verify(b"abd", Some(ok)).is_err());
        assert!(verify(b"abc", None).is_err());
    }

    #[test]
    fn stage_and_apply_replace_exe_and_files_but_keep_settings() {
        let tmp = crate::test_util::TempDir::new("updater_apply");
        let dir = tmp.path().join("app");
        std::fs::create_dir_all(dir.join("plugins/RubberbandPlugin")).unwrap();
        // De draaiende exe heet hier anders, zoals een testbuild.
        let exe = dir.join("ACServerWrapper-test.exe");
        std::fs::write(&exe, "old exe").unwrap();
        std::fs::write(dir.join("CHANGELOG.md"), "old log").unwrap();
        std::fs::write(dir.join("wrapper_settings.json"), "{\"mine\":1}").unwrap();

        let staging = dir.join(STAGING);
        let rels = stage(&release_zip(), &staging).unwrap();
        assert_eq!(rels.len(), 3, "{rels:?}");
        assert!(!tmp.path().join("evil.txt").exists());

        let skipped = apply(&staging, &rels, &dir, &exe).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new exe");
        assert_eq!(std::fs::read_to_string(old_path(&exe)).unwrap(), "old exe");
        assert_eq!(std::fs::read_to_string(dir.join("CHANGELOG.md")).unwrap(), "new log");
        assert_eq!(
            std::fs::read_to_string(dir.join("plugins/RubberbandPlugin/RubberbandPlugin.dll")).unwrap(),
            "new dll"
        );
        assert_eq!(std::fs::read_to_string(dir.join("wrapper_settings.json")).unwrap(), "{\"mine\":1}");
        assert!(!staging.exists());

        cleanup(&exe);
        assert!(!old_path(&exe).exists());
    }

    #[test]
    fn stage_rejects_zip_without_exe() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("readme.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.finish().unwrap();
        }
        let tmp = crate::test_util::TempDir::new("updater_noexe");
        assert!(stage(&buf.into_inner(), &tmp.path().join("s")).is_err());
    }
}
