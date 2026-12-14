//! AssettoServer 0.0.54 ophalen bij de eerste start.
//!
//! De release-zip van de wrapper bevat geen software van anderen. Ontbreekt `AssettoServer.exe`,
//! dan downloadt de wrapper de officiële zip van GitHub, controleert de SHA256 (zo is het exact
//! de versie waar de wrapper en de RubberbandPlugin op gebouwd zijn) en pakt hem uit naast de exe.
//! De zip bevat precies de sjabloonmap: AssettoServer.exe, dll's, `plugins\` en `utils\`.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

pub const VERSION: &str = "0.0.54";
pub const URL: &str =
    "https://github.com/compujuckel/AssettoServer/releases/download/v0.0.54/assetto-server-win-x64.zip";
pub const RELEASE_PAGE: &str = "https://github.com/compujuckel/AssettoServer/releases/tag/v0.0.54";
const SHA256: &str = "27e8a3960451f24a48bee8cb10d3c75ace3fcabae91105aed5bae9cfab378603";
/// Grootte van de zip, voor de voortgangsbalk als de server geen lengte meestuurt.
pub const SIZE: u64 = 47_056_143;

/// Voortgang, gedeeld met de UI-thread.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    phase: AtomicU8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Download,
    Verify,
    Extract,
}

impl Progress {
    pub fn phase(&self) -> Phase {
        match self.phase.load(Ordering::Relaxed) {
            1 => Phase::Verify,
            2 => Phase::Extract,
            _ => Phase::Download,
        }
    }

    fn set_phase(&self, p: Phase) {
        self.phase.store(p as u8, Ordering::Relaxed);
    }

    /// Fractie 0..1 van de download.
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed).max(1);
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).min(1.0)
    }
}

/// Downloadt, controleert en pakt uit in `target`. Geeft het aantal uitgepakte bestanden.
pub fn download_and_install(target: &Path, p: &Progress) -> Result<usize, String> {
    std::fs::create_dir_all(target).map_err(|e| t!("dl.err_folder", path = target.display(), err = e))?;
    let bytes = download(p)?;
    p.set_phase(Phase::Verify);
    verify(&bytes, SHA256)?;
    p.set_phase(Phase::Extract);
    extract(&bytes, target)
}

fn download(p: &Progress) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(60))
        .user_agent("ac-server-wrapper")
        .build();
    let resp = agent.get(URL).call().map_err(|e| t!("dl.err_download", err = e))?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(SIZE);
    p.total.store(total, Ordering::Relaxed);
    let mut reader = resp.into_reader();
    let mut bytes = Vec::with_capacity(total as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| t!("dl.err_download", err = e))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        p.done.store(bytes.len() as u64, Ordering::Relaxed);
    }
    Ok(bytes)
}

fn verify(bytes: &[u8], expected: &str) -> Result<(), String> {
    let hash: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if hash.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(t!("dl.err_hash", version = VERSION))
    }
}

fn extract(bytes: &[u8], target: &Path) -> Result<usize, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| t!("dl.err_zip", err = e))?;
    let mut count = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| t!("dl.err_zip", err = e))?;
        // enclosed_name weigert paden die buiten de doelmap uitkomen.
        let Some(rel) = f.enclosed_name() else { continue };
        let out = target.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| t!("dl.err_write", path = out.display(), err = e))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| t!("dl.err_write", path = parent.display(), err = e))?;
        }
        // Eerst weghalen: servermappen kunnen deze exe als hardlink delen, en schrijven
        // in een gedeeld bestand zou alle servers tegelijk (en halverwege) veranderen.
        let _ = std::fs::remove_file(&out);
        let mut file = std::fs::File::create(&out).map_err(|e| t!("dl.err_write", path = out.display(), err = e))?;
        std::io::copy(&mut f, &mut file).map_err(|e| t!("dl.err_write", path = out.display(), err = e))?;
        count += 1;
    }
    Ok(count)
}

/// Kan de wrapper in deze map schrijven? (Niet in bv. Program Files zonder beheerdersrechten.)
pub fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(".write_test");
    let ok = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn small_zip() -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("AssettoServer.exe", opt).unwrap();
            z.write_all(b"exe").unwrap();
            z.start_file("plugins/P/P.dll", opt).unwrap();
            z.write_all(b"dll").unwrap();
            z.start_file("../evil.txt", opt).unwrap();
            z.write_all(b"no").unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    /// Echte download van GitHub (47 MB). Draai met: cargo test --release real_download -- --ignored
    #[test]
    #[ignore]
    fn real_download() {
        let tmp = crate::test_util::TempDir::new("dl_real");
        let p = Progress::default();
        let n = download_and_install(tmp.path(), &p).unwrap();
        assert!(n > 30, "{n} bestanden");
        assert!(crate::server::provision::is_valid_template(tmp.path()));
        assert!(tmp.join("utils/FastLaneUtils.exe").is_file());
        assert!(tmp.join("plugins/GeoIPPlugin").is_dir());
    }

    #[test]
    fn verify_accepts_right_hash_and_rejects_wrong() {
        let data = b"abc";
        assert!(verify(data, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").is_ok());
        assert!(verify(data, SHA256).is_err());
    }

    #[test]
    fn extract_writes_files_and_skips_paths_outside_target() {
        let tmp = crate::test_util::TempDir::new("dl_extract");
        let dir = tmp.path();
        let target = dir.join("t");
        let n = extract(&small_zip(), &target).unwrap();
        assert_eq!(n, 2);
        assert!(target.join("AssettoServer.exe").is_file());
        assert!(target.join("plugins/P/P.dll").is_file());
        assert!(!dir.join("evil.txt").exists());
        assert!(crate::server::provision::is_valid_template(&target));
    }
}
