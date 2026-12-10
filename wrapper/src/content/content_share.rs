//! Content delen met spelers die een auto of track nog niet hebben.
//!
//! AssettoServer leest `cfg/cm_content/content.json` bij het starten en geeft die
//! door aan Content Manager via `/api/details`. Per auto en track kan dat:
//! - direct: de wrapper pakt de map in als zip en biedt die aan met zijn eigen
//!   downloadserver (`file_host`); in content.json komt `url` naar die server plus
//!   `file` (dat gebruikt AssettoServer vanaf 0.0.55 voor zijn eigen directe download),
//! - `url`: een externe downloadlink (eigen link of geüpload naar catbox.moe / Dropbox).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const CONTENT_DIR: &str = "cfg/cm_content";
const CATBOX_LIMIT: u64 = 200 * 1024 * 1024;

// ---------- content.json ----------

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skins: Option<BTreeMap<String, Entry>>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct ContentJson {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cars: BTreeMap<String, Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<Entry>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Off,
    Direct,
    Link,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Off => t!("cs.mode_off"),
            Mode::Direct => t!("cs.mode_direct"),
            Mode::Link => t!("cs.mode_link"),
        }
    }
}

/// Sleutel per item: `car:<model>` of `track`.
fn car_key(model: &str) -> String {
    format!("car:{model}")
}
const TRACK_KEY: &str = "track";

/// Bewerkbare staat per server.
pub struct ShareState {
    pub folder: PathBuf,
    pub modes: BTreeMap<String, Mode>,
    pub entries: BTreeMap<String, Entry>,
    pub params: serde_json::Value,
    pub jobs: Vec<Job>,
    pub msg: Option<(String, bool)>,
    /// `http://<adres>:<poort>/<server>`; wordt bij Start bepaald. Directe items krijgen
    /// `<base>/<zip>` als url.
    pub direct_base: Option<String>,
    /// Tweede klik nodig voor "Alle zips verwijderen".
    pub confirm_delete_all: bool,
    /// Schijfgegevens per rij, zodat de tab niet elk frame alle bronbestanden afloopt.
    pub disk: DiskCache,
}

/// Korte, veilige naam van de servermap voor in een URL.
pub fn server_slug(folder: &Path) -> String {
    ascii_name(&folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).to_lowercase()
}

impl ShareState {
    /// Zips van items op "direct": (url-pad, bestand). Alleen bestaande zips.
    pub fn direct_files(&self) -> Vec<(String, PathBuf)> {
        let slug = server_slug(&self.folder);
        self.entries
            .iter()
            .filter(|(k, _)| self.mode(k) == Mode::Direct)
            .filter_map(|(_, e)| {
                let rel = e.file.as_ref()?;
                let path = self.folder.join(rel);
                let name = path.file_name()?.to_string_lossy().to_string();
                path.is_file().then(|| (format!("/{slug}/{name}"), path))
            })
            .collect()
    }

    pub fn has_direct(&self) -> bool {
        !self.direct_files().is_empty()
    }

    pub fn speed_limit(&self) -> u64 {
        self.params["downloadSpeedLimit"].as_u64().unwrap_or(0)
    }

    pub fn load(folder: &Path) -> Self {
        let json: ContentJson = std::fs::read_to_string(content_json_path(folder))
            .ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        let mut entries = BTreeMap::new();
        let mut modes = BTreeMap::new();
        for (model, e) in json.cars {
            let k = car_key(&model);
            modes.insert(k.clone(), mode_of(&e));
            entries.insert(k, e);
        }
        if let Some(t) = json.track {
            modes.insert(TRACK_KEY.to_string(), mode_of(&t));
            entries.insert(TRACK_KEY.to_string(), t);
        }
        let params = std::fs::read_to_string(folder.join("cfg").join("cm_wrapper_params.json"))
            .ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        // Basis-URL van de vorige keer terughalen uit een direct item.
        let direct_base = entries
            .iter()
            .filter(|(k, _)| modes.get(*k) == Some(&Mode::Direct))
            .find_map(|(_, e)| e.url.as_ref()?.rsplit_once('/').map(|(b, _)| b.to_string()));
        Self {
            folder: folder.to_path_buf(),
            modes,
            entries,
            params,
            jobs: Vec::new(),
            msg: None,
            direct_base,
            confirm_delete_all: false,
            disk: DiskCache::default(),
        }
    }

    pub fn mode(&self, key: &str) -> Mode {
        self.modes.get(key).copied().unwrap_or(Mode::Off)
    }

    pub fn entry(&mut self, key: &str) -> &mut Entry {
        self.entries.entry(key.to_string()).or_default()
    }

    pub fn busy(&self, key: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.key == key)
    }

    /// Schrijft content.json; items op "niet delen" of zonder bestand/link vallen weg.
    pub fn save(&self) -> Result<(), String> {
        let mut out = ContentJson::default();
        for (k, e) in &self.entries {
            let mut e = e.clone();
            match self.mode(k) {
                Mode::Off => continue,
                Mode::Direct => {
                    let Some(file) = e.file.clone().filter(|f| self.folder.join(f).is_file()) else {
                        continue;
                    };
                    let name = Path::new(&file).file_name().unwrap().to_string_lossy().to_string();
                    e.url = self.direct_base.as_ref().map(|b| format!("{b}/{name}"));
                }
                Mode::Link => {
                    e.file = None;
                    e.url = e.url.filter(|u| !u.trim().is_empty()).map(|u| u.trim().to_string());
                    if e.url.is_none() {
                        continue;
                    }
                }
            }
            e.version = e.version.filter(|v| !v.trim().is_empty());
            e.skins = None;
            if k == TRACK_KEY {
                out.track = Some(e);
            } else if let Some(model) = k.strip_prefix("car:") {
                out.cars.insert(model.to_string(), e);
            }
        }
        let path = content_json_path(&self.folder);
        if out.cars.is_empty() && out.track.is_none() {
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| t!("cs.err_remove", path = path.display(), e = e))?;
            }
        } else {
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
            std::fs::write(&path, text).map_err(|e| t!("cs.err_write", path = path.display(), e = e))?;
        }
        let ppath = self.folder.join("cfg").join("cm_wrapper_params.json");
        let empty = self.params.as_object().map(|o| o.is_empty()).unwrap_or(true);
        if !empty || ppath.exists() {
            if let Some(dir) = ppath.parent() {
                std::fs::create_dir_all(dir).map_err(|e| t!("cs.err_create", path = dir.display(), e = e))?;
            }
            let text = serde_json::to_string_pretty(&self.params).map_err(|e| e.to_string())?;
            std::fs::write(&ppath, text).map_err(|e| t!("cs.err_write", path = ppath.display(), e = e))?;
        }
        Ok(())
    }

    /// Verwerkt klaar gekomen taken. Geeft meldingen terug (tekst, ok).
    pub fn poll(&mut self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let mut finished = Vec::new();
        for (i, job) in self.jobs.iter().enumerate() {
            let res = job.progress.lock().unwrap().result.take();
            if let Some(r) = res {
                finished.push((i, job.key.clone(), job.label.clone(), r));
            }
        }
        if !finished.is_empty() {
            self.disk.clear();
        }
        for (i, key, label, r) in finished.into_iter().rev() {
            self.jobs.remove(i);
            match r {
                Ok(o) => {
                    let e = self.entry(&key);
                    e.file = Some(o.file);
                    if o.version.is_some() && e.version.as_deref().unwrap_or("").is_empty() {
                        e.version = o.version;
                    }
                    if let Some(url) = o.url {
                        e.url = Some(url);
                        self.modes.insert(key.clone(), Mode::Link);
                        out.push((t!("cs.job_uploaded", label = label), true));
                    } else {
                        out.push((t!("cs.job_zip_ready", label = label), true));
                    }
                }
                Err(e) => out.push((format!("{label}: {e}"), false)),
            }
        }
        if !out.is_empty() {
            if let Err(e) = self.save() {
                out.push((e, false));
            }
        }
        out
    }
}

pub const DEFAULT_PORT: u16 = 8090;

fn mode_of(e: &Entry) -> Mode {
    if e.file.is_some() {
        Mode::Direct
    } else if e.url.is_some() {
        Mode::Link
    } else {
        Mode::Off
    }
}

pub(crate) fn content_json_path(folder: &Path) -> PathBuf {
    folder.join(CONTENT_DIR).join("content.json")
}

/// Relatief pad (vanaf de servermap) van de zip voor een item.
fn zip_rel(key: &str, track: &str) -> String {
    let name = match key.strip_prefix("car:") {
        Some(m) => format!("car_{m}.zip"),
        None => format!("track_{}.zip", crate::server::track_folder_name(track)),
    };
    format!("{CONTENT_DIR}/{name}")
}

/// Versie uit `ui_car.json` / `ui_track.json` (CM vergelijkt die met de lokale versie).
fn read_version(ui_json: &Path) -> Option<String> {
    let bytes = std::fs::read(ui_json).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    crate::content::ac_content::loose_json_string(&text, "version").filter(|v| !v.trim().is_empty())
}

fn track_ui_json(track_dir: &Path, layout: &str) -> PathBuf {
    let ui = track_dir.join("ui");
    if !layout.is_empty() && ui.join(layout).join("ui_track.json").is_file() {
        ui.join(layout).join("ui_track.json")
    } else {
        ui.join("ui_track.json")
    }
}

// ---------- Instellingen voor uploads ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Provider {
    #[default]
    None,
    Catbox,
    Dropbox,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::None => t!("share.provider_none"),
            Provider::Catbox => t!("share.provider_catbox"),
            Provider::Dropbox => t!("share.provider_dropbox"),
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Provider::None => "",
            Provider::Catbox => "catbox.moe",
            Provider::Dropbox => "Dropbox",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct ShareSettings {
    pub provider: Provider,
    /// Optioneel: koppelt uploads aan je catbox-account zodat je ze kunt beheren.
    pub catbox_userhash: String,
    pub dropbox_app_key: String,
    pub dropbox_refresh_token: String,
    /// TCP-poort van de downloadserver van de wrapper (0 = standaard 8090).
    pub port: u16,
    /// Vast adres (bijv. DDNS-naam); leeg = publiek IP automatisch bepalen.
    pub public_host: String,
}

impl ShareSettings {
    pub fn port(&self) -> u16 {
        if self.port == 0 {
            DEFAULT_PORT
        } else {
            self.port
        }
    }

    pub fn upload_target(&self, server_name: &str) -> Result<Upload, String> {
        match self.provider {
            Provider::None => Err(t!("cs.err_no_provider").into()),
            Provider::Catbox => Ok(Upload::Catbox { userhash: self.catbox_userhash.clone() }),
            Provider::Dropbox => {
                if self.dropbox_app_key.is_empty() || self.dropbox_refresh_token.is_empty() {
                    Err(t!("cs.err_dropbox_not_linked").into())
                } else {
                    Ok(Upload::Dropbox {
                        app_key: self.dropbox_app_key.clone(),
                        refresh_token: self.dropbox_refresh_token.clone(),
                        folder: ascii_name(server_name),
                    })
                }
            }
        }
    }
}

// ---------- Taken (inpakken + uploaden op de achtergrond) ----------

#[derive(Default)]
pub struct Progress {
    pub phase: String,
    pub done: u64,
    pub total: u64,
    pub result: Option<Result<Outcome, String>>,
}

pub struct Outcome {
    pub file: String,
    pub url: Option<String>,
    pub version: Option<String>,
}

pub struct Job {
    pub key: String,
    pub label: String,
    pub progress: Arc<Mutex<Progress>>,
}

impl Job {
    pub fn fraction(&self) -> (f32, String) {
        let p = self.progress.lock().unwrap();
        let f = if p.total > 0 { p.done as f32 / p.total as f32 } else { 0.0 };
        (f, format!("{} {}", p.phase, mb(p.done)))
    }
}

pub enum Upload {
    None,
    Catbox { userhash: String },
    Dropbox { app_key: String, refresh_token: String, folder: String },
}

pub struct JobSpec {
    pub key: String,
    pub label: String,
    pub server_folder: PathBuf,
    pub source_dir: PathBuf,
    /// Mapnaam in de zip (model- of trackmap), zodat CM het herkent.
    pub root_name: String,
    pub zip_rel: String,
    pub version: Option<String>,
    /// Bestaande zip hergebruiken als die nieuwer is dan de bron.
    pub reuse_zip: bool,
    pub upload: Upload,
}

pub fn spawn(spec: JobSpec) -> Job {
    let progress = Arc::new(Mutex::new(Progress::default()));
    let job = Job {
        key: spec.key.clone(),
        label: spec.label.clone(),
        progress: progress.clone(),
    };
    std::thread::spawn(move || {
        let r = run(&spec, &progress);
        progress.lock().unwrap().result = Some(r);
    });
    job
}

fn run(spec: &JobSpec, prog: &Arc<Mutex<Progress>>) -> Result<Outcome, String> {
    if !spec.source_dir.is_dir() {
        return Err(t!("cs.err_source_missing", path = spec.source_dir.display()));
    }
    let zip_path = spec.server_folder.join(&spec.zip_rel);
    let fresh = spec.reuse_zip && zip_is_fresh(&zip_path, &spec.source_dir);
    if !fresh {
        pack(&spec.source_dir, &spec.root_name, &zip_path, prog)?;
    }
    let url = match &spec.upload {
        Upload::None => None,
        Upload::Catbox { userhash } => Some(upload_catbox(&zip_path, userhash, prog)?),
        Upload::Dropbox { app_key, refresh_token, folder } => {
            set_phase(prog, t!("cs.phase_dropbox_login"), 0, 1);
            let token = dropbox_access_token(app_key, refresh_token)?;
            let name = zip_path.file_name().unwrap().to_string_lossy().to_string();
            Some(upload_dropbox(&zip_path, &format!("/{folder}/{name}"), &token, prog)?)
        }
    };
    Ok(Outcome {
        file: spec.zip_rel.clone(),
        url,
        version: spec.version.clone(),
    })
}

fn set_phase(prog: &Arc<Mutex<Progress>>, phase: &str, done: u64, total: u64) {
    let mut p = prog.lock().unwrap();
    p.phase = phase.to_string();
    p.done = done;
    p.total = total;
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<_> = rd.flatten().collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if let Ok(m) = e.metadata() {
            out.push((p, m.len()));
        }
    }
}

/// Nieuwste wijzigtijd in `dir` (recursief). Gebruikt de gegevens uit de maplijst zelf,
/// zonder elk bestand apart te openen.
fn newest_mtime(dir: &Path) -> Option<std::time::SystemTime> {
    fn rec(dir: &Path, best: &mut Option<std::time::SystemTime>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                rec(&e.path(), best);
            } else if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                if best.map(|b| t > b).unwrap_or(true) {
                    *best = Some(t);
                }
            }
        }
    }
    let mut best = None;
    rec(dir, &mut best);
    best
}

/// Hoe lang schijfgegevens van een rij gelden (zipgrootte, versie).
const DISK_REFRESH: std::time::Duration = std::time::Duration::from_secs(2);
/// Hoe lang de uitkomst "zip actueel" geldt zolang de zip zelf niet verandert.
const FRESH_REFRESH: std::time::Duration = std::time::Duration::from_secs(60);

/// Wat de tab per rij van schijf nodig heeft.
#[derive(Clone, Debug)]
pub struct DiskInfo {
    at: std::time::Instant,
    pub version: Option<String>,
    pub available: bool,
    /// Grootte en wijzigtijd van de zip, als die bestaat.
    pub zip: Option<(u64, std::time::SystemTime)>,
    /// (wijzigtijd zip bij controle, moment van controle, actueel).
    fresh: Option<(std::time::SystemTime, std::time::Instant, bool)>,
}

impl DiskInfo {
    pub fn zip_len(&self) -> Option<u64> {
        self.zip.map(|z| z.0)
    }
    pub fn fresh(&self) -> bool {
        self.fresh.map(|f| f.2).unwrap_or(false)
    }
}

/// Cache van schijfgegevens voor de tab Content delen.
#[derive(Default, Debug)]
pub struct DiskCache {
    rows: std::collections::HashMap<String, DiskInfo>,
    zips: Option<(std::time::Instant, Vec<(PathBuf, u64)>)>,
}

impl DiskCache {
    /// Alles opnieuw laten lezen (na inpakken, verwijderen of een nieuwe taak).
    pub fn clear(&mut self) {
        self.rows.clear();
        self.zips = None;
    }

    fn row(&mut self, key: &str, version_file: &Path, zip: &Path, source: &Path) -> DiskInfo {
        let now = std::time::Instant::now();
        let old = self.rows.get(key);
        if let Some(d) = old {
            if now.duration_since(d.at) < DISK_REFRESH {
                return d.clone();
            }
        }
        let zip_meta = std::fs::metadata(zip).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
        let available = source.is_dir();
        let fresh = match (zip_meta, old.and_then(|d| d.fresh)) {
            (Some((_, zm)), Some(f)) if f.0 == zm && now.duration_since(f.1) < FRESH_REFRESH => Some(f),
            (Some((_, zm)), _) => Some((zm, now, newest_mtime(source).map(|s| s <= zm).unwrap_or(false))),
            (None, _) => None,
        };
        let info = DiskInfo { at: now, version: read_version(version_file), available, zip: zip_meta, fresh };
        self.rows.insert(key.to_string(), info.clone());
        info
    }

    fn zips(&mut self, folder: &Path) -> Vec<(PathBuf, u64)> {
        let now = std::time::Instant::now();
        match &self.zips {
            Some((at, z)) if now.duration_since(*at) < DISK_REFRESH => z.clone(),
            _ => {
                let z = local_zips(folder);
                self.zips = Some((now, z.clone()));
                z
            }
        }
    }
}

fn zip_is_fresh(zip: &Path, source: &Path) -> bool {
    let Ok(zm) = std::fs::metadata(zip).and_then(|m| m.modified()) else { return false };
    newest_mtime(source).map(|s| s <= zm).unwrap_or(false)
}

/// Pakt `src` in als `<root_name>/...`; schrijft eerst naar `.part` en hernoemt daarna.
fn pack(src: &Path, root_name: &str, dest: &Path, prog: &Arc<Mutex<Progress>>) -> Result<(), String> {
    use zip::write::SimpleFileOptions;
    let mut files = Vec::new();
    walk(src, &mut files);
    if files.is_empty() {
        return Err(t!("cs.err_empty", path = src.display()));
    }
    let total: u64 = files.iter().map(|(_, s)| s).sum();
    set_phase(prog, t!("cs.phase_pack"), 0, total);
    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = dest.with_extension("zip.part");
    let file = std::fs::File::create(&tmp).map_err(|e| t!("cs.err_create", path = tmp.display(), e = e))?;
    let mut zw = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1 << 20, file));
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    for (path, size) in &files {
        let rel = path.strip_prefix(src).unwrap().to_string_lossy().replace('\\', "/");
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let stored = matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "zip" | "7z" | "rar" | "ogg" | "mp3" | "bank");
        let opts = if stored {
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
        } else {
            SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .compression_level(Some(3))
        }
        .large_file(*size >= 0xFFFF_0000);
        zw.start_file(format!("{root_name}/{rel}"), opts).map_err(|e| e.to_string())?;
        let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            prog.lock().unwrap().done = done;
        }
    }
    zw.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(dest);
    std::fs::rename(&tmp, dest).map_err(|e| t!("cs.err_rename", e = e))?;
    Ok(())
}

struct ProgressReader<R> {
    inner: R,
    prog: Arc<Mutex<Progress>>,
}

impl<R: Read> Read for ProgressReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.prog.lock().unwrap().done += n as u64;
        Ok(n)
    }
}

fn http_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            format!("HTTP {code}: {}", body.chars().take(300).collect::<String>())
        }
        other => other.to_string(),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .user_agent("ac-server-wrapper")
        .build()
}

// ---------- catbox.moe ----------

fn upload_catbox(path: &Path, userhash: &str, prog: &Arc<Mutex<Progress>>) -> Result<String, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > CATBOX_LIMIT {
        return Err(t!("cs.err_catbox_too_big", size = mb(size)));
    }
    let boundary = format!("----acwrapper{}", random_token(16));
    let name = path.file_name().unwrap().to_string_lossy();
    let mut head = String::new();
    head += &format!("--{boundary}\r\nContent-Disposition: form-data; name=\"reqtype\"\r\n\r\nfileupload\r\n");
    if !userhash.trim().is_empty() {
        head += &format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"userhash\"\r\n\r\n{}\r\n",
            userhash.trim()
        );
    }
    head += &format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"fileToUpload\"; filename=\"{name}\"\r\nContent-Type: application/zip\r\n\r\n"
    );
    let tail = format!("\r\n--{boundary}--\r\n");
    let len = head.len() as u64 + size + tail.len() as u64;
    set_phase(prog, t!("cs.phase_upload_catbox"), 0, size);
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let body = std::io::Cursor::new(head.into_bytes())
        .chain(ProgressReader { inner: file, prog: prog.clone() })
        .chain(std::io::Cursor::new(tail.into_bytes()));
    let resp = agent()
        .post("https://catbox.moe/user/api.php")
        .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .set("Content-Length", &len.to_string())
        .send(body)
        .map_err(http_err)?;
    let text = resp.into_string().map_err(|e| e.to_string())?;
    let text = text.trim();
    if text.starts_with("https://") {
        Ok(text.to_string())
    } else {
        Err(t!("cs.err_catbox_no_link", text = text))
    }
}

// ---------- Dropbox (OAuth met PKCE, zonder redirect: code plakken) ----------

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

pub fn pkce() -> Pkce {
    use sha2::{Digest, Sha256};
    let verifier = random_token(64);
    let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
    Pkce { verifier, challenge }
}

pub fn dropbox_auth_url(app_key: &str, challenge: &str) -> String {
    format!(
        "https://www.dropbox.com/oauth2/authorize?client_id={}&response_type=code&code_challenge={}&code_challenge_method=S256&token_access_type=offline",
        app_key.trim(),
        challenge
    )
}

/// Wisselt de geplakte code in voor een refresh token.
pub fn dropbox_exchange(app_key: &str, code: &str, verifier: &str) -> Result<String, String> {
    let v: serde_json::Value = agent()
        .post("https://api.dropboxapi.com/oauth2/token")
        .send_form(&[
            ("code", code.trim()),
            ("grant_type", "authorization_code"),
            ("client_id", app_key.trim()),
            ("code_verifier", verifier),
        ])
        .map_err(http_err)?
        .into_json()
        .map_err(|e| e.to_string())?;
    v["refresh_token"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| t!("cs.err_no_refresh_token", v = v))
}

fn dropbox_access_token(app_key: &str, refresh: &str) -> Result<String, String> {
    let v: serde_json::Value = agent()
        .post("https://api.dropboxapi.com/oauth2/token")
        .send_form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("client_id", app_key.trim()),
        ])
        .map_err(|e| t!("cs.err_dropbox_expired", e = http_err(e)))?
        .into_json()
        .map_err(|e| e.to_string())?;
    v["access_token"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| t!("cs.err_no_access_token", v = v))
}

fn upload_dropbox(path: &Path, dest: &str, token: &str, prog: &Arc<Mutex<Progress>>) -> Result<String, String> {
    const CHUNK: usize = 8 * 1024 * 1024;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    set_phase(prog, t!("cs.phase_upload_dropbox"), 0, size);
    let a = agent();
    let auth = format!("Bearer {token}");
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; CHUNK];

    let start: serde_json::Value = a
        .post("https://content.dropboxapi.com/2/files/upload_session/start")
        .set("Authorization", &auth)
        .set("Dropbox-API-Arg", r#"{"close":false}"#)
        .set("Content-Type", "application/octet-stream")
        .send_bytes(&[])
        .map_err(http_err)?
        .into_json()
        .map_err(|e| e.to_string())?;
    let session = start["session_id"].as_str().ok_or(t!("cs.err_no_upload_session"))?.to_string();

    let mut offset = 0u64;
    loop {
        let n = read_full(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        let arg = serde_json::json!({"cursor": {"session_id": session, "offset": offset}, "close": false});
        a.post("https://content.dropboxapi.com/2/files/upload_session/append_v2")
            .set("Authorization", &auth)
            .set("Dropbox-API-Arg", &arg.to_string())
            .set("Content-Type", "application/octet-stream")
            .send_bytes(&buf[..n])
            .map_err(http_err)?;
        offset += n as u64;
        prog.lock().unwrap().done = offset;
    }

    let arg = serde_json::json!({
        "cursor": {"session_id": session, "offset": offset},
        "commit": {"path": dest, "mode": "overwrite", "mute": true}
    });
    a.post("https://content.dropboxapi.com/2/files/upload_session/finish")
        .set("Authorization", &auth)
        .set("Dropbox-API-Arg", &arg.to_string())
        .set("Content-Type", "application/octet-stream")
        .send_bytes(&[])
        .map_err(http_err)?;

    set_phase(prog, t!("cs.phase_share_link"), offset, size);
    let link = match a
        .post("https://api.dropboxapi.com/2/sharing/create_shared_link_with_settings")
        .set("Authorization", &auth)
        .send_json(serde_json::json!({"path": dest}))
    {
        Ok(r) => {
            let v: serde_json::Value = r.into_json().map_err(|e| e.to_string())?;
            v["url"].as_str().map(str::to_string)
        }
        Err(ureq::Error::Status(409, _)) => {
            // Link bestaat al: opvragen.
            let v: serde_json::Value = a
                .post("https://api.dropboxapi.com/2/sharing/list_shared_links")
                .set("Authorization", &auth)
                .send_json(serde_json::json!({"path": dest, "direct_only": true}))
                .map_err(http_err)?
                .into_json()
                .map_err(|e| e.to_string())?;
            v["links"][0]["url"].as_str().map(str::to_string)
        }
        Err(e) => return Err(http_err(e)),
    };
    let link = link.ok_or(t!("cs.err_no_share_link"))?;
    Ok(direct_dropbox(&link))
}

/// Maakt van een Dropbox-deellink een directe download (`dl=1`).
fn direct_dropbox(link: &str) -> String {
    if link.contains("dl=0") {
        link.replace("dl=0", "dl=1")
    } else if link.contains("dl=1") {
        link.to_string()
    } else if link.contains('?') {
        format!("{link}&dl=1")
    } else {
        format!("{link}?dl=1")
    }
}

fn read_full(f: &mut std::fs::File, buf: &mut [u8]) -> Result<usize, String> {
    let mut n = 0;
    while n < buf.len() {
        let r = f.read(&mut buf[n..]).map_err(|e| e.to_string())?;
        if r == 0 {
            break;
        }
        n += r;
    }
    Ok(n)
}

// ---------- Tabblad "Content delen" ----------

use crate::theme;
use eframe::egui;

struct RowInfo {
    key: String,
    title: String,
    id: String,
    source_dir: PathBuf,
    root_name: String,
    version: Option<String>,
    disk: DiskInfo,
}

/// Geeft `true` terug als de serverconfig (extra_cfg) is aangepast.
pub fn tab(
    ui: &mut egui::Ui,
    st: &mut ShareState,
    f: &mut crate::server::ServerFiles,
    ac: &crate::content::ac_content::AcContent,
    cfg: &ShareSettings,
    server_name: &str,
) -> bool {
    let mut changed_cfg = false;
    let p = theme::palette();
    let port = cfg.port();

    theme::card(ui, t!("cs.how_title"), |ui| {
        ui.label(t!("cs.how_intro"));
        ui.label(t!("cs.how_direct", port = port));
        ui.label(t!("cs.how_link"));
        ui.label(theme::muted(t!("cs.how_restart")));
        if let Some(base) = &st.direct_base {
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::muted(t!("cs.last_address")));
                ui.label(egui::RichText::new(base).monospace().size(12.0));
            });
        }
        let details = crate::server::yaml_edit::get_bool(&f.extra_text, &["EnableServerDetails"], true);
        if !details {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.warning, t!("cs.details_off"));
                if ui.add(theme::outline_button(t!("cs.details_enable")).small()).clicked() {
                    f.extra_text = crate::server::yaml_edit::set(&f.extra_text, &["EnableServerDetails"], "true");
                    changed_cfg = true;
                }
            });
        }
    });

    if let Some((m, ok)) = &st.msg {
        ui.add_space(6.0);
        ui.colored_label(if *ok { p.success } else { p.destructive }, m);
    }

    ui.add_space(10.0);
    let mut save = false;
    theme::card(ui, t!("cs.dl_settings_title"), |ui| {
        ui.horizontal(|ui| {
            ui.label(t!("cs.speed_limit"));
            let mut mbs = st.params["downloadSpeedLimit"].as_f64().unwrap_or(0.0) / 1_048_576.0;
            if ui
                .add(egui::DragValue::new(&mut mbs).clamp_range(0.0..=1000.0).speed(0.1).suffix(" MB/s"))
                .on_hover_text(t!("cs.speed_limit_hint"))
                .changed()
            {
                st.params["downloadSpeedLimit"] = serde_json::json!((mbs * 1_048_576.0).round() as i64);
                save = true;
            }
            ui.label(theme::muted(t!("cs.speed_unlimited")));
        });
    });

    // Rijen opbouwen
    let track = f.settings.track.clone();
    let track_name = crate::server::track_folder_name(&track).to_string();
    let track_dir = ac.track_dir(&track_name);
    let mut rows = vec![RowInfo {
        key: TRACK_KEY.to_string(),
        title: ac
            .card(&track_name, &f.settings.config_track)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| track_name.clone()),
        id: track_name.clone(),
        version: None,
        disk: st.disk.row(TRACK_KEY, &track_ui_json(&track_dir, &f.settings.config_track), &f.folder.join(zip_rel(TRACK_KEY, &track)), &track_dir),
        source_dir: track_dir,
        root_name: track_name.clone(),
    }];
    for model in f.car_models() {
        let dir = ac.car_dir(&model);
        rows.push(RowInfo {
            key: car_key(&model),
            title: ac.car_card(&model).map(|c| c.name.clone()).unwrap_or_else(|| model.clone()),
            id: model.clone(),
            version: None,
            disk: st.disk.row(&car_key(&model), &dir.join("ui").join("ui_car.json"), &f.folder.join(zip_rel(&car_key(&model), &track)), &dir),
            source_dir: dir,
            root_name: model.clone(),
        });
    }
    for r in &mut rows {
        r.version = r.disk.version.clone();
    }

    ui.add_space(10.0);
    let mut start: Vec<(String, bool)> = Vec::new(); // (key, upload)
    theme::card(ui, t!("cs.items_title"), |ui| {
        ui.horizontal(|ui| {
            if ui
                .add(theme::outline_button(t!("cs.all_direct")))
                .on_hover_text(t!("cs.all_direct_hint"))
                .clicked()
            {
                for r in &rows {
                    if st.mode(&r.key) == Mode::Off {
                        st.modes.insert(r.key.clone(), Mode::Direct);
                    }
                    if st.mode(&r.key) == Mode::Direct && st.busy(&r.key).is_none() {
                        start.push((r.key.clone(), false));
                    }
                }
                save = true;
            }
            let zips = st.disk.zips(&f.folder);
            if !zips.is_empty() && st.jobs.is_empty() {
                let total: u64 = zips.iter().map(|(_, s)| s).sum();
                if st.confirm_delete_all {
                    if ui.add(theme::destructive_button(t!("cs.delete_all_confirm", n = zips.len(), size = mb(total))).small()).clicked() {
                        let mut failed = 0;
                        for (p, _) in &zips {
                            if std::fs::remove_file(p).is_err() {
                                failed += 1;
                            }
                        }
                        for e in st.entries.values_mut() {
                            if e.file.as_ref().map(|z| !f.folder.join(z).is_file()).unwrap_or(false) {
                                e.file = None;
                            }
                        }
                        st.msg = Some(if failed == 0 {
                            (t!("cs.delete_all_done", n = zips.len()), true)
                        } else {
                            (t!("cs.delete_all_failed", n = failed), false)
                        });
                        st.confirm_delete_all = false;
                        save = true;
                        st.disk.clear();
                    }
                    if ui.small_button(t!("common.cancel")).clicked() {
                        st.confirm_delete_all = false;
                    }
                } else if ui
                    .add(theme::outline_button(t!("cs.delete_all", size = mb(total))).small())
                    .on_hover_text(t!("cs.delete_all_hint"))
                    .clicked()
                {
                    st.confirm_delete_all = true;
                }
            }
            if cfg.provider == Provider::None {
                ui.label(theme::muted(t!("cs.upload_no_provider")));
            } else {
                ui.label(theme::muted(t!("cs.upload_provider", provider = cfg.provider.short())));
            }
        });
        ui.add_space(6.0);
        for r in &rows {
            ui.separator();
            let (s, u) = item_row(ui, st, r, &f.folder, &track, cfg);
            save |= s;
            if let Some(upload) = u {
                start.push((r.key.clone(), upload));
            }
        }
    });

    for (key, upload) in start {
        let Some(r) = rows.iter().find(|r| r.key == key) else { continue };
        let target = if upload {
            match cfg.upload_target(server_name) {
                Ok(t) => t,
                Err(e) => {
                    st.msg = Some((e, false));
                    continue;
                }
            }
        } else {
            Upload::None
        };
        let job = spawn(JobSpec {
            key: r.key.clone(),
            label: r.title.clone(),
            server_folder: f.folder.clone(),
            source_dir: r.source_dir.clone(),
            root_name: r.root_name.clone(),
            zip_rel: zip_rel(&r.key, &track),
            version: r.version.clone(),
            reuse_zip: true,
            upload: target,
        });
        st.jobs.push(job);
    }

    if save {
        if let Err(e) = st.save() {
            st.msg = Some((e, false));
        }
    }
    if !st.jobs.is_empty() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    changed_cfg
}

/// Alle zips (ook half afgemaakte `.zip.part`) in cfg/cm_content, met grootte.
fn local_zips(folder: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(rd) = std::fs::read_dir(folder.join(CONTENT_DIR)) else { return Vec::new() };
    rd.flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.ends_with(".zip") || n.ends_with(".zip.part")
        })
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.len())))
        .collect()
}

fn zip_delete_button(ui: &mut egui::Ui) -> bool {
    ui.add(theme::outline_button(t!("cs.zip_delete")).small())
        .on_hover_text(t!("cs.zip_delete_hint"))
        .clicked()
}

/// Eén regel voor een auto of de track. Geeft (opslaan, taak starten met upload ja/nee) terug.
fn item_row(
    ui: &mut egui::Ui,
    st: &mut ShareState,
    r: &RowInfo,
    folder: &Path,
    track: &str,
    cfg: &ShareSettings,
) -> (bool, Option<bool>) {
    let p = theme::palette();
    let mut save = false;
    let mut start = None;
    let mut delete = false;
    let zrel = zip_rel(&r.key, track);
    let zpath = folder.join(&zrel);
    let zip_len = r.disk.zip_len();
    let fresh = r.disk.fresh();
    let available = r.disk.available;

    ui.horizontal_wrapped(|ui| {
        let head = if r.key == TRACK_KEY { t!("cs.row_track", title = r.title) } else { t!("cs.row_car", title = r.title) };
        ui.label(egui::RichText::new(head).font(theme::semibold(14.0)));
        ui.label(theme::muted(&r.id).size(12.0));
        if let Some(v) = &r.version {
            theme::badge(ui, &format!("v{v}"), p.muted_fg);
        }
        if !available {
            theme::badge(ui, t!("cs.not_in_ac"), p.destructive);
        }
    });

    ui.horizontal_wrapped(|ui| {
        let mut mode = st.mode(&r.key);
        egui::ComboBox::from_id_source(format!("share_mode_{}", r.key))
            .width(200.0)
            .selected_text(mode.label())
            .show_ui(ui, |ui| {
                for m in [Mode::Off, Mode::Direct, Mode::Link] {
                    ui.selectable_value(&mut mode, m, m.label());
                }
            });
        if mode != st.mode(&r.key) {
            st.modes.insert(r.key.clone(), mode);
            if mode == Mode::Direct {
                if zip_len.is_some() {
                    st.entry(&r.key).file = Some(zrel.clone());
                }
                if available && !fresh && st.busy(&r.key).is_none() {
                    start = Some(false);
                }
            }
            save = true;
        }

        if let Some(job) = st.busy(&r.key) {
            let (frac, text) = job.fraction();
            ui.add(egui::ProgressBar::new(frac).desired_width(260.0).text(text));
            return;
        }

        match mode {
            Mode::Off => {}
            Mode::Direct => {
                match zip_len {
                    Some(len) => {
                        ui.label(theme::muted(format!("zip {}", mb(len))));
                        if !fresh && available {
                            ui.colored_label(p.warning, t!("cs.zip_outdated"));
                        }
                    }
                    None => {
                        ui.colored_label(p.warning, t!("cs.zip_missing"));
                    }
                }
                if ui
                    .add_enabled(available, theme::outline_button(t!("cs.pack")).small())
                    .on_hover_text(zpath.display().to_string())
                    .clicked()
                {
                    let _ = std::fs::remove_file(&zpath);
                    start = Some(false);
                }
                if zip_len.is_some() && zip_delete_button(ui) {
                    delete = true;
                }
            }
            Mode::Link => {
                let e = st.entries.entry(r.key.clone()).or_default();
                let mut url = e.url.clone().unwrap_or_default();
                if ui
                    .add(egui::TextEdit::singleline(&mut url).desired_width(380.0).hint_text(t!("cs.link_hint")))
                    .changed()
                {
                    e.url = Some(url);
                    save = true;
                }
                if cfg.provider != Provider::None {
                    let too_big = cfg.provider == Provider::Catbox
                        && zip_len.map(|l| l > CATBOX_LIMIT).unwrap_or(false);
                    let resp = ui.add_enabled(
                        available && !too_big,
                        theme::outline_button(t!("cs.upload_to", provider = cfg.provider.short())).small(),
                    );
                    let resp = if too_big { resp.on_disabled_hover_text(t!("cs.zip_too_big")) } else { resp };
                    if resp.clicked() {
                        start = Some(true);
                    }
                }
                if let Some(len) = zip_len {
                    ui.label(theme::muted(t!("cs.local_zip", size = mb(len))));
                    if zip_delete_button(ui) {
                        delete = true;
                    }
                }
            }
        }
    });

    if delete {
        st.disk.clear();
        match std::fs::remove_file(&zpath) {
            Ok(()) => {
                st.entry(&r.key).file = None;
                st.msg = Some((t!("cs.zip_deleted", title = r.title), true));
                save = true;
            }
            Err(e) => st.msg = Some((t!("cs.zip_delete_failed", title = r.title, e = e), false)),
        }
    }

    if st.mode(&r.key) != Mode::Off && st.busy(&r.key).is_none() {
        ui.horizontal(|ui| {
            ui.label(theme::muted(t!("cs.cm_version")).size(12.0));
            let e = st.entries.entry(r.key.clone()).or_default();
            if e.version.is_none() {
                e.version = r.version.clone();
            }
            let mut v = e.version.clone().unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut v).desired_width(80.0))
                .on_hover_text(t!("cs.cm_version_hint"))
                .changed()
            {
                e.version = Some(v);
                save = true;
            }
        });
    }
    (save, start)
}

// ---------- Hulpfuncties ----------

fn random_token(len: usize) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut out = String::with_capacity(len);
    let mut counter = 0u64;
    while out.len() < len {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(counter);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        let mut v = h.finish();
        for _ in 0..8 {
            if out.len() >= len {
                break;
            }
            out.push(CHARS[(v % CHARS.len() as u64) as usize] as char);
            v /= CHARS.len() as u64;
        }
        counter += 1;
    }
    out
}

fn base64url(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// Mapnaam voor Dropbox: alleen veilige ASCII-tekens.
fn ascii_name(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if n.trim_matches('_').is_empty() {
        "ac-server".into()
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_matches_rfc7636_example() {
        use sha2::{Digest, Sha256};
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(base64url(&Sha256::digest(v.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn dropbox_direct_link() {
        assert_eq!(direct_dropbox("https://www.dropbox.com/scl/fi/x/a.zip?rlkey=k&dl=0"), "https://www.dropbox.com/scl/fi/x/a.zip?rlkey=k&dl=1");
        assert_eq!(direct_dropbox("https://x/a.zip"), "https://x/a.zip?dl=1");
    }

    #[test]
    fn json_uses_camel_case_and_skips_empty() {
        let mut st = ShareState {
            folder: std::env::temp_dir().join("acw_share_test"),
            modes: BTreeMap::new(),
            entries: BTreeMap::new(),
            params: serde_json::json!({}),
            jobs: Vec::new(),
            msg: None,
            direct_base: None,
            confirm_delete_all: false,
            disk: DiskCache::default(),
        };
        let _ = std::fs::remove_dir_all(&st.folder);
        st.modes.insert(car_key("a"), Mode::Link);
        st.entry(&car_key("a")).url = Some("https://x/a.zip".into());
        st.entry(&car_key("a")).version = Some("1.2".into());
        st.modes.insert(car_key("b"), Mode::Direct); // geen zip: valt weg
        st.save().unwrap();
        let text = std::fs::read_to_string(content_json_path(&st.folder)).unwrap();
        assert!(text.contains("\"cars\""));
        assert!(text.contains("\"url\": \"https://x/a.zip\""));
        assert!(text.contains("\"version\": \"1.2\""));
        assert!(!text.contains("\"b\""));
        let back = ShareState::load(&st.folder);
        assert_eq!(back.mode(&car_key("a")), Mode::Link);
    }

    /// Pakt een echte auto in en zet hem op "direct", plus een linkvoorbeeld.
    /// `ACWRAP_E2E_DIR=<servermap> ACWRAP_AC=<AC-map> ACWRAP_CAR=<model> cargo test e2e_direct_share -- --ignored`
    #[test]
    #[ignore]
    fn e2e_direct_share() {
        let server = PathBuf::from(std::env::var("ACWRAP_E2E_DIR").unwrap());
        let ac = PathBuf::from(std::env::var("ACWRAP_AC").unwrap());
        let car = std::env::var("ACWRAP_CAR").unwrap();
        let key = car_key(&car);
        let rel = zip_rel(&key, "");
        let src = ac.join("content").join("cars").join(&car);
        let prog = Arc::new(Mutex::new(Progress::default()));
        let t = std::time::Instant::now();
        pack(&src, &car, &server.join(&rel), &prog).unwrap();
        println!("ingepakt in {:?}: {}", t.elapsed(), mb(std::fs::metadata(server.join(&rel)).unwrap().len()));
        let mut st = ShareState::load(&server);
        st.modes.insert(key.clone(), Mode::Direct);
        st.entry(&key).file = Some(rel);
        st.entry(&key).version = read_version(&src.join("ui").join("ui_car.json"));
        st.modes.insert(car_key("voorbeeld_link"), Mode::Link);
        st.entry(&car_key("voorbeeld_link")).url = Some("https://example.com/x.zip".into());
        st.save().unwrap();
        println!("{}", std::fs::read_to_string(content_json_path(&server)).unwrap());
    }

    /// Volledige keten zoals bij Start: downloadserver, content.json met url, AssettoServer.
    /// Verwacht een zip van `e2e_direct_share` in dezelfde servermap.
    #[test]
    #[ignore]
    fn e2e_direct_chain() {
        let server = PathBuf::from(std::env::var("ACWRAP_E2E_DIR").unwrap());
        let car = std::env::var("ACWRAP_CAR").unwrap();
        let mut st = ShareState::load(&server);
        assert!(st.has_direct(), "eerst e2e_direct_share draaien");
        let mut host = crate::content::file_host::FileHost::default();
        host.ensure_started(DEFAULT_PORT).unwrap();
        st.direct_base = Some(format!("http://127.0.0.1:{DEFAULT_PORT}/{}", server_slug(&server)));
        st.save().unwrap();
        for (p, f) in st.direct_files() {
            host.publish(&p, f, 0);
        }
        let mut child = std::process::Command::new(server.join("AssettoServer.exe"))
            .current_dir(&server)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut details = None;
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if let Ok(r) = ureq::get("http://127.0.0.1:8081/api/details").call() {
                details = r.into_json::<serde_json::Value>().ok();
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        let details = details.expect("server niet bereikbaar");
        let url = details["content"]["cars"][&car]["url"].as_str().expect("geen url in /api/details").to_string();
        println!("url in /api/details: {url}");
        let resp = ureq::head(&url).call().unwrap();
        println!("HEAD {} {} bytes", resp.status(), resp.header("Content-Length").unwrap_or("?"));
        assert_eq!(resp.status(), 200);
    }

    #[test]
    fn pack_creates_zip_with_root_folder() {
        let dir = std::env::temp_dir().join("acw_pack_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/ui")).unwrap();
        std::fs::write(dir.join("src/data.acd"), b"abc").unwrap();
        std::fs::write(dir.join("src/ui/ui_car.json"), b"{\"version\":\"0.9\"}").unwrap();
        let prog = Arc::new(Mutex::new(Progress::default()));
        let dest = dir.join("out/car_x.zip");
        pack(&dir.join("src"), "x", &dest, &prog).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"x/data.acd".to_string()));
        assert!(names.contains(&"x/ui/ui_car.json".to_string()));
        assert_eq!(read_version(&dir.join("src/ui/ui_car.json")).as_deref(), Some("0.9"));
        assert!(zip_is_fresh(&dest, &dir.join("src")));
    }

    use crate::test_util::{write, TempDir};

    #[test]
    fn names_and_paths() {
        assert_eq!(car_key("ks_x"), "car:ks_x");
        assert_eq!(server_slug(Path::new("C:\\srv\\Mijn Server (1)")), "mijn_server__1_");
        assert_eq!(server_slug(Path::new("C:\\srv\\???")), "ac-server");
        assert_eq!(zip_rel("car:ks_x", "ignored"), "cfg/cm_content/car_ks_x.zip");
        assert_eq!(zip_rel(TRACK_KEY, "csp/1/../shuto"), "cfg/cm_content/track_shuto.zip");
        assert_eq!(content_json_path(Path::new("S")), Path::new("S").join("cfg/cm_content").join("content.json"));
        assert_eq!(ascii_name("Ä b-c_d"), "__b-c_d");
    }

    #[test]
    fn track_ui_json_prefers_layout() {
        let t = TempDir::new("cs_ui");
        assert_eq!(track_ui_json(t.path(), "lay"), t.join("ui").join("ui_track.json"));
        write(&t.join("ui/lay/ui_track.json"), r#"{"version": " "}"#);
        assert_eq!(track_ui_json(t.path(), "lay"), t.join("ui").join("lay").join("ui_track.json"));
        assert_eq!(track_ui_json(t.path(), ""), t.join("ui").join("ui_track.json"));
        // Lege versie telt niet.
        assert_eq!(read_version(&t.join("ui/lay/ui_track.json")), None);
        assert_eq!(read_version(&t.join("nope.json")), None);
    }

    #[test]
    fn share_settings_port_and_upload_target() {
        let mut s = ShareSettings::default();
        assert_eq!(s.port(), DEFAULT_PORT);
        s.port = 1234;
        assert_eq!(s.port(), 1234);
        assert!(s.upload_target("x").is_err());
        s.provider = Provider::Catbox;
        assert!(matches!(s.upload_target("x"), Ok(Upload::Catbox { .. })));
        s.provider = Provider::Dropbox;
        s.dropbox_app_key = "k".into();
        assert!(s.upload_target("x").is_err());
        s.dropbox_refresh_token = "r".into();
        match s.upload_target("Mijn server") {
            Ok(Upload::Dropbox { folder, .. }) => assert_eq!(folder, "Mijn_server"),
            _ => panic!("verwacht Dropbox"),
        }
    }

    #[test]
    fn state_load_save_modes() {
        let t = TempDir::new("cs_state");
        let srv = t.path();
        write(&srv.join("cfg/cm_content/car_a.zip"), "zip");
        write(
            &content_json_path(srv),
            "\u{feff}{\"cars\":{\"a\":{\"url\":\"http://h:8090/srv/car_a.zip\",\"file\":\"cfg/cm_content/car_a.zip\",\"version\":\"1\"},\
             \"b\":{\"url\":\"https://x/b.zip\"},\"c\":{}},\"track\":{\"file\":\"cfg/cm_content/track_t.zip\"}}",
        );
        let mut st = ShareState::load(srv);
        assert_eq!(st.mode("car:a"), Mode::Direct);
        assert_eq!(st.mode("car:b"), Mode::Link);
        assert_eq!(st.mode("car:c"), Mode::Off);
        assert_eq!(st.mode(TRACK_KEY), Mode::Direct);
        assert_eq!(st.mode("car:unknown"), Mode::Off);
        // Basis-URL van de vorige keer komt terug uit een direct item.
        assert_eq!(st.direct_base.as_deref(), Some("http://h:8090/srv"));
        // Alleen bestaande zips worden aangeboden.
        let slug = server_slug(srv);
        assert_eq!(st.direct_files(), vec![(format!("/{slug}/car_a.zip"), srv.join("cfg/cm_content/car_a.zip"))]);
        assert!(st.has_direct());
        assert_eq!(st.speed_limit(), 0);

        st.direct_base = Some("http://new:1/s".into());
        st.entry("car:b").url = Some("  https://y/b.zip  ".into());
        st.entry("car:b").file = Some("stale".into());
        st.entry("car:b").version = Some(" ".into());
        st.params = serde_json::json!({"downloadSpeedLimit": 1000});
        st.save().unwrap();
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(content_json_path(srv)).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "cars": {
                    "a": {"url": "http://new:1/s/car_a.zip", "file": "cfg/cm_content/car_a.zip", "version": "1"},
                    "b": {"url": "https://y/b.zip"}
                }
            })
        );
        let back = ShareState::load(srv);
        assert_eq!(back.speed_limit(), 1000);
        assert_eq!(back.mode(TRACK_KEY), Mode::Off);

        // Alles op "niet delen": content.json verdwijnt.
        let mut st = back;
        for k in ["car:a", "car:b"] {
            st.modes.insert(k.into(), Mode::Off);
        }
        st.save().unwrap();
        assert!(!content_json_path(srv).exists());
        assert!(srv.join("cfg/cm_wrapper_params.json").exists());
    }

    #[test]
    fn params_saved_without_existing_cfg_folder() {
        let t = TempDir::new("cs_params");
        let mut st = ShareState::load(t.path());
        st.params = serde_json::json!({"downloadSpeedLimit": 5});
        st.save().unwrap();
        assert!(!content_json_path(t.path()).exists());
        assert_eq!(ShareState::load(t.path()).speed_limit(), 5);
    }

    #[test]
    fn direct_without_base_has_no_url() {
        let t = TempDir::new("cs_nobase");
        let srv = t.path();
        write(&srv.join("cfg/cm_content/track_t.zip"), "zip");
        let mut st = ShareState::load(srv);
        st.modes.insert(TRACK_KEY.into(), Mode::Direct);
        st.entry(TRACK_KEY).file = Some(zip_rel(TRACK_KEY, "t"));
        st.save().unwrap();
        let text = std::fs::read_to_string(content_json_path(srv)).unwrap();
        assert_eq!(text, "{\n  \"track\": {\n    \"file\": \"cfg/cm_content/track_t.zip\"\n  }\n}");
    }
}
