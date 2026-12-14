//! Servermappen klaarzetten: AssettoServer.exe + dll's + plugins kopiëren
//! en de benodigde content (track- en autodata) uit de AC-installatie halen.

use crate::server::{track_folder_name, SERVER_EXE};
use std::path::{Path, PathBuf};

/// Mappen naast de exe die mee gekopieerd worden.
const TEMPLATE_DIRS: [&str; 2] = ["plugins", "utils"];

/// Bestanden uit de trackmap die de server niet nodig heeft (grafisch/geluid).
const SKIP_EXT: [&str; 9] = ["dds", "png", "jpg", "jpeg", "bank", "mp4", "vao-patch", "wav", "ogg"];
const SKIP_TRACK_DIRS: [&str; 5] = ["texture", "skins", "extension", "_readme", "sfx"];

/// Zoekt een map met AssettoServer.exe, startend bij de wrapper-exe en de werkmap.
pub fn find_template_folder() -> Option<PathBuf> {
    let mut starts = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        starts.push(exe);
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd.join("x"));
    }
    for start in starts {
        let mut dir = start.parent().map(Path::to_path_buf);
        while let Some(d) = dir {
            if d.join(SERVER_EXE).is_file() {
                return Some(d);
            }
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    None
}

pub fn is_valid_template(dir: &Path) -> bool {
    dir.join(SERVER_EXE).is_file()
}

/// Kopieert AssettoServer.exe, de dll's ernaast en plugins/utils naar `target`.
/// Bestaande bestanden worden overschreven (zo werkt het ook als update).
pub fn install_server_binaries(template: &Path, target: &Path) -> Result<usize, String> {
    if !is_valid_template(template) {
        return Err(t!("prov.no_exe_in_template", exe = SERVER_EXE, dir = template.display()));
    }
    if same_dir(template, target) {
        return Err(t!("prov.same_dir").into());
    }
    std::fs::create_dir_all(target).map_err(|e| t!("prov.cannot_create", path = target.display(), err = e))?;

    let mut count = 0;
    let rd = std::fs::read_dir(template).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if lower == SERVER_EXE.to_ascii_lowercase() || lower.ends_with(".dll") {
            // Als hardlink: de exe is ~100 MB en verder gelijk voor elke server. Niemand schrijft erin
            // (place en de download zetten altijd een nieuw bestand neer), dus delen is veilig.
            place(&path, &target.join(&name), true)?;
            count += 1;
        }
    }
    for dir in TEMPLATE_DIRS {
        let src = template.join(dir);
        if src.is_dir() {
            count += copy_tree(&src, &target.join(dir), &|_| true, true)?;
        }
    }
    Ok(count)
}

pub struct SyncReport {
    /// Bijgewerkte bestanden (gekopieerd of gelinkt).
    pub copied: usize,
    /// Waarvan als hardlink geplaatst (kost geen extra schijfruimte).
    pub linked: usize,
    pub linked_bytes: u64,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

// ---------- Hardlinks ----------
//
// Met hardlinks staat een bestand maar één keer op schijf; de servermap en de AC-installatie delen het.
// Regel: in een (mogelijk) gelinkt bestand wordt nooit geschreven, want dan verandert het origineel mee.
// Daarom haalt `place` het doelbestand altijd eerst weg en zet er dan een nieuwe link of kopie neer.

/// Uitkomst van de precheck voor hardlinks.
pub struct LinkCheck {
    /// (gelukt, melding) per doelmap, of één regel als er geen testbestand is.
    pub lines: Vec<(bool, String)>,
}

impl LinkCheck {
    /// Alle doelmappen ondersteunen hardlinks.
    #[cfg(test)]
    pub fn ok(&self) -> bool {
        self.lines.iter().all(|(ok, _)| *ok)
    }
}

/// Test echt een hardlink van een bestand uit de AC-installatie naar elke doelmap (en ruimt die direct op).
pub fn check_hardlinks(ac_root: &Path, targets: &[(String, PathBuf)]) -> LinkCheck {
    let mut lines = Vec::new();
    let sample = [
        ac_root.join("system").join("data").join("surfaces.ini"),
        ac_root.join("content").join("cars").join("abarth500").join("data.acd"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .or_else(|| {
        std::fs::read_dir(ac_root.join("content").join("cars")).ok()?.flatten().find_map(|e| {
            let p = e.path().join("data.acd");
            p.is_file().then_some(p)
        })
    });
    let Some(sample) = sample else {
        return LinkCheck {
            lines: vec![(false, t!("prov.link.no_sample").into())],
        };
    };
    for (label, dir) in targets {
        // Bestaat de map nog niet, test dan in de dichtstbijzijnde bovenliggende map die wel bestaat.
        let mut test_dir = dir.clone();
        while !test_dir.is_dir() {
            match test_dir.parent() {
                Some(p) => test_dir = p.to_path_buf(),
                None => break,
            }
        }
        let probe = test_dir.join(format!(".acwrap_linktest_{}", std::process::id()));
        let _ = std::fs::remove_file(&probe);
        match std::fs::hard_link(&sample, &probe) {
            Ok(()) => {
                let _ = std::fs::remove_file(&probe);
                lines.push((true, t!("prov.link.ok", label = label, dir = dir.display())));
            }
            Err(e) => {
                let why = match e.raw_os_error() {
                    Some(17) => t!("prov.link.other_drive").to_string(),
                    Some(1) | Some(50) => t!("prov.link.unsupported").to_string(),
                    Some(5) => t!("prov.link.no_write").to_string(),
                    _ => e.to_string(),
                };
                lines.push((false, t!("prov.link.fail", label = label, why = why, dir = dir.display())));
            }
        }
    }
    LinkCheck { lines }
}

/// Zet `src` op `dst`: als hardlink als dat mag en kan, anders als kopie. Geeft true bij een link.
fn place(src: &Path, dst: &Path, link: bool) -> Result<bool, String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| t!("prov.cannot_create", path = parent.display(), err = e))?;
    }
    // Nooit over een bestaand bestand heen schrijven: dat kan een link naar de AC-installatie zijn.
    if dst.exists() {
        std::fs::remove_file(dst).map_err(|e| t!("prov.cannot_replace", path = dst.display(), err = e))?;
    }
    if link && std::fs::hard_link(src, dst).is_ok() {
        return Ok(true);
    }
    std::fs::copy(src, dst).map_err(|e| t!("prov.copy_failed", path = src.display(), err = e))?;
    // De kopie krijgt de wijzigingsdatum van de bron, zodat de volgende sync hem als gelijk ziet.
    // Dit is een nieuwe kopie (geen link), dus schrijven raakt de bron niet.
    if let Ok(t) = std::fs::metadata(src).and_then(|m| m.modified()) {
        if let Ok(f) = std::fs::File::options().write(true).open(dst) {
            let _ = f.set_modified(t);
        }
    }
    Ok(false)
}

fn same_size_and_time(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.len() == y.len() && x.modified().ok().is_some() && x.modified().ok() == y.modified().ok(),
        _ => false,
    }
}

/// Resultaat van het omzetten van bestaande kopieën naar hardlinks.
#[derive(Default)]
pub struct RelinkReport {
    pub files: usize,
    pub bytes: u64,
    pub failed: usize,
}

/// Vervangt kopieën in `server/content` (en system/data) door hardlinks naar dezelfde bestanden in de
/// AC-installatie. Alleen als grootte én wijzigingsdatum gelijk zijn (een kopie houdt de datum van het
/// origineel); afwijkende of eigen bestanden (gegenereerde rijlijnen, layout-spline) blijven staan.
pub fn relink_server(ac_root: &Path, server: &Path) -> RelinkReport {
    let mut rep = RelinkReport::default();
    for sub in [PathBuf::from("content"), PathBuf::from("system").join("data")] {
        relink_dir(&ac_root.join(&sub), &server.join(&sub), &mut rep);
    }
    rep
}

fn relink_dir(ac: &Path, server: &Path, rep: &mut RelinkReport) {
    let Ok(rd) = std::fs::read_dir(server) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let src = ac.join(e.file_name());
        if p.is_dir() {
            relink_dir(&src, &p, rep);
        } else {
            relink_file(&src, &p, rep);
        }
    }
}

/// Zet een hardlink naar `src` over de kopie `p` heen, als grootte en wijzigingsdatum gelijk zijn.
fn relink_file(src: &Path, p: &Path, rep: &mut RelinkReport) {
    if !src.is_file() || !same_size_and_time(src, p) {
        return;
    }
    let len = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    // Eerst de link onder een tijdelijke naam maken en die dan over de kopie heen zetten
    // (rename vervangt op Windows in één stap): zo raak je nooit een bestand kwijt.
    let mut tmp_name = p.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".acwrap_link_tmp");
    let tmp = p.with_file_name(tmp_name);
    let _ = std::fs::remove_file(&tmp);
    if std::fs::hard_link(src, &tmp).is_ok() && std::fs::rename(&tmp, p).is_ok() {
        rep.files += 1;
        rep.bytes += len;
    } else {
        let _ = std::fs::remove_file(&tmp);
        rep.failed += 1;
    }
}

/// Vervangt kopieën van AssettoServer.exe en de dll's in `server` door hardlinks naar de bronmap,
/// als grootte en wijzigingsdatum gelijk zijn (een kopie houdt de datum van de bron).
pub fn relink_binaries(template: &Path, server: &Path) {
    let mut rep = RelinkReport::default();
    if same_dir(template, server) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(server) else { return };
    for e in rd.flatten() {
        let lower = e.file_name().to_string_lossy().to_ascii_lowercase();
        let p = e.path();
        if p.is_file() && (lower == SERVER_EXE.to_ascii_lowercase() || lower.ends_with(".dll")) {
            relink_file(&template.join(e.file_name()), &p, &mut rep);
        }
    }
}

/// Haalt track- en autodata uit de AC-installatie naar `server/content`.
/// Kopieert alleen wat ontbreekt of in grootte verschilt.
pub fn sync_content(
    ac_root: &Path,
    server: &Path,
    track: &str,
    layout: &str,
    models: &[String],
    include_track_kn5: bool,
    link: bool,
) -> Result<SyncReport, String> {
    let mut report = SyncReport {
        copied: 0,
        linked: 0,
        linked_bytes: 0,
        warnings: Vec::new(),
        notes: Vec::new(),
    };
    let ac_content = ac_root.join("content");
    if !ac_content.is_dir() {
        return Err(t!("prov.no_content_dir", dir = ac_root.display()));
    }

    // system/data/surfaces.ini hoort bij de checksums.
    let surfaces = ac_root.join("system").join("data").join("surfaces.ini");
    let surfaces_dst = server.join("system").join("data").join("surfaces.ini");
    if surfaces.is_file() {
        sync_file(&surfaces, &surfaces_dst, link, &mut report)?;
    }

    if !track.is_empty() {
        let name = track_folder_name(track);
        let src = ac_content.join("tracks").join(name);
        if src.is_dir() {
            let dst = server.join("content").join("tracks").join(name);
            copy_track(&src, &dst, layout, include_track_kn5, link, &mut report)?;
            disable_invalid_aip(&dst, &mut report.warnings);
            match mirror_layout_ai(&dst, layout) {
                Ok(Some(note)) => report.notes.push(note),
                Ok(None) => {}
                Err(e) => report.warnings.push(e),
            }
            match crate::content::track_params::ensure_params(server, &src, track, layout) {
                Ok(Some(note)) => report.notes.push(note),
                Ok(None) => {}
                Err(w) => report.warnings.push(w),
            }
        } else {
            report
                .warnings
                .push(t!("prov.track_not_found", name = name, dir = ac_content.display()));
        }
    }

    for model in models {
        let src = ac_content.join("cars").join(model);
        if !src.is_dir() {
            report
                .warnings
                .push(t!("prov.car_not_found", model = model));
            continue;
        }
        let dst = server.join("content").join("cars").join(model);
        let mut found_acd = false;
        if let Ok(rd) = std::fs::read_dir(&src) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                let wanted = (n.starts_with("data") && n.ends_with(".acd")) || n == "collider.kn5";
                if wanted && e.path().is_file() {
                    if n.ends_with(".acd") {
                        found_acd = true;
                    }
                    sync_file(&e.path(), &dst.join(e.file_name()), link, &mut report)?;
                }
            }
        }
        if !found_acd {
            report.warnings.push(t!("prov.car_no_acd", model = model));
        }
    }
    Ok(report)
}

fn copy_track(src: &Path, dst: &Path, layout: &str, include_kn5: bool, link: bool, rep: &mut SyncReport) -> Result<(), String> {
    let root = src.to_path_buf();
    // Komt de spline van de layout straks in <track>/ai/, dan de basis-spline daar niet eerst neerzetten.
    let base_ai = src.join("ai");
    let skip_base_spline = !layout.is_empty() && layout_has_spline(&src.join(layout).join("ai"));
    let filter = move |p: &Path| -> bool {
        if skip_base_spline
            && p.parent() == Some(base_ai.as_path())
            && p.file_name().map(|n| is_spline_file(&n.to_string_lossy())).unwrap_or(false)
        {
            return false;
        }
        if p.is_dir() {
            let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            return !SKIP_TRACK_DIRS.contains(&n.as_str());
        }
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if SKIP_EXT.contains(&ext.as_str()) {
            return false;
        }
        if ext == "aip" && !is_valid_aip(p) {
            // Sommige tracks hebben een hernoemde .ai als .aip; AssettoServer crasht daarop.
            return false;
        }
        if ext == "kn5" {
            // De server checksumt alleen kn5-bestanden in de hoofdmap van de track.
            return include_kn5 && p.parent() == Some(root.as_path());
        }
        true
    };
    sync_tree(src, dst, &filter, false, link, rep)
}

fn is_spline_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("fast_lane") && (n.ends_with(".ai") || n.ends_with(".aip") || n.ends_with(".bin"))
}

/// `true` als de map een bruikbare spline heeft (`fast_lane.ai` of een geldige `fast_lane.aip`).
fn layout_has_spline(ai_dir: &Path) -> bool {
    std::fs::read_dir(ai_dir)
        .map(|rd| {
            rd.flatten().any(|e| {
                let p = e.path();
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                p.is_file() && is_spline_file(&n) && (n.ends_with(".ai") || (n.ends_with(".aip") && is_valid_aip(&p)))
            })
        })
        .unwrap_or(false)
}

/// AssettoServer 0.0.54 zoekt de spline alleen in `<track>/ai/`, niet in `<track>/<layout>/ai/`.
/// Daarom zetten we de spline van de gekozen layout (ook) in `<track>/ai/` van de servermap.
/// Oude fast_lane-bestanden daar worden vervangen, zodat wisselen van layout ook werkt.
pub fn mirror_layout_ai(track_dst: &Path, layout: &str) -> Result<Option<String>, String> {
    if layout.is_empty() {
        return Ok(None);
    }
    let src = track_dst.join(layout).join("ai");
    let files: Vec<PathBuf> = match std::fs::read_dir(&src) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.file_name().map(|n| is_spline_file(&n.to_string_lossy())).unwrap_or(false))
            .collect(),
        Err(_) => return Ok(None),
    };
    if !files.iter().any(|p| {
        let n = p.file_name().unwrap().to_string_lossy().to_ascii_lowercase();
        n.ends_with(".ai") || (n.ends_with(".aip") && is_valid_aip(p))
    }) {
        return Ok(None);
    }
    if !layout_ai_mirror_stale(track_dst, layout) {
        return Ok(None);
    }
    let dst = track_dst.join("ai");
    std::fs::create_dir_all(&dst).map_err(|e| t!("prov.cannot_create", path = dst.display(), err = e))?;
    if let Ok(rd) = std::fs::read_dir(&dst) {
        for e in rd.flatten() {
            if is_spline_file(&e.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    for f in &files {
        copy_file(f, &dst.join(f.file_name().unwrap()))?;
    }
    Ok(Some(t!("prov.layout_spline_copied", layout = layout, dir = dst.display())))
}

/// `true` als `<track>/ai/` niet dezelfde fast_lane-bestanden heeft als `<track>/<layout>/ai/`.
pub fn layout_ai_mirror_stale(track_dst: &Path, layout: &str) -> bool {
    if layout.is_empty() {
        return false;
    }
    let list = |dir: &Path| -> Vec<(String, u64)> {
        let mut v: Vec<(String, u64)> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| is_spline_file(&e.file_name().to_string_lossy()))
                    .map(|e| {
                        (
                            e.file_name().to_string_lossy().to_ascii_lowercase(),
                            e.metadata().map(|m| m.len()).unwrap_or(0),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let layout_files = list(&track_dst.join(layout).join("ai"));
    !layout_files.is_empty() && layout_files != list(&track_dst.join("ai"))
}

/// Een echte .aip is een zip-archief (begint met "PK").
pub fn is_valid_aip(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 2];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map(|_| &magic == b"PK")
        .unwrap_or(false)
}

/// Ongeldige .aip-bestanden in de servermap hernoemen, zodat de .ai gebruikt wordt.
fn disable_invalid_aip(track_dst: &Path, warnings: &mut Vec<String>) {
    let mut dirs = vec![track_dst.join("ai")];
    if let Ok(rd) = std::fs::read_dir(track_dst) {
        dirs.extend(rd.flatten().map(|e| e.path().join("ai")));
    }
    for dir in dirs {
        let aip = dir.join("fast_lane.aip");
        if aip.is_file() && !is_valid_aip(&aip) {
            let _ = std::fs::rename(&aip, dir.join("fast_lane.aip.invalid"));
            warnings.push(t!("prov.aip_disabled", path = aip.display()));
        }
    }
}

fn copy_tree(
    src: &Path,
    dst: &Path,
    filter: &dyn Fn(&Path) -> bool,
    overwrite: bool,
) -> Result<usize, String> {
    let mut rep = SyncReport { copied: 0, linked: 0, linked_bytes: 0, warnings: Vec::new(), notes: Vec::new() };
    sync_tree(src, dst, filter, overwrite, false, &mut rep)?;
    Ok(rep.copied)
}

fn sync_tree(
    src: &Path,
    dst: &Path,
    filter: &dyn Fn(&Path) -> bool,
    overwrite: bool,
    link: bool,
    rep: &mut SyncReport,
) -> Result<(), String> {
    let rd = std::fs::read_dir(src).map_err(|e| t!("prov.cannot_read", path = src.display(), err = e))?;
    for entry in rd.flatten() {
        let path = entry.path();
        if !filter(&path) {
            continue;
        }
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            sync_tree(&path, &target, filter, overwrite, link, rep)?;
        } else if overwrite {
            copy_file(&path, &target)?;
            rep.copied += 1;
        } else {
            sync_file(&path, &target, link, rep)?;
        }
    }
    Ok(())
}

/// Zet het bestand neer als het ontbreekt of in grootte of wijzigingsdatum verschilt.
/// Een hardlink is hetzelfde bestand en dus altijd gelijk.
fn sync_file(src: &Path, dst: &Path, link: bool, rep: &mut SyncReport) -> Result<(), String> {
    if same_size_and_time(src, dst) {
        return Ok(());
    }
    let src_len = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    rep.copied += 1;
    if place(src, dst, link)? {
        rep.linked += 1;
        rep.linked_bytes += src_len;
    }
    Ok(())
}

/// Altijd een echte kopie (serverbinaries, plugins): die worden later bijgewerkt en mogen niet gedeeld zijn.
fn copy_file(src: &Path, dst: &Path) -> Result<(), String> {
    place(src, dst, false).map(|_| ())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Maakt een veilige mapnaam van een servernaam.
pub fn folder_name_for(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        "server".into()
    } else {
        cleaned
    }
}

/// Wat `duplicate_folder` overslaat of meeneemt (pad relatief aan de servermap, met `/`).
fn duplicate_wants(rel: &str, copy_content: bool) -> bool {
    let r = rel.to_ascii_lowercase();
    let skip = ["logs", "cache", "cfg/cm_content"];
    if skip.iter().any(|s| r == *s || r.starts_with(&format!("{s}/"))) || r.ends_with(".exe.old") {
        return false;
    }
    if !copy_content && (r == "content" || r.starts_with("content/")) {
        // Content komt opnieuw uit de AC-installatie; alleen de AI-lijnen (ook gegenereerde) gaan mee.
        return r == "content" || r.split('/').any(|c| c == "ai") || !r.contains('.');
    }
    true
}

fn copy_filtered(src: &Path, dst: &Path, rel: &str, copy_content: bool, n: &mut usize) -> Result<(), String> {
    for e in std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if !duplicate_wants(&r, copy_content) {
            continue;
        }
        let (from, to) = (e.path(), dst.join(&name));
        if from.is_dir() {
            copy_filtered(&from, &to, &r, copy_content, n)?;
        } else {
            std::fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
            std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
            *n += 1;
        }
    }
    Ok(())
}

/// Kopieert een servermap naar een nieuwe map, zonder logs, cache en content-zips.
/// `copy_content = false`: van `content/` alleen de AI-lijnen; de rest haalt de sync uit de AC-installatie.
/// Geeft het aantal gekopieerde bestanden terug.
pub fn duplicate_folder(src: &Path, dst: &Path, copy_content: bool) -> Result<usize, String> {
    if dst.exists() && std::fs::read_dir(dst).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(t!("dup.err_exists", dir = dst.display()));
    }
    let s = src.canonicalize().map_err(|e| e.to_string())?;
    // Doelmap bestaat vaak nog niet: vergelijk via de dichtstbijzijnde bestaande bovenmap.
    let mut probe = dst.to_path_buf();
    let mut rest = Vec::new();
    while !probe.exists() {
        match (probe.file_name().map(|n| n.to_owned()), probe.parent()) {
            (Some(n), Some(p)) => {
                rest.push(n);
                probe = p.to_path_buf();
            }
            _ => break,
        }
    }
    let mut d_abs = probe.canonicalize().unwrap_or(probe);
    for n in rest.iter().rev() {
        d_abs.push(n);
    }
    if d_abs.starts_with(&s) {
        return Err(t!("dup.err_inside").into());
    }
    let mut n = 0;
    copy_filtered(&s, dst, "", copy_content, &mut n)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hardlinks: sync deelt de bestanden, maar schrijven in de servermap mag de AC-bron nooit veranderen.
    #[test]
    fn hardlink_sync_never_touches_source() {
        let tmp = std::env::temp_dir().join(format!("acwrap_link_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let ac = tmp.join("ac");
        let server = tmp.join("server");
        let track = ac.join("content").join("tracks").join("t");
        std::fs::create_dir_all(track.join("ai")).unwrap();
        std::fs::create_dir_all(track.join("data")).unwrap();
        std::fs::write(track.join("ai").join("fast_lane.ai"), b"origineel").unwrap();
        std::fs::write(track.join("data").join("surfaces.ini"), b"[SURFACE_0]").unwrap();
        let car = ac.join("content").join("cars").join("c");
        std::fs::create_dir_all(&car).unwrap();
        std::fs::write(car.join("data.acd"), b"acd").unwrap();

        let check = check_hardlinks(&ac, &[("srv".into(), server.clone())]);
        // Zonder surfaces.ini/abarth valt de sample terug op de eerste data.acd.
        assert!(check.ok(), "{:?}", check.lines.iter().map(|l| &l.1).collect::<Vec<_>>());

        let r = sync_content(&ac, &server, "t", "", &["c".into()], false, true).unwrap();
        assert_eq!(r.copied, 3);
        assert_eq!(r.linked, 3);
        let dst_ai = server.join("content").join("tracks").join("t").join("ai").join("fast_lane.ai");
        assert_eq!(std::fs::read(&dst_ai).unwrap(), b"origineel");

        // Gegenereerde rijlijn over het gelinkte bestand heen: de bron blijft gelijk.
        crate::ai::ai_lanes::write_spline_vn1(&dst_ai, &[]).unwrap();
        assert_eq!(std::fs::read(track.join("ai").join("fast_lane.ai")).unwrap(), b"origineel");

        // place() over een bestaand gelinkt bestand: ook dan blijft de bron gelijk.
        let other = tmp.join("ander.bin");
        std::fs::write(&other, b"nieuw!!").unwrap();
        let dst_acd = server.join("content").join("cars").join("c").join("data.acd");
        place(&other, &dst_acd, false).unwrap();
        assert_eq!(std::fs::read(car.join("data.acd")).unwrap(), b"acd");

        // Omzetten: een gewone kopie met gelijke grootte en datum wordt een link; een eigen bestand niet.
        std::fs::copy(car.join("data.acd"), &dst_acd).unwrap();
        let rep = relink_server(&ac, &server);
        assert_eq!(rep.files, 2, "data.acd en surfaces.ini (fast_lane.ai is nu een eigen bestand)");
        assert_eq!(std::fs::read(&dst_acd).unwrap(), b"acd");
        assert!(!dst_acd.with_file_name("data.acd.acwrap_link_tmp").exists());
        assert_ne!(std::fs::read(&dst_ai).unwrap(), b"origineel");

        let _ = std::fs::remove_dir_all(&tmp);
    }
    use crate::server::{AiMode, EntrySlot, ServerFiles};

    /// Track met layout-specifieke AI-spline starten.
    /// Env: ACWRAP_E2E_DIR, ACWRAP_TRACK, ACWRAP_LAYOUT.
    #[test]
    #[ignore]
    fn e2e_layout() {
        let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let ac = PathBuf::from(crate::content::ac_content::default_ac_folder());
        let target = PathBuf::from(std::env::var("ACWRAP_E2E_DIR").expect("ACWRAP_E2E_DIR"));
        let track = std::env::var("ACWRAP_TRACK").unwrap_or_else(|_| "arrabassada".into());
        let layout = std::env::var("ACWRAP_LAYOUT").unwrap_or_else(|_| "layout_downhill".into());
        let _ = std::fs::remove_dir_all(&target);
        install_server_binaries(&template, &target).unwrap();
        let mut f = ServerFiles::new_default(&target, "Layout test", &track, &layout);
        for _ in 0..2 {
            f.entries.push(EntrySlot::new("ks_mazda_mx5_cup", "", AiMode::None));
            f.entries.push(EntrySlot::new("ks_mazda_mx5_cup", "", AiMode::Fixed));
        }
        f.settings.max_clients = 4;
        f.settings.tcp_port = 9652;
        f.settings.udp_port = 9652;
        f.settings.http_port = 8152;
        f.ai.enable_ai = true;
        if std::env::var("ACWRAP_RACE").is_ok() {
            crate::server::advanced::apply_ai_preset(&mut f, true);
            f.ai.enable_ai = true;
        }
        f.save().unwrap();
        let r = sync_content(&ac, &target, &track, &layout, &f.car_models(), false, false).unwrap();
        println!("copied {} warnings {:?} notes {:?}", r.copied, r.warnings, r.notes);
        println!("spline dir {} ok={}", f.ai_spline_dir().display(), f.has_ai_spline());

        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut p = crate::server::process::RunningServer::spawn(&target, &f.exe_path(), log.clone()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(15));
        let exited = p.poll();
        p.stop();
        for l in log.lock().unwrap().iter().filter(|l| !l.trim_start().starts_with("at ")) {
            println!("{l}");
        }
        assert!(exited.is_none(), "server stopte vroegtijdig: {exited:?}");
    }

    /// Kopie van de Mettet-map importeren, opslaan en starten.
    #[test]
    #[ignore]
    fn e2e_mettet_import() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let ac = PathBuf::from(crate::content::ac_content::default_ac_folder());
        let target = PathBuf::from(std::env::var("ACWRAP_E2E_DIR").expect("ACWRAP_E2E_DIR"));
        let _ = std::fs::remove_dir_all(&target);
        copy_tree(&root.join("Mettet server AI").join("cfg"), &target.join("cfg"), &|_| true, true).unwrap();
        install_server_binaries(&root, &target).unwrap();

        let mut f = ServerFiles::load(&target).unwrap();
        println!("fixes: {:?}", f.fixes);
        f.settings.tcp_port = 9651;
        f.settings.udp_port = 9651;
        f.settings.http_port = 8151;
        f.save().unwrap();
        let r = sync_content(&ac, &target, &f.settings.track, &f.settings.config_track, &f.car_models(), false, false).unwrap();
        println!("copied {} warnings {:?} notes {:?}", r.copied, r.warnings, r.notes);

        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut p = crate::server::process::RunningServer::spawn(&target, &f.exe_path(), log.clone()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(20));
        let exited = p.poll();
        p.stop();
        for l in log.lock().unwrap().iter().filter(|l| !l.contains("DBG")) {
            println!("{l}");
        }
        assert!(exited.is_none(), "server stopte vroegtijdig: {exited:?}");
    }

    /// Volledige flow met de echte exe. Draai met:
    /// `cargo test e2e -- --ignored --nocapture` (env ACWRAP_E2E_DIR = doelmap).
    #[test]
    #[ignore]
    fn e2e_create_and_start() {
        let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let ac = Path::new(&crate::content::ac_content::default_ac_folder()).to_path_buf();
        let target = PathBuf::from(std::env::var("ACWRAP_E2E_DIR").expect("ACWRAP_E2E_DIR"));
        let _ = std::fs::remove_dir_all(&target);

        install_server_binaries(&template, &target).unwrap();
        let mut f = ServerFiles::new_default(&target, "E2E test", "circuit_jules_tacheny_mettet", "");
        for _ in 0..2 {
            f.entries.push(EntrySlot::new("ks_mazda_mx5_cup", "", AiMode::None));
        }
        for _ in 0..4 {
            f.entries.push(EntrySlot::new("ks_mazda_mx5_cup", "", AiMode::Fixed));
        }
        f.settings.max_clients = 6;
        f.settings.tcp_port = 9650;
        f.settings.udp_port = 9650;
        f.settings.http_port = 8150;
        f.ai.enable_ai = true;
        f.save().unwrap();
        let r = sync_content(&ac, &target, &f.settings.track, "", &f.car_models(), false, false).unwrap();
        println!("copied {} warnings {:?}", r.copied, r.warnings);
        assert!(f.has_ai_spline());

        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut p = crate::server::process::RunningServer::spawn(&target, &f.exe_path(), log.clone()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(25));
        let exited = p.poll();
        p.stop();
        for l in log.lock().unwrap().iter() {
            println!("{l}");
        }
        assert!(exited.is_none(), "server stopte vroegtijdig: {exited:?}");
    }

    use crate::test_util::{files, snapshot, write, TempDir};

    #[test]
    fn folder_names() {
        assert_eq!(folder_name_for("  Mijn: server/1  "), "Mijn_ server_1");
        assert_eq!(folder_name_for("Ünï-cødé_ok"), "Ünï-cødé_ok");
        assert_eq!(folder_name_for("   "), "server");
        assert_eq!(folder_name_for(""), "server");
        // Alleen leestekens: underscores, niet "server".
        assert_eq!(folder_name_for("///"), "___");
    }

    #[test]
    fn install_binaries_from_template() {
        let t = TempDir::new("prov_bin");
        let tpl = t.join("template");
        let srv = t.join("server");
        write(&tpl.join("AssettoServer.exe"), "exe");
        write(&tpl.join("lib.DLL"), "dll");
        write(&tpl.join("readme.txt"), "no");
        write(&tpl.join("appsettings.json"), "no");
        write(&tpl.join("plugins/P/P.dll"), "p");
        write(&tpl.join("utils/tool.exe"), "u");
        write(&tpl.join("logs/old.log"), "no");
        write(&tpl.join("cfg/server_cfg.ini"), "no");
        assert_eq!(install_server_binaries(&tpl, &srv).unwrap(), 4);
        assert_eq!(files(&srv), vec!["AssettoServer.exe", "lib.DLL", "plugins/P/P.dll", "utils/tool.exe"]);
        // De exe is een hardlink: schrijven in de server-exe raakt de bron (daarom schrijft niemand erin).
        std::fs::write(srv.join("AssettoServer.exe"), "gedeeld").unwrap();
        assert_eq!(std::fs::read_to_string(tpl.join("AssettoServer.exe")).unwrap(), "gedeeld");
        std::fs::remove_file(tpl.join("AssettoServer.exe")).unwrap();
        write(&tpl.join("AssettoServer.exe"), "exe");
        let before = snapshot(&tpl);
        // Opnieuw: vervangt (update), zelfde aantal; bron onveranderd.
        assert_eq!(install_server_binaries(&tpl, &srv).unwrap(), 4);
        assert_eq!(std::fs::read_to_string(srv.join("AssettoServer.exe")).unwrap(), "exe");
        assert_eq!(snapshot(&tpl), before);

        // Een oude kopie met dezelfde grootte en datum wordt een hardlink; een afwijkende blijft staan.
        let old = t.join("old");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::copy(tpl.join("AssettoServer.exe"), old.join("AssettoServer.exe")).unwrap();
        let mtime = std::fs::metadata(tpl.join("AssettoServer.exe")).unwrap().modified().unwrap();
        std::fs::File::options().write(true).open(old.join("AssettoServer.exe")).unwrap().set_modified(mtime).unwrap();
        write(&old.join("lib.DLL"), "eigen");
        relink_binaries(&tpl, &old);
        std::fs::write(old.join("AssettoServer.exe"), "gelinkt").unwrap();
        assert_eq!(std::fs::read_to_string(tpl.join("AssettoServer.exe")).unwrap(), "gelinkt");
        assert_eq!(std::fs::read_to_string(old.join("lib.DLL")).unwrap(), "eigen");
        assert_eq!(std::fs::read_to_string(tpl.join("lib.DLL")).unwrap(), "dll");
        // Fouten.
        assert!(install_server_binaries(&srv.join("nope"), &t.join("x")).unwrap_err().contains("AssettoServer.exe"));
        assert_eq!(install_server_binaries(&tpl, &tpl).unwrap_err(), "Bronmap en servermap zijn dezelfde map");
        assert!(is_valid_template(&tpl) && !is_valid_template(&srv.join("plugins")));
    }

    /// Kleine AC-installatie: track `t` met layout `lay`, auto `c` (met data.acd) en `d` (zonder).
    fn fake_ac(root: &Path) {
        write(&root.join("system/data/surfaces.ini"), "[SURFACE_0]");
        let tr = root.join("content/tracks/t");
        write(&tr.join("ai/fast_lane.ai"), "base-spline");
        write(&tr.join("ai/fast_lane.aip"), "not a zip");
        write(&tr.join("data/surfaces.ini"), "s");
        write(&tr.join("t.kn5"), "kn5");
        write(&tr.join("sub/nested.kn5"), "nested");
        write(&tr.join("texture/a.ini"), "skip dir");
        write(&tr.join("skins/x.ini"), "skip dir");
        write(&tr.join("map.png"), "png");
        write(&tr.join("a.dds"), "dds");
        write(&tr.join("ui/ui_track.json"), r#"{"name":"T","country":"Belgium","geotags":["50.0","4.0"]}"#);
        write(&tr.join("ui/preview.png"), "png");
        write(&tr.join("lay/ai/fast_lane.ai"), "layout-spline-longer");
        write(&tr.join("lay/data/cameras.ini"), "c");
        write(&tr.join("lay/models_lay.ini"), "m");
        let c = root.join("content/cars/c");
        write(&c.join("data.acd"), "acd");
        write(&c.join("data2.acd"), "acd2");
        write(&c.join("collider.kn5"), "col");
        write(&c.join("c.kn5"), "body");
        write(&c.join("ui/ui_car.json"), "{}");
        write(&c.join("skins/red/livery.dds"), "x");
        write(&root.join("content/cars/d/collider.kn5"), "col");
    }

    #[test]
    fn sync_copies_the_right_files_and_never_touches_source() {
        let t = TempDir::new("prov_sync");
        let ac = t.join("ac");
        let srv = t.join("srv");
        fake_ac(&ac);
        let before = snapshot(&ac);
        let models: Vec<String> = ["c", "d", "zzz"].iter().map(|s| s.to_string()).collect();
        let r = sync_content(&ac, &srv, "t", "lay", &models, false, false).unwrap();
        assert_eq!(
            files(&srv),
            vec![
                "cfg/data_track_params.ini",
                "content/cars/c/collider.kn5",
                "content/cars/c/data.acd",
                "content/cars/c/data2.acd",
                "content/cars/d/collider.kn5",
                "content/tracks/t/ai/fast_lane.ai",
                "content/tracks/t/data/surfaces.ini",
                "content/tracks/t/lay/ai/fast_lane.ai",
                "content/tracks/t/lay/data/cameras.ini",
                "content/tracks/t/lay/models_lay.ini",
                "content/tracks/t/ui/ui_track.json",
                "system/data/surfaces.ini",
            ]
        );
        // Layout-spline staat ook in <track>/ai/ (daar zoekt AssettoServer 0.0.54).
        let base_ai = srv.join("content/tracks/t/ai/fast_lane.ai");
        assert_eq!(std::fs::read_to_string(&base_ai).unwrap(), "layout-spline-longer");
        // De basis-spline van de track wordt niet eerst gekopieerd en dan overschreven.
        assert_eq!(r.copied, 10);
        assert_eq!(r.linked, 0);
        assert_eq!(r.notes.len(), 2, "{:?}", r.notes);
        assert!(r.notes[0].starts_with("AI-spline van layout 'lay' gekopieerd"));
        assert!(r.notes[1].starts_with("Track params voor 't' toegevoegd uit de geotags"), "{}", r.notes[1]);
        assert_eq!(
            r.warnings,
            vec![
                "Auto 'd' heeft geen data.acd. Zet 'MissingCarChecksums negeren' aan of pak de auto in met CM.".to_string(),
                "Auto 'zzz' niet gevonden in de AC-installatie".to_string(),
            ]
        );
        let tp = crate::content::track_params::read_params(&srv, "t").unwrap();
        assert_eq!((tp.lat, tp.lon, tp.timezone.as_str()), (50.0, 4.0, "Europe/Brussels"));
        assert!(!crate::server::provision::layout_ai_mirror_stale(&srv.join("content/tracks/t"), "lay"));
        assert_eq!(snapshot(&ac), before, "de AC-installatie mag niet veranderen");

        // Tweede sync: alles is al bijgewerkt, ook de gespiegelde layout-spline.
        let r = sync_content(&ac, &srv, "t", "lay", &models, false, false).unwrap();
        assert_eq!(r.copied, 0);
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        assert_eq!(std::fs::read_to_string(&base_ai).unwrap(), "layout-spline-longer");

        // Met kn5: alleen de kn5 in de hoofdmap van de track.
        let r = sync_content(&ac, &srv, "t", "lay", &models, true, false).unwrap();
        assert_eq!(r.copied, 1);
        assert!(srv.join("content/tracks/t/t.kn5").is_file());
        assert!(!srv.join("content/tracks/t/sub/nested.kn5").exists());
        assert_eq!(snapshot(&ac), before);
    }

    #[test]
    fn sync_compares_size_and_time() {
        let t = TempDir::new("prov_size");
        let ac = t.join("ac");
        let srv = t.join("srv");
        fake_ac(&ac);
        sync_content(&ac, &srv, "t", "", &["c".into()], false, false).unwrap();
        // Zonder layout geen spiegeling: de basis-spline blijft die van de track.
        let base_ai = srv.join("content/tracks/t/ai/fast_lane.ai");
        assert_eq!(std::fs::read_to_string(&base_ai).unwrap(), "base-spline");
        // Niets veranderd: niets te doen.
        let r = sync_content(&ac, &srv, "t", "", &["c".into()], false, false).unwrap();
        assert_eq!(r.copied, 0);
        assert!(r.notes.is_empty());
        // Zelfde grootte, andere inhoud en wijzigingsdatum: bijgewerkt.
        let later = |p: &Path| {
            let f = std::fs::File::options().write(true).open(p).unwrap();
            f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120)).unwrap();
        };
        write(&ac.join("content/cars/c/data.acd"), "ACD");
        later(&ac.join("content/cars/c/data.acd"));
        // surfaces.ini van system/data ook als die al bestaat maar afwijkt.
        write(&ac.join("system/data/surfaces.ini"), "[SURFACE_0]\nchanged");
        let r = sync_content(&ac, &srv, "t", "", &["c".into()], false, false).unwrap();
        assert_eq!(r.copied, 2);
        assert_eq!(std::fs::read_to_string(srv.join("content/cars/c/data.acd")).unwrap(), "ACD");
        assert_eq!(std::fs::read_to_string(srv.join("system/data/surfaces.ini")).unwrap(), "[SURFACE_0]\nchanged");
        // De kopie krijgt de wijzigingsdatum van de bron: daarna weer niets te doen.
        assert_eq!(sync_content(&ac, &srv, "t", "", &["c".into()], false, false).unwrap().copied, 0);
        // Andere grootte ook.
        write(&ac.join("content/cars/c/data.acd"), "acd-new");
        assert_eq!(sync_content(&ac, &srv, "t", "", &["c".into()], false, false).unwrap().copied, 1);
    }

    #[test]
    fn sync_with_hardlinks_links_and_keeps_source_intact() {
        let t = TempDir::new("prov_link");
        let ac = t.join("ac");
        let srv = t.join("srv");
        fake_ac(&ac);
        let before = snapshot(&ac);
        let r = sync_content(&ac, &srv, "t", "lay", &["c".into()], false, true).unwrap();
        // Alles gelinkt; de layout-spiegel in <track>/ai/ is een eigen kopie en telt niet mee.
        assert_eq!(r.copied, 9);
        assert_eq!(r.linked, 9);
        assert_eq!(r.linked_bytes, before.iter().filter(|(k, _)| {
            [
                "system/data/surfaces.ini",
                // (de basis-spline wordt niet gesynchroniseerd: de layout-spline vervangt hem)
                "content/tracks/t/data/surfaces.ini",
                "content/tracks/t/ui/ui_track.json",
                "content/tracks/t/lay/ai/fast_lane.ai",
                "content/tracks/t/lay/data/cameras.ini",
                "content/tracks/t/lay/models_lay.ini",
                "content/cars/c/data.acd",
                "content/cars/c/data2.acd",
                "content/cars/c/collider.kn5",
            ]
            .contains(&k.as_str())
        }).map(|(_, v)| v.len() as u64).sum::<u64>());
        // Schrijven in de servermap via place(): de bron blijft gelijk.
        let other = t.join("other.bin");
        write(&other, "overwritten");
        place(&other, &srv.join("content/cars/c/data.acd"), false).unwrap();
        place(&other, &srv.join("content/tracks/t/lay/ai/fast_lane.ai"), false).unwrap();
        // Spiegelen van de layout-spline naar <track>/ai/ vervangt een link, niet de bron.
        sync_content(&ac, &srv, "t", "lay", &["c".into()], false, true).unwrap();
        assert_eq!(snapshot(&ac), before);
    }

    #[test]
    fn invalid_aip_handling() {
        let t = TempDir::new("prov_aip");
        let ac = t.join("ac");
        let srv = t.join("srv");
        fake_ac(&ac);
        // Ongeldige .aip uit de bron wordt niet gekopieerd; een geldige wel.
        write(&ac.join("content/tracks/t/lay/ai/fast_lane.aip"), "PK\x03\x04zip");
        // Al aanwezige ongeldige .aip in de servermap wordt uitgeschakeld.
        write(&srv.join("content/tracks/t/ai/fast_lane.aip"), "old junk");
        let r = sync_content(&ac, &srv, "t", "", &[], false, false).unwrap();
        let tr = srv.join("content/tracks/t");
        assert!(!tr.join("ai/fast_lane.aip").exists());
        assert!(tr.join("ai/fast_lane.aip.invalid").is_file());
        assert!(tr.join("lay/ai/fast_lane.aip").is_file());
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("geen geldig AIP-bestand"));
        assert!(is_valid_aip(&tr.join("lay/ai/fast_lane.aip")));
        assert!(!is_valid_aip(&tr.join("ai/fast_lane.aip.invalid")));
        assert!(!is_valid_aip(&tr.join("does_not_exist.aip")));
    }

    #[test]
    fn mirror_layout_ai_rules() {
        let t = TempDir::new("prov_mirror");
        let tr = t.path();
        assert_eq!(mirror_layout_ai(tr, "").unwrap(), None);
        assert_eq!(mirror_layout_ai(tr, "lay").unwrap(), None);
        assert!(!layout_ai_mirror_stale(tr, ""));
        assert!(!layout_ai_mirror_stale(tr, "lay"));
        // Alleen een ongeldige .aip in de layout: niets te spiegelen.
        write(&tr.join("lay/ai/fast_lane.aip"), "junk");
        assert!(layout_ai_mirror_stale(tr, "lay"));
        assert_eq!(mirror_layout_ai(tr, "lay").unwrap(), None);
        // Met .ai: kopiëren, oude splines in ai/ weg, andere bestanden blijven.
        write(&tr.join("lay/ai/fast_lane.ai"), "L");
        write(&tr.join("lay/ai/pit_lane.ai"), "pit");
        write(&tr.join("ai/fast_lane_old.ai"), "old");
        write(&tr.join("ai/pit_lane.ai"), "keep");
        assert!(mirror_layout_ai(tr, "lay").unwrap().is_some());
        assert_eq!(files(&tr.join("ai")), vec!["fast_lane.ai", "fast_lane.aip", "pit_lane.ai"]);
        assert_eq!(std::fs::read_to_string(tr.join("ai/pit_lane.ai")).unwrap(), "keep");
        assert!(!layout_ai_mirror_stale(tr, "lay"));
        assert_eq!(mirror_layout_ai(tr, "lay").unwrap(), None);
        // Vergelijking is op naam (hoofdletterongevoelig) en grootte.
        write(&tr.join("lay/ai/fast_lane.ai"), "LL");
        assert!(layout_ai_mirror_stale(tr, "lay"));
    }

    #[test]
    fn sync_errors_and_missing_track() {
        let t = TempDir::new("prov_err");
        assert!(sync_content(&t.join("noac"), &t.join("srv"), "t", "", &[], false, false).is_err());
        std::fs::create_dir_all(t.join("ac/content")).unwrap();
        let r = sync_content(&t.join("ac"), &t.join("srv"), "csp/1/../missing", "", &[], false, false).unwrap();
        assert_eq!(r.copied, 0);
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].starts_with("Track 'missing' niet gevonden"));
    }

    #[test]
    fn duplicate_skips_logs_and_content_but_keeps_ai_lines() {
        let t = crate::test_util::TempDir::new("dup_folder");
        let src = t.path().join("a");
        for (p, body) in [
            ("AssettoServer.exe", "exe"),
            ("cfg/server_cfg.ini", "[SERVER]"),
            ("cfg/cm_content/car_x.zip", "zip"),
            ("logs/log-1.txt", "log"),
            ("cache/x.bin", "c"),
            ("blacklist.txt", "1"),
            ("rubberband_learned/t/x.rbl", "l"),
            ("content/tracks/t/1.kn5", "kn5"),
            ("content/tracks/t/ai/fast_lane.ai", "ai"),
            ("content/tracks/t/ai/fast_lane_rb1.ai", "rb"),
            ("content/tracks/t/lay/ai/fast_lane.ai", "lay"),
            ("content/cars/c/data.acd", "acd"),
        ] {
            write(&src.join(p), body);
        }
        let dst = t.path().join("b");
        let n = duplicate_folder(&src, &dst, false).unwrap();
        assert_eq!(n, 7);
        for keep in ["AssettoServer.exe", "cfg/server_cfg.ini", "blacklist.txt", "rubberband_learned/t/x.rbl", "content/tracks/t/ai/fast_lane_rb1.ai", "content/tracks/t/lay/ai/fast_lane.ai"] {
            assert!(dst.join(keep).is_file(), "{keep}");
        }
        for gone in ["cfg/cm_content", "logs", "cache", "content/tracks/t/1.kn5", "content/cars/c/data.acd"] {
            assert!(!dst.join(gone).exists(), "{gone}");
        }
        // Met content: alles behalve logs, cache en zips.
        let dst2 = t.path().join("c");
        assert_eq!(duplicate_folder(&src, &dst2, true).unwrap(), 9);
        // Bestaande, niet-lege map of een map binnen de bron: weigeren.
        assert!(duplicate_folder(&src, &dst, false).is_err());
        assert!(duplicate_folder(&src, &src.join("sub"), false).is_err());
    }

    /// `DUP_SRC=<servermap> DUP_DST=<lege map> cargo test --release real_duplicate -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_duplicate() {
        let t0 = std::time::Instant::now();
        let n = duplicate_folder(Path::new(&std::env::var("DUP_SRC").unwrap()), Path::new(&std::env::var("DUP_DST").unwrap()), false).unwrap();
        println!("copied {n} files in {:.1} s", t0.elapsed().as_secs_f32());
    }
}
