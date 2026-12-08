//! Pure hulpfuncties (zonder UI) voor slots, poorten en tekst in de config.

use crate::content::ac_content::AcContent;
use crate::server::{track_folder_name, AiMode, EntrySlot, ServerFiles};

/// Eerste poort vanaf `start` die niet in `used` staat.
pub(crate) fn first_free_port(used: &[u16], start: u16) -> u16 {
    let mut p = start;
    while used.contains(&p) {
        p += 1;
    }
    p
}

pub(crate) fn add_slots(entries: &mut Vec<EntrySlot>, ac: &mut AcContent, model: &str, count: u32, ai: AiMode) {
    let skins = ac.skins(model).to_vec();
    let already = entries.iter().filter(|e| e.model == model).count();
    for k in 0..count as usize {
        let skin = if skins.is_empty() {
            String::new()
        } else {
            skins[(already + k) % skins.len()].clone()
        };
        entries.push(EntrySlot::new(model, &skin, ai));
    }
}

/// CSP-trackprefix: `csp/<versie>/../<track>` laat alleen spelers met minimaal die CSP-versie toe.
pub(crate) fn split_csp(track: &str) -> (Option<u32>, String) {
    if let Some(rest) = track.strip_prefix("csp/") {
        if let Some((ver, _)) = rest.split_once('/') {
            if let Ok(v) = ver.parse() {
                return (Some(v), track_folder_name(track).to_string());
            }
        }
    }
    (None, track.to_string())
}

/// Dubbel-gequote YAML-string met escapes (ook voor regeleinden).
pub(crate) fn yaml_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Kiest één skin per slot, rouleren over de beschikbare skins.
pub(crate) fn spread_skins(f: &mut ServerFiles, ac: &mut AcContent, indices: &[usize]) {
    let mut per_model: std::collections::HashMap<String, usize> = Default::default();
    for &i in indices {
        let Some(e) = f.entries.get_mut(i) else { continue };
        let skins = ac.skins(&e.model).to_vec();
        if skins.is_empty() {
            continue;
        }
        let k = per_model.entry(e.model.clone()).or_default();
        e.skin = skins[*k % skins.len()].clone();
        *k += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::TempDir as Tmp;

    #[test]
    fn free_port_skips_used() {
        assert_eq!(first_free_port(&[], 9600), 9600);
        assert_eq!(first_free_port(&[9600, 9601, 9603], 9600), 9602);
        assert_eq!(first_free_port(&[9599], 9600), 9600);
    }

    #[test]
    fn split_csp_prefix() {
        assert_eq!(split_csp("csp/2144/../shuto_revival_project_beta"), (Some(2144), "shuto_revival_project_beta".to_string()));
        assert_eq!(split_csp("ks_nordschleife"), (None, "ks_nordschleife".to_string()));
        assert_eq!(split_csp("csp/abc/../x"), (None, "csp/abc/../x".to_string()));
        assert_eq!(split_csp("csp/2144"), (None, "csp/2144".to_string()));
    }

    #[test]
    fn yaml_quote_format() {
        assert_eq!(yaml_quote("a \"b\"\\c\nd\te"), "\"a \\\"b\\\"\\\\c\\nd\\te\"");
        assert_eq!(yaml_quote("a\r\nb"), "\"a\\nb\"");
        assert_eq!(yaml_quote(""), "\"\"");
    }

    #[test]
    fn server_description_roundtrip_through_extra_cfg() {
        // Zo leest en schrijft de tab Server de ServerDescription: yaml_quote bij schrijven, yaml_edit::get leest terug.
        let via = |desc: &str| {
            let t = crate::server::yaml_edit::set("ServerDescription: ''\n", &["ServerDescription"], &yaml_quote(desc));
            crate::server::yaml_edit::get(&t, &["ServerDescription"]).unwrap_or_default()
        };
        for s in ["plain", "Welkom!\nRegel 2 \"x\"", "back\\slash", "lit\\n", "tab\there", "", "ü ñ €", "it''s", "a # b"] {
            assert_eq!(via(s), s, "{s:?}");
        }
        // CR valt weg.
        assert_eq!(via("a\r\nb"), "a\nb");
    }

    #[test]
    fn add_slots_rotates_skins() {
        let tmp = Tmp::new("skins");
        for s in ["red", "Blue"] {
            std::fs::create_dir_all(tmp.0.join("content/cars/m/skins").join(s)).unwrap();
        }
        let mut ac = AcContent::default();
        ac.root = tmp.0.clone();
        let mut entries = vec![EntrySlot::new("m", "x", AiMode::None)];
        add_slots(&mut entries, &mut ac, "m", 3, AiMode::Fixed);
        let skins: Vec<&str> = entries.iter().map(|e| e.skin.as_str()).collect();
        // Skins op naam (hoofdletterongevoelig); telt verder na de bestaande slots van dit model.
        assert_eq!(skins, vec!["x", "red", "Blue", "red"]);
        assert!(entries[1..].iter().all(|e| e.ai == AiMode::Fixed && e.model == "m"));
        add_slots(&mut entries, &mut ac, "noskins", 2, AiMode::None);
        assert_eq!(entries.len(), 6);
        assert!(entries[4..].iter().all(|e| e.skin.is_empty()));
        add_slots(&mut entries, &mut ac, "m", 0, AiMode::None);
        assert_eq!(entries.len(), 6);
    }

    #[test]
    fn spread_skins_per_model() {
        let tmp = Tmp::new("spread");
        for s in ["a", "b"] {
            std::fs::create_dir_all(tmp.0.join("content/cars/m/skins").join(s)).unwrap();
        }
        std::fs::create_dir_all(tmp.0.join("content/cars/n/skins/only")).unwrap();
        let mut ac = AcContent::default();
        ac.root = tmp.0.clone();
        let mut f = ServerFiles::new_default(&tmp.0, "x", "t", "");
        for m in ["m", "n", "m", "m", "z"] {
            f.entries.push(EntrySlot::new(m, "old", AiMode::None));
        }
        spread_skins(&mut f, &mut ac, &[0, 1, 3, 4, 99]);
        let skins: Vec<&str> = f.entries.iter().map(|e| e.skin.as_str()).collect();
        assert_eq!(skins, vec!["a", "only", "old", "b", "old"]);
    }
}
