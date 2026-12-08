//! Plugins van AssettoServer: aan/uit zetten (`EnablePlugins`), installeren vanuit de bronmap
//! en de plugin-configs bewaren.
//!
//! AssettoServer 0.0.54 leest plugin-configs als extra YAML-documenten onderaan extra_cfg.yml:
//! ```yaml
//! ---
//! !RubberbandConfiguration
//! Difficulty: Hard
//! ```
//! `ServerFiles` houdt die documenten apart (`plugin_docs`), zodat de bewerkingen op de
//! serverconfig ze niet raken. Een config van een uitgeschakelde plugin mag blijven staan.

use crate::server::ServerFiles;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};

/// Bekende plugins: map-/dll-naam, titel, uitleg, en of de wrapper er een eigen tab voor heeft.
pub struct PluginInfo {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// De plugin start niet zonder eigen config (die de wrapper niet invult).
    pub needs_config: bool,
    pub has_tab: bool,
}

pub const RUBBERBAND: &str = "RubberbandPlugin";

const KNOWN: &[PluginInfo] = &[
    PluginInfo {
        name: RUBBERBAND,
        title: "Rubberband AI",
        description: "AI past tempo aan op de spelers, met moeilijkheidsgraad en realistische verschillen tussen auto's.",
        needs_config: false,
        has_tab: true,
    },
    PluginInfo {
        name: "RandomWeatherPlugin",
        title: "Random Weather",
        description: "Wisselt het weer willekeurig.",
        needs_config: false,
        has_tab: false,
    },
    PluginInfo {
        name: "TimeDilationPlugin",
        title: "Time Dilation",
        description: "Laat de tijd sneller lopen afhankelijk van de zonnestand.",
        needs_config: false,
        has_tab: false,
    },
    PluginInfo {
        name: "VotingWeatherPlugin",
        title: "Voting Weather",
        description: "Spelers stemmen over het weer.",
        needs_config: false,
        has_tab: false,
    },
    PluginInfo {
        name: "AutoModerationPlugin",
        title: "Auto Moderation",
        description: "Kickt spelers die stilstaan, spookrijden of zonder licht rijden.",
        needs_config: false,
        has_tab: false,
    },
    PluginInfo {
        name: "LiveWeatherPlugin",
        title: "Live Weather",
        description: "Echt weer via OpenWeatherMap.",
        needs_config: true,
        has_tab: false,
    },
    PluginInfo {
        name: "DiscordAuditPlugin",
        title: "Discord Audit",
        description: "Stuurt kicks/bans naar een Discord-webhook.",
        needs_config: true,
        has_tab: false,
    },
    PluginInfo {
        name: "ReportPlugin",
        title: "Report",
        description: "Spelers kunnen anderen rapporteren (Discord-webhook).",
        needs_config: true,
        has_tab: false,
    },
    PluginInfo {
        name: "GeoIPPlugin",
        title: "GeoIP",
        description: "Land van spelers via een MaxMind-database.",
        needs_config: true,
        has_tab: false,
    },
    PluginInfo {
        name: "RaceChallengePlugin",
        title: "Race Challenge",
        description: "Uitdagen met lichtsignaal (Shutoko-stijl).",
        needs_config: false,
        has_tab: false,
    },
    PluginInfo {
        name: "WordFilterPlugin",
        title: "Word Filter",
        description: "Filtert scheldwoorden in de chat.",
        needs_config: true,
        has_tab: false,
    },
    PluginInfo {
        name: "SamplePlugin",
        title: "Sample",
        description: "Voorbeeldplugin, doet niets nuttigs.",
        needs_config: false,
        has_tab: false,
    },
];

pub fn info(name: &str) -> Option<&'static PluginInfo> {
    KNOWN.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

// ---------- extra_cfg.yml: hoofddocument en plugin-documenten ----------

fn is_doc_sep(line: &str) -> bool {
    line.trim_end() == "---"
}

/// Splitst extra_cfg.yml in de serverconfig en de plugin-documenten (vanaf de eerste `---`).
pub fn split_extra_cfg(text: &str) -> (String, String) {
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().collect();
    // Een `---` vóór de eerste inhoud hoort bij het hoofddocument.
    let first_content = lines
        .iter()
        .position(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#') && !is_doc_sep(l))
        .unwrap_or(0);
    match lines.iter().enumerate().position(|(i, l)| i > first_content && is_doc_sep(l)) {
        Some(i) => {
            let mut main = lines[..i].join("\n");
            main.push('\n');
            let mut docs = lines[i..].join("\n");
            docs.push('\n');
            (main, docs)
        }
        None => (text.to_string(), String::new()),
    }
}

pub fn join_extra_cfg(main: &str, docs: &str) -> String {
    if docs.trim().is_empty() {
        return main.to_string();
    }
    let mut s = main.trim_end().to_string();
    s.push('\n');
    if !docs.trim_start().starts_with("---") {
        s.push_str("---\n");
    }
    s.push_str(docs.trim_start_matches('\n'));
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Eén plugin-document na een `---`.
struct Doc {
    /// Commentaar- en lege regels tussen `---` en de tag.
    pre: Vec<String>,
    /// Tag zonder `!`; leeg bij een document zonder tag.
    tag: String,
    /// Inhoud na de tagregel, letterlijk (ook lege regels aan het eind).
    body: Vec<String>,
}

fn parse_docs(docs: &str) -> Vec<Doc> {
    let mut out: Vec<Doc> = Vec::new();
    // Zolang er nog geen tag of inhoud is, gaan regels naar `pre`.
    let mut in_pre = false;
    for line in docs.lines() {
        if is_doc_sep(line) {
            out.push(Doc { pre: Vec::new(), tag: String::new(), body: Vec::new() });
            in_pre = true;
            continue;
        }
        if out.is_empty() {
            out.push(Doc { pre: Vec::new(), tag: String::new(), body: Vec::new() });
            in_pre = true;
        }
        let cur = out.last_mut().unwrap();
        let t = line.trim();
        if in_pre {
            if t.starts_with('!') {
                cur.tag = t.trim_start_matches('!').to_string();
                in_pre = false;
                continue;
            }
            if t.is_empty() || t.starts_with('#') {
                cur.pre.push(line.to_string());
                continue;
            }
            // Document zonder tag: wat er stond hoort bij de inhoud.
            in_pre = false;
            cur.body.append(&mut cur.pre);
        }
        cur.body.push(line.to_string());
    }
    out
}

fn render_docs(docs: &[Doc]) -> String {
    let mut s = String::new();
    for d in docs {
        s.push_str("---\n");
        for l in &d.pre {
            s.push_str(l);
            s.push('\n');
        }
        if !d.tag.is_empty() {
            s.push('!');
            s.push_str(&d.tag);
            s.push('\n');
        }
        for l in &d.body {
            s.push_str(l);
            s.push('\n');
        }
    }
    s
}

/// Inhoud van het document met tag `tag` (bijv. `RubberbandConfiguration`).
pub fn get_doc(docs: &str, tag: &str) -> Option<String> {
    parse_docs(docs).into_iter().find(|d| d.tag == tag).map(|d| d.body.join("\n"))
}

/// Vervangt of voegt het document met `tag` toe; de rest blijft letterlijk staan.
pub fn set_doc(docs: &str, tag: &str, body: &str) -> String {
    let mut list = parse_docs(docs);
    let lines: Vec<String> = if body.is_empty() { Vec::new() } else { body.split('\n').map(str::to_string).collect() };
    match list.iter_mut().find(|d| d.tag == tag) {
        Some(d) => d.body = lines,
        None => list.push(Doc { pre: Vec::new(), tag: tag.to_string(), body: lines }),
    }
    render_docs(&list)
}
// ---------- EnablePlugins ----------

/// Leest `EnablePlugins: [A, B]` of de blokvorm met `- A` regels.
fn enabled_plugins(extra: &str) -> Vec<String> {
    let lines: Vec<&str> = extra.lines().collect();
    let Some(i) = lines.iter().position(|l| l.starts_with("EnablePlugins:")) else {
        return Vec::new();
    };
    let value = lines[i]["EnablePlugins:".len()..].trim();
    let value = value.split(" #").next().unwrap_or("").trim();
    if value.starts_with('[') {
        return value
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    lines[i + 1..]
        .iter()
        .take_while(|l| l.trim_start().starts_with('-') || l.trim().is_empty())
        .filter_map(|l| l.trim_start().strip_prefix('-'))
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Schrijft `EnablePlugins` altijd in de korte vorm en ruimt een eventuele blokvorm op.
pub fn set_enabled_plugins(extra: &str, list: &[String]) -> String {
    let value = format!("EnablePlugins: [{}]", list.join(", "));
    let mut lines: Vec<String> = extra.lines().map(str::to_string).collect();
    match lines.iter().position(|l| l.starts_with("EnablePlugins:")) {
        Some(i) => {
            lines[i] = value;
            while i + 1 < lines.len() && lines[i + 1].trim_start().starts_with('-') {
                lines.remove(i + 1);
            }
        }
        None => lines.push(value),
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

pub fn is_enabled(f: &ServerFiles, name: &str) -> bool {
    enabled_plugins(&f.extra_text).iter().any(|p| p.eq_ignore_ascii_case(name))
}

pub fn set_enabled(f: &mut ServerFiles, name: &str, on: bool) {
    let mut list = enabled_plugins(&f.extra_text);
    list.retain(|p| !p.eq_ignore_ascii_case(name));
    if on {
        list.push(name.to_string());
    }
    f.extra_text = set_enabled_plugins(&f.extra_text, &list);
}

// ---------- Installatie ----------

/// Plugins in `<map>/plugins/<Naam>/<Naam>.dll`.
fn available_in(folder: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(folder.join("plugins"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter(|n| folder.join("plugins").join(n).join(format!("{n}.dll")).is_file())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out
}

pub fn is_installed(server: &Path, name: &str) -> bool {
    server.join("plugins").join(name).join(format!("{name}.dll")).is_file()
}

/// Kopieert `<bron>/plugins/<naam>` naar de servermap. Geeft het aantal bestanden terug.
pub fn install(template: &Path, server: &Path, name: &str) -> Result<usize, String> {
    let src = template.join("plugins").join(name);
    if !src.join(format!("{name}.dll")).is_file() {
        return Err(format!("{name} staat niet in de bronmap ({}).", src.display()));
    }
    copy_dir(&src, &server.join("plugins").join(name))
}

fn copy_dir(src: &Path, dst: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("Kan {} niet maken: {e}", dst.display()))?;
    let mut n = 0;
    for e in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let target = dst.join(e.file_name());
        if p.is_dir() {
            n += copy_dir(&p, &target)?;
        } else {
            std::fs::copy(&p, &target).map_err(|e| format!("Kopiëren naar {} mislukt: {e}", target.display()))?;
            n += 1;
        }
    }
    Ok(n)
}

/// Ingeschakelde plugins die niet in de servermap staan (de server start dan niet).
pub fn missing(f: &ServerFiles) -> Vec<String> {
    enabled_plugins(&f.extra_text)
        .into_iter()
        .filter(|p| !is_installed(&f.folder, p))
        .collect()
}

/// Ingeschakelde plugins waarvan de dll in de servermap afwijkt van die in de bronmap.
/// Een oudere dll kent nieuwe config-keys niet en laat de server dan crashen.
pub fn outdated(f: &ServerFiles, template: &Path) -> Vec<String> {
    enabled_plugins(&f.extra_text)
        .into_iter()
        .filter(|p| is_installed(&f.folder, p) && is_installed(template, p))
        .filter(|p| {
            let dll = format!("{p}.dll");
            dll_differs(&f.folder.join("plugins").join(p).join(&dll), &template.join("plugins").join(p).join(&dll))
        })
        .collect()
}

/// Vergelijkt twee dll's op inhoud. Het resultaat wordt bewaard zolang grootte en wijzigingsdatum
/// van beide bestanden gelijk blijven (de validatie draait vaak; zo wordt niet steeds alles ingelezen).
fn dll_differs(a: &Path, b: &Path) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Stamp = Option<(u64, std::time::SystemTime)>;
    /// (dll server, dll bronmap) -> (stempel server, stempel bron, verschillen ze).
    type Cache = HashMap<(PathBuf, PathBuf), (Stamp, Stamp, bool)>;
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    let stamp = |p: &Path| -> Stamp { std::fs::metadata(p).ok().and_then(|m| Some((m.len(), m.modified().ok()?))) };
    let (sa, sb) = (stamp(a), stamp(b));
    let key = (a.to_path_buf(), b.to_path_buf());
    if let Ok(mut c) = CACHE.lock() {
        if let Some((ca, cb, res)) = c.get_or_insert_with(HashMap::new).get(&key) {
            if *ca == sa && *cb == sb && sa.is_some() && sb.is_some() {
                return *res;
            }
        }
    }
    let res = match (sa, sb) {
        (Some((la, _)), Some((lb, _))) if la != lb => true,
        (Some(_), Some(_)) => match (std::fs::read(a), std::fs::read(b)) {
            (Ok(x), Ok(y)) => x != y,
            _ => false,
        },
        _ => false,
    };
    if let Ok(mut c) = CACHE.lock() {
        c.get_or_insert_with(HashMap::new).insert(key, (sa, sb, res));
    }
    res
}

/// Ingeschakelde plugins die (opnieuw) uit de bronmap gekopieerd moeten worden.
pub fn needs_install(f: &ServerFiles, template: &Path) -> Vec<String> {
    let mut out: Vec<String> = missing(f).into_iter().filter(|p| is_installed(template, p)).collect();
    for p in outdated(f, template) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

// ---------- Tab Plugins ----------

/// Wat de tab terugmeldt aan de app.
#[derive(Default)]
pub struct TabResult {
    pub changed: bool,
    pub open_tab: Option<&'static str>,
    pub message: Option<(String, bool)>,
}

pub fn plugins_tab(ui: &mut egui::Ui, f: &mut ServerFiles, template: &Path) -> TabResult {
    let mut res = TabResult::default();
    ui.label(RichText::new("Zet plugins aan of uit. Ingeschakelde plugins staan in EnablePlugins in extra_cfg.yml en moeten in de map plugins/ van de server staan.").weak());
    ui.add_space(6.0);

    let mut names: Vec<String> = available_in(&f.folder);
    for n in available_in(template).into_iter().chain(enabled_plugins(&f.extra_text)) {
        if !names.iter().any(|m| m.eq_ignore_ascii_case(&n)) {
            names.push(n);
        }
    }
    // Plugins met een eigen tab bovenaan.
    names.sort_by_key(|n| (!info(n).map(|i| i.has_tab).unwrap_or(false), n.to_lowercase()));

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let p = crate::theme::palette();
        for name in &names {
            let meta = info(name);
            let mut on = is_enabled(f, name);
            let installed = is_installed(&f.folder, name);
            let in_template = is_installed(template, name);
            crate::theme::card(ui, "", |ui| {
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, "").on_hover_text("Aan/uit (EnablePlugins)").changed() {
                        if on && !installed {
                            match install(template, &f.folder, name) {
                                Ok(n) => res.message = Some((format!("{name} geïnstalleerd ({n} bestanden)"), true)),
                                Err(e) => res.message = Some((e, false)),
                            }
                        }
                        set_enabled(f, name, on);
                        res.changed = true;
                    }
                    let right_w = 330.0;
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - right_w).max(220.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(meta.map(|m| m.title).unwrap_or(name)).font(crate::theme::semibold(15.0)));
                            if on {
                                crate::theme::badge(ui, "aan", p.success);
                            }
                        });
                        let mut d = meta.map(|m| m.description.to_string()).unwrap_or_else(|| name.clone());
                        if meta.map(|m| m.needs_config).unwrap_or(false) {
                            d.push_str(" Vereist een eigen config in extra_cfg.yml.");
                        }
                        ui.add(egui::Label::new(RichText::new(d).color(p.muted_fg)).wrap(true));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if meta.map(|m| m.has_tab).unwrap_or(false) && ui.add(crate::theme::outline_button("Instellingen →")).clicked() {
                            res.open_tab = Some(meta.unwrap().name);
                        }
                        if in_template && ui.add(crate::theme::outline_button(if installed { "Bijwerken" } else { "Installeren" })).clicked() {
                            match install(template, &f.folder, name) {
                                Ok(n) => res.message = Some((format!("{name} gekopieerd ({n} bestanden)"), true)),
                                Err(e) => res.message = Some((e, false)),
                            }
                        }
                        if installed {
                            crate::theme::badge(ui, "geïnstalleerd", p.success);
                        } else if in_template {
                            crate::theme::badge(ui, "nog niet in servermap", p.warning);
                        } else {
                            crate::theme::badge(ui, "niet gevonden", p.destructive);
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }
        if names.is_empty() {
            ui.label("Geen plugins gevonden in de servermap of de bronmap.");
        }
        ui.add_space(8.0);
        ui.label(RichText::new(format!("Bronmap voor plugins: {}", PathBuf::from(template).join("plugins").display())).weak());
    });
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTRA: &str = "# c\nEnableAi: true\nEnablePlugins: []\nAiParams:\n  MaxSpeedKph: 80\n";

    #[test]
    fn split_and_join_roundtrip() {
        let full = format!("{EXTRA}---\n!RubberbandConfiguration\nDifficulty: Hard\n");
        let (main, docs) = split_extra_cfg(&full);
        assert_eq!(main, EXTRA);
        assert!(docs.starts_with("---\n!RubberbandConfiguration"));
        assert_eq!(join_extra_cfg(&main, &docs), full);
        let (m2, d2) = split_extra_cfg(EXTRA);
        assert_eq!(m2, EXTRA);
        assert!(d2.is_empty());
    }

    #[test]
    fn docs_get_set() {
        let docs = "---\n!SampleConfiguration\nHello: World\n";
        assert_eq!(get_doc(docs, "SampleConfiguration").as_deref(), Some("Hello: World"));
        let d = set_doc(docs, "RubberbandConfiguration", "Difficulty: Easy");
        assert_eq!(get_doc(&d, "RubberbandConfiguration").as_deref(), Some("Difficulty: Easy"));
        assert_eq!(get_doc(&d, "SampleConfiguration").as_deref(), Some("Hello: World"));
        let d = set_doc(&d, "RubberbandConfiguration", "Difficulty: Hard");
        assert_eq!(get_doc(&d, "RubberbandConfiguration").as_deref(), Some("Difficulty: Hard"));
        assert_eq!(d.matches("!RubberbandConfiguration").count(), 1);
    }

    #[test]
    fn enable_plugins_flow_and_block() {
        assert!(enabled_plugins(EXTRA).is_empty());
        let t = set_enabled_plugins(EXTRA, &["A".into(), "B".into()]);
        assert_eq!(enabled_plugins(&t), vec!["A", "B"]);
        let block = "EnablePlugins:\n- X\n- Y\nAiParams:\n  a: 1\n";
        assert_eq!(enabled_plugins(block), vec!["X", "Y"]);
        let t = set_enabled_plugins(block, &["X".into()]);
        assert_eq!(t, "EnablePlugins: [X]\nAiParams:\n  a: 1\n");
    }

    use crate::test_util::{write, TempDir};

    #[test]
    fn split_edge_cases() {
        // Een `---` vóór de eerste inhoud hoort bij het hoofddocument.
        let t = "\u{feff}# kop\n---\nEnableAi: true\n---\n!X\nA: 1";
        let (main, docs) = split_extra_cfg(t);
        assert_eq!(main, "# kop\n---\nEnableAi: true\n");
        assert_eq!(docs, "---\n!X\nA: 1\n");
        // `--- ` met spatie erachter telt ook als scheiding.
        let (_, docs) = split_extra_cfg("A: 1\n--- \n!Y\n");
        assert_eq!(docs, "--- \n!Y\n");
        // Join voegt `---` toe als die ontbreekt en houdt een lege docs-string weg.
        assert_eq!(join_extra_cfg("A: 1\n\n\n", "!X\nB: 2"), "A: 1\n---\n!X\nB: 2\n");
        assert_eq!(join_extra_cfg("A: 1", "  \n"), "A: 1");
    }

    #[test]
    fn set_doc_rewrites_layout_of_other_docs() {
        let docs = "---\n# uitleg\n!A\nx: 1\n\n\n---\nuntagged: 1\n---\n\n# over B\n!B\ny: 2\n";
        assert_eq!(get_doc(docs, "A").as_deref(), Some("x: 1\n\n"));
        assert_eq!(get_doc(docs, "C"), None);
        // Een ander document aanpassen laat de rest letterlijk staan: commentaar boven de tag,
        // lege regels tussen documenten en documenten zonder tag.
        let out = set_doc(docs, "B", "y: 3");
        assert_eq!(out, docs.replace("y: 2", "y: 3"));
        assert_eq!(set_doc(docs, "A", "x: 1\n\n"), docs);
        assert_eq!(set_doc("", "N", "k: v"), "---\n!N\nk: v\n");
        assert_eq!(set_doc(docs, "N", "k: v"), format!("{docs}---\n!N\nk: v\n"));
    }

    #[test]
    fn enabled_plugins_variants() {
        assert_eq!(enabled_plugins("EnablePlugins: [\"A\", 'B', ] # commentaar\n"), vec!["A", "B"]);
        assert_eq!(enabled_plugins("EnablePlugins:\n  - A\n\n  - 'B'\nNext: 1\n- C\n"), vec!["A", "B"]);
        // Alleen op niveau 0.
        assert!(enabled_plugins("Sub:\n  EnablePlugins: [A]\n").is_empty());
        assert_eq!(set_enabled_plugins("A: 1", &[]), "A: 1\nEnablePlugins: []\n");
        assert_eq!(info("rubberbandplugin").map(|p| p.title), Some("Rubberband AI"));
        assert!(info("Unknown").is_none());
    }

    #[test]
    fn set_enabled_toggles_case_insensitive() {
        let t = TempDir::new("plug_toggle");
        let mut f = ServerFiles::new_default(t.path(), "n", "t", "");
        set_enabled(&mut f, "A", true);
        set_enabled(&mut f, "B", true);
        assert!(is_enabled(&f, "a"));
        set_enabled(&mut f, "a", true);
        assert_eq!(enabled_plugins(&f.extra_text), vec!["B", "a"]);
        set_enabled(&mut f, "B", false);
        assert_eq!(enabled_plugins(&f.extra_text), vec!["a"]);
    }

    #[test]
    fn install_missing_outdated() {
        let t = TempDir::new("plug_inst");
        let template = t.join("template");
        let server = t.join("server");
        write(&template.join("plugins/P/P.dll"), "v2");
        write(&template.join("plugins/P/sub/extra.txt"), "x");
        write(&template.join("plugins/NoDll/readme.txt"), "x");
        write(&template.join("plugins/Q/Q.dll"), "q");
        assert_eq!(available_in(&template), vec!["P", "Q"]);
        let mut f = ServerFiles::new_default(&server, "n", "t", "");
        f.extra_text = set_enabled_plugins(&f.extra_text, &["P".into(), "Gone".into()]);
        assert_eq!(missing(&f), vec!["P", "Gone"]);
        assert!(outdated(&f, &template).is_empty());
        // Alleen wat in de bronmap staat kan geïnstalleerd worden.
        assert_eq!(needs_install(&f, &template), vec!["P"]);
        assert_eq!(install(&template, &server, "P").unwrap(), 2);
        assert!(install(&template, &server, "Gone").is_err());
        assert!(is_installed(&server, "P"));
        assert_eq!(std::fs::read_to_string(server.join("plugins/P/sub/extra.txt")).unwrap(), "x");
        assert_eq!(missing(&f), vec!["Gone"]);
        assert!(needs_install(&f, &template).is_empty());
        // Andere dll in de servermap: verouderd en opnieuw installeren.
        write(&server.join("plugins/P/P.dll"), "v1-old");
        assert_eq!(outdated(&f, &template), vec!["P"]);
        assert_eq!(needs_install(&f, &template), vec!["P"]);
        // Zelfde grootte, andere inhoud: ook verouderd.
        write(&server.join("plugins/P/P.dll"), "v3");
        assert_eq!(outdated(&f, &template), vec!["P"]);
        install(&template, &server, "P").unwrap();
        assert!(outdated(&f, &template).is_empty());
    }
}
