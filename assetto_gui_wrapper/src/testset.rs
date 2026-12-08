//! Testset voor alle banen en auto's. Draai alles met `tools\testset.ps1` in de projectmap.
//! De tests hier zijn `#[ignore]` en worden met omgevingsvariabelen aangestuurd:
//!
//! Bewust klein (5 banen): het is voor debuggen tijdens de ontwikkeling, geen controle van de hele installatie.
//!
//! - `testset_static`: banen uit TESTSET_TRACKS ("baan:layout,...", TESTSET_OUT, optioneel TESTSET_AC)
//! - `testset_cars`: auto's uit TESTSET_CARS (TESTSET_OUT, optioneel TESTSET_AC)
//! - `testset_prepare`: testserver klaarzetten voor één baan
//!   (TESTSET_SERVER, TESTSET_BIN = map met AssettoServer.exe, TESTSET_CFG = cfg-map van een werkende server,
//!   TESTSET_TRACK, TESTSET_LAYOUT, optioneel TESTSET_AC)

use crate::content::ac_content::{default_ac_folder, AcContent};
use crate::ai::ai_lanes;
use crate::content::{car_check, track_check, track_hints};
use std::fmt::Write as _;
use std::path::PathBuf;

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("{key} ontbreekt"))
}

fn ac_root() -> PathBuf {
    PathBuf::from(std::env::var("TESTSET_AC").unwrap_or_else(|_| default_ac_folder()))
}

fn md_cell(s: &str) -> String {
    s.replace('|', "/").replace('\n', " ")
}

#[test]
#[ignore]
fn testset_static() {
    let out = PathBuf::from(env("TESTSET_OUT"));
    let plots = out.join("plots");
    std::fs::create_dir_all(&plots).unwrap();
    // Alleen de vaste debugset (TESTSET_TRACKS="baan:layout,baan:layout"), nooit de hele installatie.
    let root = ac_root();
    let tracks: Vec<(String, String)> = env("TESTSET_TRACKS")
        .split(',')
        .filter(|x| !x.trim().is_empty())
        .map(|x| {
            let (t, l) = x.split_once(':').unwrap_or((x, ""));
            (t.trim().to_string(), l.trim().to_string())
        })
        .collect();

    let mut rows = Vec::new();
    for (t, l) in &tracks {
        let dir = root.join("content").join("tracks").join(t);
        rows.push(track_check::check(&dir, t, l, Some(&plots)));
    }

    let (mut ok, mut warn, mut none) = (0, 0, 0);
    let mut md = String::from("# Statische baancontrole\n\n");
    let mut csv = String::from("baan;layout;oordeel;punten;km;m_per_punt;rondje;breedte_bron;breedte_mediaan;breedte_min;bochten;krap;langste_recht_m;straal_afwijking_pct;lijnen_te_dicht_pct;hints;problemen\n");
    let mut table = String::from("| Baan | Oordeel | Spline | Breedte | Bochten | Recht | Straal afw. | Lijnen < 2,4 m | Aanbevolen | Hints | Problemen |\n|---|---|---|---|---|---|---|---|---|---|---|\n");
    for r in &rows {
        match r.verdict() {
            "ok" => ok += 1,
            "let op" => warn += 1,
            _ => none += 1,
        }
        let hints = r.hints.clone().unwrap_or_else(|| "-".into());
        let problems = r.problems.join("; ");
        match &r.spline {
            Ok(s) => {
                let widths = match s.widths {
                    track_check::Widths::Spline => "spline",
                    track_check::Widths::Csv => "csv",
                    track_check::Widths::None => "geen",
                };
                let _ = writeln!(
                    table,
                    "| {} | {} | v{} {} pt, {:.1} km{} | {} {:.1} m | {} ({} krap) | {:.0} m | {:.1}% | {:.0}% | {} op {:.1} m ({:.0}%), wissel {:?} s | {} | {} |",
                    md_cell(&r.name()), r.verdict(), s.version, s.points, s.length_m / 1000.0,
                    if s.closed { "" } else { ", p2p" }, widths, s.median_width_m, s.corners, s.tight_corners,
                    s.longest_straight_m, s.radius_mismatch_pct, s.lanes_too_close_pct, s.rec_lanes, s.rec_spacing_m, s.rec_close_pct, s.rec_lane_change_s, md_cell(&hints), md_cell(&problems)
                );
                let _ = writeln!(
                    csv,
                    "{};{};{};{};{:.2};{:.2};{};{};{:.1};{:.1};{};{};{:.0};{:.1};{:.0};{};{}",
                    r.track, r.layout, r.verdict(), s.points, s.length_m / 1000.0, s.spacing_m, s.closed, widths,
                    s.median_width_m, s.min_width_m, s.corners, s.tight_corners, s.longest_straight_m,
                    s.radius_mismatch_pct, s.lanes_too_close_pct, hints, problems
                );
            }
            Err(e) => {
                let _ = writeln!(table, "| {} | {} | {} | | | | | | | {} | {} |", md_cell(&r.name()), r.verdict(), md_cell(e), md_cell(&hints), md_cell(&problems));
                let _ = writeln!(csv, "{};{};{};;;;;;;;;;;;;{};{}", r.track, r.layout, e, hints, problems);
            }
        }
    }
    let with = |f: &dyn Fn(&track_check::SplineInfo) -> bool| rows.iter().filter(|r| r.spline.as_ref().is_ok_and(f)).count();
    let _ = writeln!(md, "{} banen/layouts: {ok} ok, {warn} let op, {none} zonder bruikbare AI-spline.\n", rows.len());
    let _ = writeln!(
        md,
        "- baanbreedte uit spline: {}, uit csv: {}, onbekend: {}\n- met ai_hints.ini: {}\n- punt-naar-punt: {}\n- straal wijkt > 5% af: {}\n",
        with(&|s| s.widths == track_check::Widths::Spline),
        with(&|s| s.widths == track_check::Widths::Csv),
        with(&|s| s.widths == track_check::Widths::None),
        rows.iter().filter(|r| r.hints.as_ref().is_some_and(|h| !h.starts_with("geen"))).count(),
        with(&|s| !s.closed),
        with(&|s| s.radius_mismatch_pct > 5.0),
    );
    md.push_str(&table);
    std::fs::write(out.join("banen.md"), md).unwrap();
    std::fs::write(out.join("banen.csv"), csv).unwrap();
    println!("{} banen/layouts: {ok} ok, {warn} let op, {none} geen AI. Rapport: {}", rows.len(), out.join("banen.md").display());
}

#[test]
#[ignore]
fn testset_cars() {
    let out = PathBuf::from(env("TESTSET_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let ac = AcContent::scan(&ac_root());
    // Alleen de auto's van de testserver (TESTSET_CARS="a,b,c").
    let cars: Vec<String> = env("TESTSET_CARS").split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    let reports: Vec<_> = cars.iter().map(|m| car_check::check(&ac, m)).collect();
    let bad: Vec<_> = reports.iter().filter(|r| !r.problems.is_empty()).collect();
    let mut md = format!("# Autocontrole\n\n{} auto's, {} met een opmerking.\n\n| Auto | pk | kg | km/h | grip | Opmerkingen |\n|---|---|---|---|---|---|\n", reports.len(), bad.len());
    for r in &bad {
        let _ = writeln!(md, "| {} | {:.0} | {:.0} | {:.0} | {:.2} | {} |", r.model, r.power_hp, r.weight_kg, r.top_kph, r.grip, md_cell(&r.problems.join("; ")));
    }
    std::fs::write(out.join("autos.md"), md).unwrap();
    println!("{} auto's, {} met een opmerking. Rapport: {}", reports.len(), bad.len(), out.join("autos.md").display());
}

/// Zet een testserver klaar voor één baan: binaries, cfg van een werkende server, content, extra lijnen, hints.
#[test]
#[ignore]
fn testset_prepare() {
    let server = PathBuf::from(env("TESTSET_SERVER"));
    let bin = PathBuf::from(env("TESTSET_BIN"));
    let cfg_src = PathBuf::from(env("TESTSET_CFG"));
    let track = env("TESTSET_TRACK");
    let layout = std::env::var("TESTSET_LAYOUT").unwrap_or_default();
    let ac = ac_root();

    std::fs::create_dir_all(server.join("cfg")).unwrap();
    // De vorige testserver kan de exe nog even vasthouden: een paar keer proberen.
    let mut tries = 0;
    while let Err(e) = crate::server::provision::install_server_binaries(&bin, &server) {
        tries += 1;
        assert!(tries < 15, "{e}");
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    for f in ["server_cfg.ini", "entry_list.ini", "extra_cfg.yml"] {
        std::fs::copy(cfg_src.join(f), server.join("cfg").join(f)).unwrap();
    }
    // spline-cache en oude hints/leren weg: elke baan begint schoon
    let _ = std::fs::remove_dir_all(server.join("cache"));
    let _ = std::fs::remove_file(server.join(track_hints::FILE_NAME));
    let _ = std::fs::remove_file(server.join(track_hints::ROOM_FILE));

    let mut f = crate::server::ServerFiles::load(&server).unwrap();
    f.server_ini.set("SERVER", "TRACK", track.clone());
    f.server_ini.set("SERVER", "CONFIG_TRACK", layout.clone());
    f.settings.track = track.clone();
    f.settings.config_track = layout.clone();
    let models = f.car_models();
    // zonder baan-kn5 (Nordschleife is honderden MB); de server checksumt dan alleen wat er staat
    let rep = crate::server::provision::sync_content(&ac, &server, &track, &layout, &models, false, false).unwrap();
    for w in &rep.warnings {
        println!("waarschuwing: {w}");
    }

    let track_dir = f.track_content_dir();
    match ai_lanes::generate(&track_dir, &layout, track_check::CHECK_LANES, track_check::CHECK_SPACING) {
        Ok(m) => println!("rijlijnen: {m}"),
        Err(e) => println!("rijlijnen: {e}"),
    }
    let spacing = ai_lanes::read_spline(&ai_lanes::base_spline(&track_dir.join("ai")))
        .ok()
        .and_then(|p| ai_lanes::average_spacing(&p))
        .unwrap_or(2.0);
    crate::ai::rubberband::apply_spawn(&mut f, 80.0, spacing);
    f.save().unwrap();
    // save() schrijft server_ini zoals hij is; TRACK staat er al in
    match track_hints::write_room_for_server(&server, &track_dir, &layout) {
        Ok(s) => println!("zijpositie: {s}"),
        Err(e) => println!("zijpositie: {e}"),
    }
    match track_hints::write_for_server(&server, &track_dir, &layout) {
        Ok(s) => println!("hints: {s}"),
        Err(e) => println!("hints: {e}"),
    }
    println!("klaar: {} ({})", track, if layout.is_empty() { "-" } else { &layout });
}

