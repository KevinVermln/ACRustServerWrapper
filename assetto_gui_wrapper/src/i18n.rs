//! Taalpakket voor de schermteksten (Nederlands en Engels).
//!
//! Teksten staan in `lang/nl.lang` en `lang/en.lang` (ingebouwd in de exe), één per regel:
//! `sleutel = tekst`. `#` aan het begin is commentaar, `\n` in een tekst is een nieuwe regel.
//! Variabelen staan als `{naam}` in de tekst en worden met `t!("sleutel", naam = waarde)` ingevuld.
//!
//! Ontbreekt een sleutel in de gekozen taal, dan komt de Nederlandse tekst; ontbreekt hij ook
//! daar, dan de sleutel zelf (zichtbaar fout, nooit leeg). De test `same_keys_in_all_languages`
//! bewaakt dat beide bestanden dezelfde sleutels hebben.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

const NL: &str = include_str!("../lang/nl.lang");
const EN: &str = include_str!("../lang/en.lang");

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Nl,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Nl, Lang::En];

    /// Naam van de taal in die taal zelf, voor de keuzelijst.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Nl => "Nederlands",
            Lang::En => "English",
        }
    }

    /// Taal van Windows: Nederlands (nl-NL, nl-BE, …) geeft Nederlands, al het andere Engels.
    pub fn detect() -> Lang {
        match system_locale() {
            Some(l) if l.to_ascii_lowercase().starts_with("nl") => Lang::Nl,
            _ => Lang::En,
        }
    }
}

impl Default for Lang {
    fn default() -> Self {
        Lang::detect()
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Nl,
    }
}

type Table = HashMap<&'static str, String>;

fn tables() -> &'static [Table; 2] {
    static T: OnceLock<[Table; 2]> = OnceLock::new();
    T.get_or_init(|| [parse(NL), parse(EN)])
}

fn parse(src: &'static str) -> Table {
    let mut t = Table::new();
    for line in src.lines() {
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            t.insert(k.trim(), v.trim().replace("\\n", "\n"));
        }
    }
    t
}

/// Tekst voor `key` in de huidige taal.
pub fn tr(key: &'static str) -> &'static str {
    let [nl, en] = tables();
    let first = if current() == Lang::En { en } else { nl };
    first.get(key).or_else(|| nl.get(key)).map(String::as_str).unwrap_or(key)
}

/// Vult `{naam}` in een tekst in.
pub fn fill(text: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = text.to_string();
    for (name, val) in args {
        out = out.replace(&format!("{{{name}}}"), &val.to_string());
    }
    out
}

/// `t!("sleutel")` geeft `&'static str`, `t!("sleutel", n = 3)` een `String` met `{n}` ingevuld.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::i18n::tr($key)
    };
    ($key:literal, $($name:ident = $val:expr),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr($key), &[$((stringify!($name), &$val as &dyn std::fmt::Display)),+])
    };
}

#[cfg(windows)]
fn system_locale() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    // SAFETY: buffer van LOCALE_NAME_MAX_LENGTH (85) tekens; de functie schrijft hooguit zoveel.
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

#[cfg(not(windows))]
fn system_locale() -> Option<String> {
    std::env::var("LANG").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn keys(src: &'static str) -> BTreeSet<&'static str> {
        parse(src).into_keys().collect()
    }

    #[test]
    fn same_keys_in_all_languages() {
        let nl = keys(NL);
        let en = keys(EN);
        let only_nl: Vec<_> = nl.difference(&en).collect();
        let only_en: Vec<_> = en.difference(&nl).collect();
        assert!(only_nl.is_empty(), "alleen in nl.lang: {only_nl:?}");
        assert!(only_en.is_empty(), "alleen in en.lang: {only_en:?}");
    }

    #[test]
    fn no_duplicate_or_empty_keys() {
        for (name, src) in [("nl", NL), ("en", EN)] {
            let mut seen = BTreeSet::new();
            for line in src.lines() {
                let l = line.trim();
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                let (k, v) = l.split_once('=').unwrap_or_else(|| panic!("{name}: regel zonder '=': {l}"));
                assert!(seen.insert(k.trim()), "{name}: sleutel dubbel: {}", k.trim());
                assert!(!v.trim().is_empty(), "{name}: lege tekst voor {}", k.trim());
            }
        }
    }

    /// Elke `t!("…")` in de broncode moet in nl.lang staan.
    #[test]
    fn every_used_key_exists() {
        let nl = keys(NL);
        let mut missing = Vec::new();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().is_some_and(|n| n != "i18n.rs") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    for (i, _) in src.match_indices("t!(\"") {
                        // format!(", print!(" e.d. overslaan: vóór de t mag geen letter, cijfer of _ staan.
                        if src[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let rest = &src[i + 4..];
                        let key = &rest[..rest.find('"').unwrap()];
                        if !nl.contains(key) {
                            missing.push(format!("{}: {key}", p.display()));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "sleutels niet in nl.lang:\n{}", missing.join("\n"));
    }

    #[test]
    fn placeholders_match_between_languages() {
        let nl = parse(NL);
        let en = parse(EN);
        let ph = |s: &str| -> BTreeSet<String> {
            s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string())).collect()
        };
        for (k, v) in &nl {
            if let Some(e) = en.get(k) {
                assert_eq!(ph(v), ph(e), "variabelen verschillen voor {k}");
            }
        }
    }

    #[test]
    fn fill_and_fallback() {
        assert_eq!(fill("{n} van {m}", &[("n", &3), ("m", &"vijf")]), "3 van vijf");
        assert_eq!(tr("bestaat.niet"), "bestaat.niet");
    }
}
