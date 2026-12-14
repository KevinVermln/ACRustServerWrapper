//! Join-dokter: leest het logbestand van AssettoServer en zet elke join-poging om in een uitkomst
//! met een oorzaak in gewone taal (game stopte tijdens laden, checksum, DLC, Steam, kick...).
//!
//! Gebaseerd op de meldingen van AssettoServer 0.0.54. Het logbestand (`logs\log-JJJJMMDD.txt`)
//! bevat ook debugregels zoals "Received clean exit", die de console niet laat zien; daardoor is
//! een nette afmelding te onderscheiden van een game die wegvalt.

use std::path::{Path, PathBuf};

/// Wegvallen binnen deze tijd zonder teken van rijden = tijdens het laden.
pub const LOADING_SECS: u32 = 120;
/// Geen "has connected" binnen deze tijd na de poging = geweigerd.
const REJECT_SECS: u32 = 20;

#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// Nog verbonden (of nog bezig).
    Open,
    CleanExit,
    /// Verbinding weg zonder nette afmelding.
    Dropped,
    Checksum(String),
    MissingDlc(String),
    SteamAuth(String),
    Kicked(String),
    Banned(String),
    SpawnTimeout,
    PingTimeout,
    InvalidPosition,
    /// Geweigerd vóór het laden; AssettoServer logt de reden niet.
    Rejected,
    /// De server stopte of herstartte terwijl de speler verbonden was.
    ServerStopped,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    /// "HH:MM:SS"
    pub time: String,
    /// Seconden sinds middernacht, voor duur en volgorde.
    pub at: u32,
    pub name: String,
    pub car: String,
    pub connected_at: Option<u32>,
    /// Laatste moment dat we iets van deze speler zagen.
    pub last_at: u32,
    pub csp: Option<String>,
    /// Slot (session id) uit "has connected"; nodig voor kick_id en ban_id.
    pub slot: Option<u8>,
    pub steam_id: Option<String>,
    /// Ronde gereden of gechat: hij was echt in de game.
    pub in_game: bool,
    pub end: End,
}

impl Attempt {
    /// Duur van verbinden tot het einde (of tot de laatste logregel).
    pub fn secs(&self) -> u32 {
        self.last_at.saturating_sub(self.connected_at.unwrap_or(self.at))
    }

    /// Wegvallen tijdens het laden (en niet tijdens het rijden).
    pub fn dropped_while_loading(&self) -> bool {
        self.end == End::Dropped && !self.in_game && self.secs() < LOADING_SECS
    }

    pub fn is_problem(&self) -> bool {
        !matches!(self.end, End::Open | End::CleanExit | End::ServerStopped)
    }
}

/// (tijd "HH:MM:SS", seconden, niveau, bericht) uit een regel als
/// `2026-12-10 21:53:36.409 +01:00 [INF] bericht`.
fn split_line(line: &str) -> Option<(&str, u32, &str, &str)> {
    let lvl_start = line.find(" [")?;
    let rest = &line[lvl_start + 2..];
    let (lvl, msg) = rest.split_once("] ")?;
    let time = line.get(11..19)?;
    let mut p = time.split(':').map(|x| x.parse::<u32>().ok());
    let secs = p.next()?? * 3600 + p.next()?? * 60 + p.next()??;
    Some((time, secs, lvl, msg))
}

/// Tekst tussen de laatste `(` en `)` aan het eind.
fn last_paren(s: &str) -> Option<&str> {
    let s = s.strip_suffix(')')?;
    Some(&s[s.rfind('(')? + 1..])
}

pub fn parse(text: &str) -> Vec<Attempt> {
    let mut out: Vec<Attempt> = Vec::new();
    let mut last = 0u32;
    // Index van de nieuwste poging per naam die nog niet afgesloten is.
    let find_open = |out: &Vec<Attempt>, name: &str| out.iter().rposition(|a| a.name == name && a.end == End::Open);
    // Naam van de open poging waarmee `msg` begint ("{naam} ...").
    let prefix_name = |out: &Vec<Attempt>, msg: &str| -> Option<usize> {
        out.iter()
            .enumerate()
            .rev()
            .filter(|(_, a)| a.end == End::Open)
            .find(|(_, a)| msg.starts_with(&format!("{} ", a.name)))
            .map(|(i, _)| i)
    };
    for line in text.lines() {
        let Some((time, at, _lvl, msg)) = split_line(line) else { continue };
        last = at;

        if let Some(idx) = msg.find(" is attempting to connect (") {
            let left = &msg[..idx];
            let name = left.rfind(" (").map(|i| &left[..i]).unwrap_or(left).to_string();
            let car = last_paren(msg).unwrap_or("").to_string();
            let steam_id = left.rfind(" (").and_then(|i| left[i + 2..].split(" - ").next()).filter(|s| s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty()).map(str::to_string);
            // Een oude open poging zonder verbinding is dan geweigerd.
            if let Some(i) = find_open(&out, &name) {
                if out[i].connected_at.is_none() {
                    out[i].end = End::Rejected;
                }
            }
            out.push(Attempt {
                time: time.to_string(),
                at,
                name,
                car,
                connected_at: None,
                last_at: at,
                csp: None,
                slot: None,
                steam_id,
                in_game: false,
                end: End::Open,
            });
            continue;
        }

        // Opstartregel: wie nog verbonden was, is weg.
        if msg.starts_with("AssettoServer 0.") || msg.starts_with("AssettoServer 1.") {
            for a in out.iter_mut().filter(|a| a.end == End::Open) {
                a.end = if a.connected_at.is_some() { End::ServerStopped } else { End::Rejected };
            }
            continue;
        }
        let rule = |i: usize, out: &mut Vec<Attempt>| out[i].last_at = at;
        if msg.ends_with(") has connected") {
            if let Some(i) = prefix_name(&out, msg) {
                out[i].connected_at = Some(at);
                // "{naam} ({steam}, {slot} ({auto}-{skin})) has connected"
                let rest = &msg[out[i].name.len() + 2..];
                out[i].slot = rest.split_once(", ").and_then(|(_, r)| r.split(' ').next()).and_then(|s| s.parse().ok());
                rule(i, &mut out);
            }
        } else if let Some(rest) = msg.strip_prefix("CSP handshake received from ") {
            if let Some(i) = prefix_name(&out, rest) {
                out[i].csp = rest.split("Version=").nth(1).and_then(|v| v.split_whitespace().next()).map(str::to_string);
            }
        } else if let Some(rest) = msg.strip_prefix("Received clean exit from ") {
            if let Some(i) = prefix_name(&out, rest) {
                out[i].end = End::CleanExit;
                rule(i, &mut out);
            }
        } else if let Some(rest) = msg.strip_prefix("Lap completed by ") {
            if let Some(i) = out.iter().rposition(|a| a.end == End::Open && rest.starts_with(&format!("{},", a.name))) {
                out[i].in_game = true;
                rule(i, &mut out);
            }
        } else if let Some(rest) = msg.strip_prefix("CHAT: ") {
            if let Some(i) = prefix_name(&out, rest) {
                out[i].in_game = true;
                rule(i, &mut out);
            }
        } else if let Some(rest) = msg.strip_prefix("Invalid position update received from ") {
            if let Some(i) = prefix_name(&out, rest) {
                out[i].end = End::InvalidPosition;
                rule(i, &mut out);
            }
        } else if msg.starts_with("Steam auth ticket verification failed") || msg.starts_with("Steam auth ticket verification timed out") {
            if let Some((head, name)) = msg.rsplit_once(" for ") {
                if let Some(i) = find_open(&out, name) {
                    let detail = if head.contains("timed out") {
                        "timeout".to_string()
                    } else {
                        last_paren(head).unwrap_or("").to_string()
                    };
                    out[i].end = End::SteamAuth(detail);
                    rule(i, &mut out);
                }
            }
        } else if let Some(i) = prefix_name(&out, msg) {
            let rest = &msg[out[i].name.len() + 1..];
            if rest == "has disconnected" {
                if out[i].end == End::Open {
                    out[i].end = End::Dropped;
                }
                rule(i, &mut out);
                continue;
            }
            let end = if let Some(f) = rest.strip_prefix("failed checksum for file ") {
                Some(End::Checksum(f.trim().to_string()))
            } else if let Some(d) = rest.strip_prefix("does not own required DLC ") {
                Some(End::MissingDlc(d.trim().to_string()))
            } else if let Some(r) = rest.strip_prefix("was kicked. Reason: ") {
                Some(End::Kicked(r.trim().to_string()))
            } else if let Some(r) = rest.strip_prefix("was banned. Reason: ") {
                Some(End::Banned(r.trim().to_string()))
            } else if rest.starts_with("has taken too long to spawn in") {
                Some(End::SpawnTimeout)
            } else if rest.starts_with("has not sent a ping response") {
                Some(End::PingTimeout)
            } else {
                None
            };
            if let Some(e) = end {
                // De eerste reden telt (een checksum gaat vóór de kick die erop volgt).
                if !matches!(out[i].end, End::Checksum(_) | End::MissingDlc(_) | End::SteamAuth(_)) {
                    out[i].end = e;
                }
                rule(i, &mut out);
            }
        }
    }
    // Pogingen zonder verbinding die al een tijd oud zijn: geweigerd.
    for a in out.iter_mut() {
        if a.end == End::Open && a.connected_at.is_none() && last.saturating_sub(a.at) >= REJECT_SECS {
            a.end = End::Rejected;
        }
        if a.end == End::Open {
            a.last_at = last.max(a.last_at);
        }
    }
    out
}

/// Eén chatbericht uit het serverlog.
#[derive(Clone, Debug, PartialEq)]
pub struct Chat {
    pub time: String,
    pub name: String,
    pub text: String,
}

/// Chatberichten (`CHAT: {naam} ({slot}): {tekst}`), oudste eerst.
pub fn parse_chat(text: &str) -> Vec<Chat> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((time, _, _, msg)) = split_line(line) else { continue };
        if let Some(b) = msg.strip_prefix("Broadcast: CONSOLE: ") {
            out.push(Chat { time: time.to_string(), name: "Server".into(), text: b.to_string() });
            continue;
        }
        let Some(rest) = msg.strip_prefix("CHAT: ") else { continue };
        // Zoek " (<cijfers>): " zodat namen met haakjes heel blijven.
        let split = rest.match_indices(" (").find_map(|(i, _)| {
            let after = &rest[i + 2..];
            let close = after.find("): ")?;
            after[..close].chars().all(|c| c.is_ascii_digit()).then(|| (i, i + 2 + close + 3))
        });
        if let Some((name_end, text_start)) = split {
            out.push(Chat { time: time.to_string(), name: rest[..name_end].to_string(), text: rest[text_start..].to_string() });
        }
    }
    out
}

/// Nieuwste logbestand van een server (`<server>\logs\*.txt`).
pub fn latest_log(server: &Path) -> Option<PathBuf> {
    std::fs::read_dir(server.join("logs"))
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("txt")).unwrap_or(false))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Leest hooguit de laatste `max` bytes van een bestand (begint op een hele regel).
pub fn read_tail(path: &Path, max: u64) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len > max {
        f.seek(SeekFrom::Start(len - max))?;
    }
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf).to_string();
    Ok(if len > max { text.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or(text) } else { text })
}

/// Bestand voor in de bijbehorende auto of baan: `content/cars/<model>/...` → model.
pub fn checksum_item(file: &str) -> Option<String> {
    let f = file.replace('\\', "/");
    let mut parts = f.split('/');
    while let Some(p) = parts.next() {
        if p == "cars" || p == "tracks" {
            return parts.next().map(str::to_string);
        }
    }
    None
}

/// Waarom de Rubberband-AI niets doet, volgens de laatste statusregel van de plugin in de consolelog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AiHint {
    /// "EnableAi is false, plugin does nothing".
    AiOff,
    /// "no active AI cars": geen AI-plek of geen rijdende speler op de rijlijn.
    NoActiveAi,
}

/// Kijkt in de laatste 500 regels van de huidige run; een gewone statistiekregel daarna betekent dat het weer goed is.
/// "no active AI cars" telt alleen als er een speler verbonden is: zonder speler spawnt AssettoServer geen AI.
pub fn rubberband_hint(lines: &[String]) -> Option<AiHint> {
    let run: Vec<&String> = lines.iter().rev().take(500).take_while(|l| !l.starts_with("--- Server stopped")).collect();
    let players = run.iter().filter(|l| l.contains(") has connected")).count() as i64 - run.iter().filter(|l| l.contains(" has disconnected")).count() as i64;
    run.iter().find_map(|l| {
        if l.contains("RubberbandPlugin: EnableAi is false") {
            Some(Some(AiHint::AiOff))
        } else if l.contains("RubberbandPlugin: no active AI cars") {
            Some((players > 0).then_some(AiHint::NoActiveAi))
        } else if l.contains("RubberbandPlugin [") {
            Some(None)
        } else {
            None
        }
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(time: &str, lvl: &str, msg: &str) -> String {
        format!("2026-12-10 {time}.000 +01:00 [{lvl}] {msg}\n")
    }

    #[test]
    fn dropped_while_loading_and_clean_exit() {
        let mut t = String::new();
        t += &l("21:53:36", "INF", "Racer_A (76561190000000000 - 203.0.113.5:54948) is attempting to connect (ks_audi_r8_plus)");
        t += &l("21:53:36", "DBG", "CSP handshake received from Racer_A (8): Version=3116 WeatherFX=True InputMethod=Wheel RainFX=False HWID=x");
        t += &l("21:53:36", "INF", "Racer_A (76561190000000000, 8 (ks_audi_r8_plus-00_brilliant_red_t)) has connected");
        t += &l("21:53:40", "INF", "Collision between Racer_B (6) and Traffic 14 (14), rel. speed 9km/h");
        t += &l("21:53:43", "DBG", "Disconnecting Racer_A (203.0.113.5:54948)");
        t += &l("21:53:43", "INF", "Racer_A has disconnected");
        t += &l("21:54:00", "INF", "Racer_B (76561190000000001 - 203.0.113.6:1) is attempting to connect (bmw_m3_gt2)");
        t += &l("21:54:00", "INF", "Racer_B (76561190000000001, 6 (bmw_m3_gt2-0_BMW_Motorsport)) has connected");
        t += &l("21:54:10", "INF", "CHAT: Racer_B (6): RP: App not active");
        t += &l("21:58:20", "DBG", "Received clean exit from Racer_B (6)");
        t += &l("21:58:20", "INF", "Racer_B has disconnected");
        let a = parse(&t);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].name, "Racer_A");
        assert_eq!(a[0].car, "ks_audi_r8_plus");
        assert_eq!(a[0].end, End::Dropped);
        assert_eq!(a[0].secs(), 7);
        assert_eq!(a[0].csp.as_deref(), Some("3116"));
        assert!(a[0].dropped_while_loading());
        assert_eq!(a[1].end, End::CleanExit);
        assert!(a[1].in_game);
        assert!(!a[1].is_problem());
    }

    #[test]
    fn reasons_checksum_dlc_kick_steam_spawn_ping() {
        let mut t = String::new();
        for (n, msg) in [
            ("A", "A failed checksum for file content/cars/bmw_m3_e30/data.acd"),
            ("B", "B does not own required DLC 493190"),
            ("C", "C was kicked. Reason: you are using a different car"),
            ("D", "Steam auth ticket verification failed (VACBanned) for D"),
            ("E", "E has taken too long to spawn in and will be disconnected"),
            ("F", "F has not sent a ping response for over 15 seconds"),
            ("G (x)", "Steam auth ticket verification timed out for G (x)"),
        ] {
            t += &l("20:00:00", "INF", &format!("{n} (7656 - 1.2.3.4:5) is attempting to connect (car)"));
            t += &l("20:00:01", "INF", &format!("{n} (7656, 1 (car-skin)) has connected"));
            t += &l("20:00:30", "INF", msg);
            t += &l("20:00:31", "INF", &format!("{n} has disconnected"));
        }
        // Kick na checksum: de checksum blijft de reden.
        t += &l("20:01:00", "INF", "H (7656 - 1.2.3.4:5) is attempting to connect (car)");
        t += &l("20:01:01", "INF", "H (7656, 1 (car-skin)) has connected");
        t += &l("20:01:05", "INF", "H failed checksum for file content/tracks/ks_nordschleife/10.kn5");
        t += &l("20:01:05", "INF", "H was kicked. Reason: checksum");
        t += &l("20:01:06", "INF", "H has disconnected");
        let a = parse(&t);
        let ends: Vec<End> = a.iter().map(|x| x.end.clone()).collect();
        assert_eq!(
            ends,
            vec![
                End::Checksum("content/cars/bmw_m3_e30/data.acd".into()),
                End::MissingDlc("493190".into()),
                End::Kicked("you are using a different car".into()),
                End::SteamAuth("VACBanned".into()),
                End::SpawnTimeout,
                End::PingTimeout,
                End::SteamAuth("timeout".into()),
                End::Checksum("content/tracks/ks_nordschleife/10.kn5".into()),
            ]
        );
        assert_eq!(a[6].name, "G (x)");
        assert_eq!(checksum_item("content/cars/bmw_m3_e30/data.acd").as_deref(), Some("bmw_m3_e30"));
        assert_eq!(checksum_item("content\\tracks\\ks_nordschleife\\10.kn5").as_deref(), Some("ks_nordschleife"));
        assert_eq!(checksum_item("system/data/surfaces.ini"), None);
    }

    #[test]
    fn rejected_and_still_online() {
        let mut t = String::new();
        t += &l("19:00:00", "INF", "Late (7656 - 1.2.3.4:5) is attempting to connect (car)");
        t += &l("19:00:05", "INF", "Late (7656 - 1.2.3.4:5) is attempting to connect (car)");
        t += &l("19:00:06", "INF", "Late (7656, 2 (car-skin)) has connected");
        t += &l("19:00:10", "INF", "Gone (7656 - 1.2.3.4:5) is attempting to connect (other)");
        t += &l("19:10:00", "INF", "Lap completed by Late, 0 cuts, laptime 68380");
        let a = parse(&t);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].end, End::Rejected);
        assert_eq!(a[1].end, End::Open);
        assert!(a[1].in_game);
        assert_eq!(a[2].end, End::Rejected, "no connect within {REJECT_SECS}s");
        assert!(!a[1].is_problem());
    }

    #[test]
    fn tail_starts_at_full_line() {
        let tmp = crate::test_util::TempDir::new("join_tail");
        let p = tmp.path().join("log.txt");
        std::fs::write(&p, "aaaa\nbbbb\ncccc\n").unwrap();
        assert_eq!(read_tail(&p, 7).unwrap(), "cccc\n");
        assert_eq!(read_tail(&p, 100).unwrap(), "aaaa\nbbbb\ncccc\n");
    }

    /// Draait op een echt logbestand: `JOIN_LOG=<pad> cargo test --release real_server_log -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_server_log() {
        let path = std::env::var("JOIN_LOG").expect("JOIN_LOG");
        for a in parse(&read_tail(Path::new(&path), 8 << 20).unwrap()) {
            println!("{} {:<14} {:<28} {:>5}s in_game={} csp={:?} {:?}", a.time, a.name, a.car, a.secs(), a.in_game, a.csp, a.end);
        }
    }

    #[test]
    fn slot_steam_restart_and_chat() {
        let mut t = String::new();
        t += &l("18:00:00", "INF", "Racer (C) (76561190000000007 - 203.0.113.9:1) is attempting to connect (ks_mazda_miata)");
        t += &l("18:00:01", "INF", "Racer (C) (76561190000000007, 12 (ks_mazda_miata-red)) has connected");
        t += &l("18:00:20", "INF", "CHAT: Racer (C) (12): hi (all): ok");
        t += &l("18:00:25", "INF", "Broadcast: CONSOLE: welcome");
        t += &l("18:30:00", "INF", "AssettoServer 0.0.54+51737e2c2e");
        let a = parse(&t);
        assert_eq!(a[0].slot, Some(12));
        assert_eq!(a[0].steam_id.as_deref(), Some("76561190000000007"));
        assert_eq!(a[0].end, End::ServerStopped);
        assert!(!a[0].is_problem());
        let c = parse_chat(&t);
        assert_eq!(c[0], Chat { time: "18:00:20".into(), name: "Racer (C)".into(), text: "hi (all): ok".into() });
        assert_eq!(c[1], Chat { time: "18:00:25".into(), name: "Server".into(), text: "welcome".into() });
    }
}

#[cfg(test)]
mod hint_tests {
    use super::*;

    #[test]
    fn rubberband_hint_uses_the_latest_status_line() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(rubberband_hint(&l(&["[WRN] RubberbandPlugin: EnableAi is false, plugin does nothing"])), Some(AiHint::AiOff));
        // Zonder speler is "no active AI cars" normaal: geen melding.
        assert_eq!(rubberband_hint(&l(&["x", "[INF] RubberbandPlugin: no active AI cars", "y"])), None);
        let joined = "[INF] Racer_A (7656119000000001, 0 (car)) has connected";
        assert_eq!(rubberband_hint(&l(&[joined, "[INF] RubberbandPlugin: no active AI cars"])), Some(AiHint::NoActiveAi));
        assert_eq!(rubberband_hint(&l(&[joined, "[INF] Racer_A has disconnected", "[INF] RubberbandPlugin: no active AI cars"])), None);
        // Een vorige run telt niet mee.
        assert_eq!(rubberband_hint(&l(&[joined, "--- Server stopped by user ---", "[INF] RubberbandPlugin: no active AI cars"])), None);
        // Daarna toch AI actief: geen melding meer.
        assert_eq!(rubberband_hint(&l(&["[INF] RubberbandPlugin: no active AI cars", "[INF] RubberbandPlugin [Medium]: players=1 samples=20"])), None);
        assert_eq!(rubberband_hint(&l(&["[INF] Starting server"])), None);
    }
}
