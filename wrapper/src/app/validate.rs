//! Controle van een server vóór het starten: fouten, waarschuwingen en snelle oplossingen.

use crate::content::ac_content::{AcContent, SplineStatus};
use crate::app::WrapperApp;
use crate::server::provision;
use crate::server::{track_folder_name, AiMode, ServerFiles};
use std::path::{Path, PathBuf};

#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Level {
    Error,
    Warning,
}

#[derive(Clone)]
pub(crate) struct Issue {
    pub(crate) level: Level,
    pub(crate) msg: String,
    pub(crate) fix: Option<Fix>,
}

/// Snelle oplossing die naast een melding als knop verschijnt.
#[derive(Clone, Copy)]
pub(crate) enum Fix {
    Sync,
    IgnoreCarChecksums,
    MaxClientsToSlots,
    EditTrackParams,
    InstallPlugins,
    TurnOnAi,
}

impl Fix {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Fix::InstallPlugins => t!("val.fix.install_plugins"),
            Fix::Sync => t!("val.fix.sync"),
            Fix::IgnoreCarChecksums => t!("val.fix.ignore_checksums"),
            Fix::MaxClientsToSlots => t!("val.fix.max_clients"),
            Fix::EditTrackParams => t!("val.fix.edit_params"),
            Fix::TurnOnAi => t!("val.fix.turn_on_ai"),
        }
    }

    /// Vaste, niet-vertaalde naam (de oude NL-tekst) voor demo-markeringen.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Fix::InstallPlugins => "Plugins installeren",
            Fix::Sync => "Content synchroniseren",
            Fix::IgnoreCarChecksums => "Checksums negeren",
            Fix::MaxClientsToSlots => "MAX_CLIENTS = aantal slots",
            Fix::EditTrackParams => "Params invullen",
            Fix::TurnOnAi => "AI aanzetten",
        }
    }
}

/// Andere server in de lijst, voor de poortcontrole in `validate_server`.
struct OtherServer<'a> {
    name: &'a str,
    settings: &'a crate::server::ServerSettings,
    running: bool,
}

/// Validatie van één server (zonder UI-state). `folder` is de map uit de serverlijst.
fn validate_server(
    f: &ServerFiles,
    folder: &Path,
    dirty: bool,
    others: &[OtherServer],
    template: &Path,
    ac_folder: &str,
    ac: &AcContent,
) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut fixable: Vec<Issue> = Vec::new();
    let mut e = |msg: String| issues.push(Issue { level: Level::Error, msg, fix: None });
    let template_ok = provision::is_valid_template(template);

    if !f.exe_path().is_file() && !template_ok {
        e(t!("val.exe_missing_no_template").into());
    }
    if f.settings.track.is_empty() {
        e(t!("val.no_track").into());
    }
    if crate::server::strip_server_details_id(&f.settings.name).is_some() {
        e(t!("val.name_details_id").into());
    } else if crate::server::assetto_reads_details_id(&f.settings.name) {
        let tail = &f.settings.name[f.settings.name.rfind("x:").unwrap_or(0)..];
        e(t!("val.name_reads_as_id", tail = tail));
    }
    if f.settings.admin_password.trim().is_empty() {
        e(t!("val.admin_pw_empty").into());
    }
    if f.entries.is_empty() {
        e(t!("val.entry_list_empty").into());
    }
    if f.entries.len() as u32 > f.settings.max_clients {
        fixable.push(Issue {
            level: Level::Error,
            msg: t!("val.slots_over_max_clients", slots = f.entries.len(), max = f.settings.max_clients),
            fix: Some(Fix::MaxClientsToSlots),
        });
    }
    if f.entries.iter().any(|s| s.model.is_empty()) {
        e(t!("val.slots_without_model").into());
    }
    let missing_plugins = crate::server::plugins::missing(f);
    if !missing_plugins.is_empty() {
        let all_in_template = missing_plugins.iter().all(|p| crate::server::plugins::is_installed(template, p));
        let msg = t!("val.plugins_missing", plugins = missing_plugins.join(", "));
        if all_in_template {
            fixable.push(Issue { level: Level::Error, msg, fix: Some(Fix::InstallPlugins) });
        } else {
            e(t!("val.plugins_missing_not_in_template", msg = msg));
        }
    }
    let outdated_plugins = crate::server::plugins::outdated(f, template);
    if !outdated_plugins.is_empty() {
        fixable.push(Issue {
            level: Level::Error,
            msg: t!("val.plugins_outdated", plugins = outdated_plugins.join(", ")),
            fix: Some(Fix::InstallPlugins),
        });
    }
    if let Ok(ac_root) = PathBuf::from(ac_folder).canonicalize() {
        if folder.canonicalize().map(|p| p == ac_root).unwrap_or(false) {
            e(t!("val.folder_is_ac_root").into());
        }
    }
    // Rubberband AI zonder AI of zonder AI-plekken: de server start, maar de baan blijft leeg.
    let ai_slots = f.entries.iter().filter(|s| s.ai != AiMode::None).count();
    let rubberband_empty = crate::server::plugins::is_enabled(f, crate::server::plugins::RUBBERBAND) && (!f.ai.enable_ai || ai_slots == 0);
    if rubberband_empty {
        fixable.push(Issue { level: Level::Error, msg: t!("val.rubberband_no_ai").into(), fix: Some(Fix::TurnOnAi) });
    }
    if f.ai.enable_ai && !f.settings.track.is_empty() && (!f.has_ai_spline() || f.ai_spline_stale()) {
        let layout_has = ac
            .card(track_folder_name(&f.settings.track), &f.settings.config_track)
            .map(|c| c.spline == SplineStatus::Ok)
            .unwrap_or(false);
        if layout_has {
            fixable.push(Issue {
                level: Level::Error,
                msg: t!("val.spline_not_synced", dir = f.ai_spline_dir().display()),
                fix: Some(Fix::Sync),
            });
        } else {
            e(t!("val.ai_no_spline").into());
        }
    }
    if !f.settings.track.is_empty()
        && !f.ai.ignore_missing_track_params
        && !crate::content::track_params::has_params(&f.folder, &f.settings.track)
    {
        let card = ac.card(track_folder_name(&f.settings.track), &f.settings.config_track);
        let can_suggest = card
            .map(|c| c.params != crate::content::track_params::ParamsSource::None)
            .unwrap_or(false);
        let name = track_folder_name(&f.settings.track);
        fixable.push(if can_suggest {
            Issue {
                level: Level::Error,
                msg: t!("val.params_missing", name = name),
                fix: Some(Fix::Sync),
            }
        } else {
            Issue {
                level: Level::Error,
                msg: t!("val.params_unknown", name = name),
                fix: Some(Fix::EditTrackParams),
            }
        });
    }
    let aip = f.ai_spline_dir().join("fast_lane.aip");
    if f.ai.enable_ai && aip.is_file() && !provision::is_valid_aip(&aip) {
        e(t!("val.aip_invalid", path = aip.display()));
    }
    if !f.ai.ignore_missing_car_checksums {
        let mut unpacked = Vec::new();
        let mut not_synced = Vec::new();
        for m in f.car_models() {
            let acd = f.folder.join("content").join("cars").join(&m).join("data.acd");
            if acd.is_file() {
                continue;
            }
            if ac.car_dir(&m).join("data.acd").is_file() {
                not_synced.push(m);
            } else {
                unpacked.push(m);
            }
        }
        if !unpacked.is_empty() {
            fixable.push(Issue {
                level: Level::Error,
                msg: t!("val.acd_unpacked", cars = unpacked.join(", ")),
                fix: Some(Fix::IgnoreCarChecksums),
            });
        }
        if !not_synced.is_empty() {
            fixable.push(Issue {
                level: Level::Error,
                msg: t!("val.acd_not_synced", cars = not_synced.join(", ")),
                fix: Some(Fix::Sync),
            });
        }
    }

    issues.append(&mut fixable);
    let mut w = |msg: String| issues.push(Issue { level: Level::Warning, msg, fix: None });
    if dirty {
        for fix in &f.fixes {
            w(t!("val.load_fix", fix = fix));
        }
    }
    if !f.exe_path().is_file() && template_ok {
        w(t!("val.exe_missing_template").into());
    }
    if !f.settings.track.is_empty() && !f.track_content_dir().is_dir() && !f.ai.enable_ai {
        w(t!("val.track_content_missing").into());
    }
    if f.ai.enable_ai && ai_slots == 0 && !rubberband_empty {
        w(t!("val.ai_no_slots").into());
    }
    if !f.ai.enable_ai && ai_slots > 0 {
        w(t!("val.ai_slots_but_disabled", n = ai_slots));
    }
    if f.ai.enable_ai && f.entries.iter().any(|s| s.ai == AiMode::Auto) && f.ai.max_player_count == 0 {
        w(t!("val.ai_auto_no_max_players").into());
    }
    if f.ai.enable_ai && f.ai.min_ai_safety_distance < 12.0 {
        w(t!("val.ai_safety_distance").into());
    }
    // Minder AI-plekken dan één speler wil: bij meer spelers blijft de AI bij één speler hangen.
    if f.ai.enable_ai && ai_slots > 0 && (ai_slots as u32) < f.ai.ai_per_player_target_count {
        w(t!("val.ai_few_slots", slots = ai_slots, per = f.ai.ai_per_player_target_count));
    }
    if f.ai.enable_ai && f.ai.traffic_density > 1.0 {
        w(t!("val.ai_density_high", d = f.ai.traffic_density));
    }
    if f.settings.locked_entry_list && f.settings.pickup_mode {
        w(t!("val.locked_pickup").into());
    }
    if let Some(pits) = ac
        .card(track_folder_name(&f.settings.track), &f.settings.config_track)
        .and_then(|c| c.pitboxes)
    {
        if f.entries.len() as u32 > pits {
            w(t!("val.too_many_slots_for_pits", slots = f.entries.len(), pits = pits));
        }
    }

    for other in others {
        let a = &f.settings;
        let b = other.settings;
        let clash = a.tcp_port == b.tcp_port || a.udp_port == b.udp_port || a.http_port == b.http_port;
        if clash {
            let msg = t!("val.port_clash", name = other.name);
            if other.running {
                issues.push(Issue {
                    level: Level::Error,
                    msg: t!("val.port_clash_running", msg = msg),
                    fix: None,
                });
            } else {
                issues.push(Issue { level: Level::Warning, msg, fix: None });
            }
        }
    }
    issues
}

impl WrapperApp {
    pub(crate) fn validate(&self, i: usize) -> Vec<Issue> {
        let slot = &self.servers[i];
        let Some(f) = &slot.files else {
            return Vec::new();
        };
        let others: Vec<OtherServer> = self
            .servers
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .filter_map(|(_, o)| {
                o.files.as_ref().map(|of| OtherServer {
                    name: &o.name,
                    settings: &of.settings,
                    running: o.process.is_some(),
                })
            })
            .collect();
        validate_server(f, &slot.folder, slot.dirty, &others, &self.template(), &self.settings.ac_folder, &self.ac)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::ac_content::TrackCard;
    use crate::server::EntrySlot;
    use crate::test_util::{write, TempDir as Tmp};
    use crate::content::track_params::ParamsSource;

    fn card(track: &str, layout: &str, spline: SplineStatus, params: ParamsSource, pitboxes: Option<u32>) -> TrackCard {
        TrackCard {
            track: track.into(),
            layout: layout.into(),
            title: track.into(),
            preview: None,
            spline,
            params,
            pitboxes,
            country: None,
            coords: None,
        }
    }

    /// Een server zonder enige melding: exe, track-content, track params, data.acd aanwezig.
    struct Fx {
        _tmp: Tmp,
        folder: PathBuf,
        template: PathBuf,
        ac_root: PathBuf,
        ac: AcContent,
        f: ServerFiles,
    }

    fn healthy() -> Fx {
        let tmp = Tmp::new("val");
        let folder = tmp.0.join("srv");
        let template = tmp.0.join("template");
        let ac_root = tmp.0.join("ac");
        std::fs::create_dir_all(ac_root.join("content").join("cars")).unwrap();
        write(&folder.join("AssettoServer.exe"), b"exe");
        std::fs::create_dir_all(folder.join("content").join("tracks").join("t")).unwrap();
        write(&folder.join("content/cars/car/data.acd"), b"acd");
        crate::content::track_params::write_params(
            &folder,
            "t",
            &crate::content::track_params::TrackParams { name: "T".into(), lat: 1.0, lon: 2.0, timezone: "UTC".into() },
        )
        .unwrap();
        let mut f = ServerFiles::new_default(&folder, "Test", "t", "");
        // Eén AI per speler, zodat de waarschuwing over te weinig AI-plekken alleen in zijn eigen test opduikt.
        f.ai.ai_per_player_target_count = 1;
        f.entries.push(EntrySlot::new("car", "", AiMode::None));
        let mut ac = AcContent::default();
        ac.root = ac_root.clone();
        Fx { _tmp: tmp, folder, template, ac_root, ac, f }
    }

    fn run(fx: &Fx) -> Vec<Issue> {
        validate_server(&fx.f, &fx.folder, false, &[], &fx.template, &fx.ac_root.to_string_lossy(), &fx.ac)
    }

    fn msgs(list: &[Issue]) -> Vec<String> {
        list.iter()
            .map(|i| format!("{}{}", if i.level == Level::Error { "E: " } else { "W: " }, i.msg))
            .collect()
    }

    fn only(list: &[Issue]) -> &Issue {
        assert_eq!(list.len(), 1, "{:?}", msgs(list));
        &list[0]
    }

    #[test]
    fn validate_healthy_server_has_no_issues() {
        let fx = healthy();
        assert!(run(&fx).is_empty(), "{:?}", msgs(&run(&fx)));
        // Defaults die de rest van de tests aannemen.
        assert!(!fx.f.ai.enable_ai);
        assert_eq!(fx.f.settings.max_clients, 24);
    }

    #[test]
    fn validate_missing_exe_depends_on_template() {
        let fx = healthy();
        std::fs::remove_file(fx.folder.join("AssettoServer.exe")).unwrap();
        let list = run(&fx);
        let i = only(&list);
        assert!(i.level == Level::Error && i.msg.starts_with("AssettoServer.exe ontbreekt in de servermap"), "{}", i.msg);
        assert!(i.fix.is_none());

        write(&fx.template.join("AssettoServer.exe"), b"exe");
        let list = run(&fx);
        let i = only(&list);
        assert!(i.level == Level::Warning && i.msg.starts_with("AssettoServer.exe ontbreekt nog"), "{}", i.msg);
    }

    #[test]
    fn validate_basic_errors() {
        let mut fx = healthy();
        fx.f.settings.track.clear();
        assert_eq!(msgs(&run(&fx)), vec!["E: Geen track gekozen."]);

        let mut fx = healthy();
        fx.f.settings.name = "Mijn server x:abc123".into();
        assert!(only(&run(&fx)).msg.contains("server-details-ID"));
        // Geen los ID, maar AssettoServer leest het einde toch als ID: wel blokkeren, niet automatisch weghalen.
        fx.f.settings.name = "Max:power".into();
        let list = run(&fx);
        assert!(only(&list).msg.starts_with("De servernaam eindigt op 'x:power'"), "{}", list[0].msg);
        fx.f.settings.name = "Track x: y".into();
        assert!(run(&fx).is_empty());

        let mut fx = healthy();
        fx.f.settings.admin_password = "  ".into();
        assert!(only(&run(&fx)).msg.starts_with("Admin-wachtwoord is leeg"));

        let mut fx = healthy();
        fx.f.entries.clear();
        assert_eq!(msgs(&run(&fx)), vec!["E: De entry list is leeg. Voeg minimaal één slot toe."]);

        let mut fx = healthy();
        fx.f.entries.push(EntrySlot::new("", "", AiMode::None));
        assert_eq!(msgs(&run(&fx)), vec!["E: Er zijn slots zonder automodel."]);
    }

    #[test]
    fn validate_max_clients_is_fixable_and_listed_after_plain_errors() {
        let mut fx = healthy();
        fx.f.settings.max_clients = 1;
        fx.f.entries.push(EntrySlot::new("car", "", AiMode::None));
        fx.f.settings.track.clear();
        let list = run(&fx);
        assert_eq!(
            msgs(&list),
            vec!["E: Geen track gekozen.", "E: Entry list heeft 2 slots maar MAX_CLIENTS is 1."]
        );
        assert!(matches!(list[1].fix, Some(Fix::MaxClientsToSlots)));
    }

    #[test]
    fn validate_plugins_missing_and_outdated() {
        let mut fx = healthy();
        fx.f.extra_text = crate::server::plugins::set_enabled_plugins(&fx.f.extra_text, &["FooPlugin".into()]);
        // Niet in de server en niet in de bronmap: gewone fout.
        let list = run(&fx);
        let i = only(&list);
        assert!(i.fix.is_none());
        assert!(i.msg.contains("FooPlugin") && i.msg.ends_with("zet ze uit op de tab Plugins."), "{}", i.msg);

        // Wel in de bronmap: installeren als oplossing.
        write(&fx.template.join("plugins/FooPlugin/FooPlugin.dll"), b"new dll");
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::InstallPlugins)));
        assert!(i.msg.starts_with("Ingeschakelde plugin(s) FooPlugin staan niet in plugins/"), "{}", i.msg);

        // Geïnstalleerd maar andere dll: verouderd.
        write(&fx.folder.join("plugins/FooPlugin/FooPlugin.dll"), b"old");
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::InstallPlugins)));
        assert!(i.msg.contains("oudere versie"), "{}", i.msg);

        // Gelijke dll: niets.
        write(&fx.folder.join("plugins/FooPlugin/FooPlugin.dll"), b"new dll");
        assert!(run(&fx).is_empty());
    }

    #[test]
    fn validate_server_folder_equal_to_ac_folder() {
        let fx = healthy();
        let list = validate_server(&fx.f, &fx.folder, false, &[], &fx.template, &fx.folder.to_string_lossy(), &fx.ac);
        assert!(only(&list).msg.starts_with("De servermap is de AC-hoofdmap"));
    }

    #[test]
    fn validate_ai_spline_rules() {
        let mut fx = healthy();
        fx.f.ai.enable_ai = true;
        fx.f.entries[0].ai = AiMode::Fixed;
        // Geen spline in de server en de AC-tegel kent er ook geen.
        assert_eq!(
            msgs(&run(&fx)),
            vec![crate::theme::iconize("E: AI staat aan, maar deze track/layout heeft geen fast_lane.ai(p). Kies een layout met 'AI ✔' of zet AI uit.")]
        );
        // De layout heeft wel een spline in AC: synchroniseren lost het op.
        fx.ac.cards.push(card("T", "", SplineStatus::Ok, ParamsSource::None, None));
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::Sync)));
        assert!(i.msg.starts_with("De AI-spline van deze layout staat nog niet in"), "{}", i.msg);
        // Spline aanwezig: geen melding.
        write(&fx.folder.join("content/tracks/t/ai/fast_lane.ai"), b"spline");
        assert!(run(&fx).is_empty(), "{:?}", msgs(&run(&fx)));
        // Kapotte .aip naast de .ai: fout.
        write(&fx.folder.join("content/tracks/t/ai/fast_lane.aip"), b"XX");
        assert!(only(&run(&fx)).msg.contains("geen geldig AIP-bestand"));
        write(&fx.folder.join("content/tracks/t/ai/fast_lane.aip"), b"PK..");
        assert!(run(&fx).is_empty());
    }

    #[test]
    fn validate_stale_layout_spline() {
        let mut fx = healthy();
        fx.f.settings.config_track = "lay".into();
        fx.f.ai.enable_ai = true;
        fx.f.entries[0].ai = AiMode::Fixed;
        write(&fx.folder.join("content/tracks/t/ai/fast_lane.ai"), b"base");
        write(&fx.folder.join("content/tracks/t/lay/ai/fast_lane.ai"), b"layout spline");
        fx.ac.cards.push(card("t", "LAY", SplineStatus::Ok, ParamsSource::None, None));
        let list = run(&fx);
        assert!(matches!(only(&list).fix, Some(Fix::Sync)));
    }

    #[test]
    fn validate_track_params() {
        let mut fx = healthy();
        std::fs::remove_file(crate::content::track_params::params_path(&fx.folder)).unwrap();
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::EditTrackParams)));
        assert_eq!(i.msg, "'t' heeft geen geotags en geen bekend land in ui_track.json; track params moet je zelf invullen.");

        fx.ac.cards.push(card("t", "", SplineStatus::Missing, ParamsSource::Country, None));
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::Sync)));
        assert!(i.msg.contains("cfg/data_track_params.ini"));

        fx.f.ai.ignore_missing_track_params = true;
        assert!(run(&fx).is_empty());
    }

    #[test]
    fn validate_car_checksums() {
        let mut fx = healthy();
        std::fs::remove_file(fx.folder.join("content/cars/car/data.acd")).unwrap();
        // Ook niet in AC: alleen een data-map.
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::IgnoreCarChecksums)));
        assert!(i.msg.starts_with("Geen ingepakte data.acd voor car"), "{}", i.msg);
        // Wel in AC: synchroniseren.
        write(&fx.ac_root.join("content/cars/car/data.acd"), b"acd");
        let list = run(&fx);
        let i = only(&list);
        assert!(matches!(i.fix, Some(Fix::Sync)));
        assert_eq!(i.msg, "data.acd van car staat nog niet in de servermap.");
        fx.f.ai.ignore_missing_car_checksums = true;
        assert!(run(&fx).is_empty());
    }

    #[test]
    fn validate_warnings() {
        // Correcties bij inlezen: alleen als de slot dirty is.
        let mut fx = healthy();
        fx.f.fixes.push("Iets gecorrigeerd.".into());
        assert!(run(&fx).is_empty());
        let list = validate_server(&fx.f, &fx.folder, true, &[], &fx.template, "", &fx.ac);
        assert_eq!(msgs(&list), vec!["W: Iets gecorrigeerd. Klik 'Opslaan' of 'Start' om dit weg te schrijven."]);

        // Track-content ontbreekt (alleen als AI uit staat).
        let fx = healthy();
        std::fs::remove_dir_all(fx.folder.join("content/tracks/t")).unwrap();
        assert!(only(&run(&fx)).msg.starts_with("Track-content ontbreekt"));

        // AI-modus op slots maar EnableAi uit.
        let mut fx = healthy();
        fx.f.entries[0].ai = AiMode::Auto;
        assert_eq!(msgs(&run(&fx)), vec!["W: 1 slots hebben een AI-modus, maar EnableAi staat uit."]);

        // AI aan: auto zonder MaxPlayerCount, te kleine veiligheidsafstand.
        let mut fx = healthy();
        write(&fx.folder.join("content/tracks/t/ai/fast_lane.ai"), b"spline");
        fx.f.ai.enable_ai = true;
        fx.f.ai.min_ai_safety_distance = 11.9;
        assert_eq!(
            msgs(&run(&fx)),
            vec![
                "W: AI staat aan, maar geen enkel slot heeft AI=auto of AI=fixed.",
                "W: MinAiSafetyDistanceMeters lager dan 12 m geeft vaak botsingen tussen AI-auto's."
            ]
        );
        fx.f.entries[0].ai = AiMode::Auto;
        fx.f.ai.min_ai_safety_distance = 12.0;
        assert_eq!(
            msgs(&run(&fx)),
            vec!["W: Slots met AI=auto zonder MaxPlayerCount: spelers kunnen dan alle AI-plekken innemen."]
        );
        fx.f.ai.max_player_count = 1;
        fx.f.ai.ai_per_player_target_count = 10;
        fx.f.ai.traffic_density = 1.5;
        assert_eq!(
            msgs(&run(&fx)),
            vec![
                "W: Maar 1 AI-plekken, terwijl AiPerPlayerTargetCount 10 AI per speler vraagt. Met meerdere spelers blijft de AI dan bij één speler. Voeg AI-plekken toe of verlaag AiPerPlayerTargetCount.",
                "W: TrafficDensity is 1.5. Boven 1 wordt afgeraden: AssettoServer wil dan meer AI dan de plekken aankunnen, waardoor auto's verschijnen en verdwijnen."
            ]
        );

        // Locked entry list + pickup mode.
        let mut fx = healthy();
        fx.f.settings.locked_entry_list = true;
        assert_eq!(msgs(&run(&fx)), vec!["W: Locked entry list hoort uit te staan in pickup mode."]);

        // Meer slots dan pitboxen.
        let mut fx = healthy();
        fx.f.entries.push(EntrySlot::new("car", "", AiMode::None));
        fx.ac.cards.push(card("t", "", SplineStatus::Missing, ParamsSource::None, Some(1)));
        assert!(only(&run(&fx)).msg.starts_with("2 slots, maar deze layout heeft 1 pitboxen"));
    }

    #[test]
    fn validate_rubberband_without_ai() {
        let has = |fx: &Fx| run(fx).iter().any(|i| matches!(i.fix, Some(Fix::TurnOnAi)) && i.level == Level::Error);
        // Plugin aan, AI uit: fout met de knop AI aanzetten.
        let mut fx = healthy();
        crate::server::plugins::set_enabled(&mut fx.f, crate::server::plugins::RUBBERBAND, true);
        assert!(has(&fx));
        // AI aan maar geen AI-plekken: ook.
        fx.f.ai.enable_ai = true;
        assert!(has(&fx));
        // Met de knop: AI aan en een AI-plek, de fout is weg.
        crate::server::ai_switch::turn_on(&mut fx.f);
        assert!(fx.f.ai.enable_ai && crate::server::ai_switch::ai_count(&fx.f) > 0);
        assert!(!has(&fx));
        // Plugin uit: geen fout.
        let fx = healthy();
        assert!(!has(&fx));
    }

    #[test]
    fn validate_port_clashes() {
        let fx = healthy();
        let mut other = ServerFiles::new_default(Path::new("x"), "B", "t", "").settings;
        let others = |s: &crate::server::ServerSettings, running: bool| -> Vec<Issue> {
            let o = [OtherServer { name: "B", settings: s, running }];
            validate_server(&fx.f, &fx.folder, false, &o, &fx.template, "", &fx.ac)
        };
        // Standaardpoorten zijn gelijk.
        assert_eq!(msgs(&others(&other, false)), vec!["W: Poorten overlappen met server 'B'."]);
        assert_eq!(msgs(&others(&other, true)), vec!["E: Poorten overlappen met server 'B'. Die draait nu."]);
        other.tcp_port = 9700;
        other.udp_port = 9700;
        other.http_port = 8090;
        assert!(others(&other, true).is_empty());
        // Eén gelijke poort is genoeg.
        other.http_port = fx.f.settings.http_port;
        assert_eq!(others(&other, false).len(), 1);
    }
}
