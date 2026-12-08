//! Eenvoudige INI-parser die de volgorde van secties en keys behoudt.
//! AC gebruikt `KEY=VALUE`, secties tussen `[ ]` en `;` voor commentaar.
//! Commentaar- en lege regels blijven bij lezen en schrijven staan, net als
//! commentaar achter een waarde (` ; ...`); dat laatste hoort niet bij de waarde.

use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct Ini {
    pub sections: Vec<Section>,
    /// Regels vóór de eerste sectie die niet direct boven die sectie staan.
    header: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub entries: Vec<(String, String)>,
    /// Commentaarregels direct boven de sectiekop.
    head: Vec<String>,
    /// Commentaar- en lege regels vóór een key (key in kleine letters).
    before: HashMap<String, Vec<String>>,
    /// Commentaar achter de waarde van een key, met de witruimte ervoor (bijv. ` ; uitleg`).
    inline: HashMap<String, String>,
    /// Regels na de laatste key.
    tail: Vec<String>,
}

impl Section {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            entries: Vec::new(),
            head: Vec::new(),
            before: HashMap::new(),
            inline: HashMap::new(),
            tail: Vec::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            entry.1 = value;
        } else {
            self.entries.push((key.to_string(), value));
        }
    }
}

fn is_comment_or_blank(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with(';') || t.starts_with('#')
}

/// Splitst `1 ; uitleg` in de waarde en het commentaar (met de witruimte ervoor).
/// Alleen een `;` na witruimte telt: `CARS=a;b` blijft één waarde.
fn split_inline_comment(v: &str) -> (&str, &str) {
    let bytes = v.as_bytes();
    for (i, c) in v.char_indices() {
        if c == ';' && i > 0 && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            let head = &v[..i];
            let value = head.trim_end();
            return (value, &v[value.len()..]);
        }
    }
    (v, "")
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        let text = text.trim_start_matches('\u{feff}');
        let mut ini = Ini::default();
        let mut pending: Vec<String> = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.starts_with('[') && line.ends_with(']') {
                // Commentaar direct boven de kop hoort bij de nieuwe sectie, de rest bij de vorige.
                let split = pending
                    .iter()
                    .rposition(|l| l.trim().is_empty())
                    .map(|i| i + 1)
                    .unwrap_or(0);
                let head = pending.split_off(split);
                match ini.sections.last_mut() {
                    Some(prev) => prev.tail.append(&mut pending),
                    None => ini.header.append(&mut pending),
                }
                let mut sec = Section::new(line[1..line.len() - 1].trim());
                sec.head = head;
                ini.sections.push(sec);
                continue;
            }
            if is_comment_or_blank(raw) || !line.contains('=') {
                pending.push(raw.to_string());
                continue;
            }
            let (k, v) = line.split_once('=').unwrap_or((line, ""));
            if ini.sections.is_empty() {
                ini.sections.push(Section::new(""));
            }
            let sec = ini.sections.last_mut().unwrap();
            let key = k.trim().to_string();
            let lower = key.to_ascii_lowercase();
            if !pending.is_empty() {
                sec.before.entry(lower.clone()).or_default().append(&mut pending);
            }
            let (value, comment) = split_inline_comment(v.trim());
            if !comment.is_empty() {
                sec.inline.entry(lower).or_insert_with(|| comment.to_string());
            }
            sec.entries.push((key, value.to_string()));
        }
        match ini.sections.last_mut() {
            Some(last) => last.tail.append(&mut pending),
            None => ini.header.append(&mut pending),
        }
        ini
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let push_line = |out: &mut String, l: &str| {
            out.push_str(l);
            out.push('\n');
        };
        for l in &self.header {
            push_line(&mut out, l);
        }
        for section in &self.sections {
            for l in &section.head {
                push_line(&mut out, l);
            }
            if !section.name.is_empty() {
                out.push('[');
                out.push_str(&section.name);
                out.push_str("]\n");
            }
            let mut seen: Vec<String> = Vec::new();
            for (k, v) in &section.entries {
                let lower = k.to_ascii_lowercase();
                let first = !seen.contains(&lower);
                if first {
                    for l in section.before.get(&lower).into_iter().flatten() {
                        push_line(&mut out, l);
                    }
                }
                out.push_str(k);
                out.push('=');
                out.push_str(v);
                if first {
                    if let Some(c) = section.inline.get(&lower) {
                        out.push_str(c);
                    }
                    seen.push(lower);
                }
                out.push('\n');
            }
            for l in &section.tail {
                push_line(&mut out, l);
            }
            if section.tail.last().map(|l| !l.trim().is_empty()).unwrap_or(true) {
                out.push('\n');
            }
        }
        out
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn section_mut(&mut self, name: &str) -> &mut Section {
        if let Some(i) = self
            .sections
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
        {
            &mut self.sections[i]
        } else {
            self.sections.push(Section::new(name));
            self.sections.last_mut().unwrap()
        }
    }

    pub fn has_section(&self, name: &str) -> bool {
        self.section(name).is_some()
    }

    pub fn remove_section(&mut self, name: &str) {
        self.sections.retain(|s| !s.name.eq_ignore_ascii_case(name));
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section).and_then(|s| s.get(key))
    }

    pub fn get_or<T: std::str::FromStr>(&self, section: &str, key: &str, default: T) -> T {
        self.get(section, key)
            .and_then(|v| v.trim().parse::<T>().ok())
            .unwrap_or(default)
    }

    /// `1`, `true`, `yes`, `on` (hoofdletterongevoelig) is aan; `0`, `false`, `no`, `off` is uit.
    pub fn get_bool(&self, section: &str, key: &str, default: bool) -> bool {
        let Some(v) = self.get(section, key).map(str::trim) else {
            return default;
        };
        let is = |words: &[&str]| words.iter().any(|w| v.eq_ignore_ascii_case(w));
        if is(&["1", "true", "yes", "on"]) {
            true
        } else if is(&["0", "false", "no", "off"]) {
            false
        } else {
            default
        }
    }

    pub fn set(&mut self, section: &str, key: &str, value: impl Into<String>) {
        self.section_mut(section).set(key, value);
    }

    pub fn set_bool(&mut self, section: &str, key: &str, value: bool) {
        self.set(section, key, if value { "1" } else { "0" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keeps_order_and_values() {
        let text = "[SERVER]\nNAME=Test x:abc\nTCP_PORT=9600\n\n[WEATHER_0]\nGRAPHICS=3_clear\n";
        let mut ini = Ini::parse(text);
        assert_eq!(ini.get("server", "name"), Some("Test x:abc"));
        ini.set("SERVER", "TCP_PORT", "9700");
        ini.set("SERVER", "NEW_KEY", "1");
        let out = ini.to_text();
        assert!(out.contains("TCP_PORT=9700"));
        assert!(out.find("NAME=").unwrap() < out.find("NEW_KEY=").unwrap());
        assert!(out.contains("[WEATHER_0]\nGRAPHICS=3_clear"));
    }

    #[test]
    fn parse_details() {
        let text = "\u{feff}; kop\nTOP=1\n# hash\n[ SERVER ]\n  NAME = A = B  \nNO_EQUALS_LINE\nX=1 ; inline\nx=2\n[server]\nY=3\n";
        let ini = Ini::parse(text);
        // Keys vóór de eerste sectie komen in een naamloze sectie.
        assert_eq!(ini.sections[0].name, "");
        assert_eq!(ini.get("", "TOP"), Some("1"));
        // Sectienaam en key/waarde worden getrimd; alleen de eerste '=' splitst.
        assert_eq!(ini.get("SERVER", "NAME"), Some("A = B"));
        // Commentaar achter een waarde hoort niet bij de waarde.
        assert_eq!(ini.get("SERVER", "X"), Some("1"));
        // Dubbele key en dubbele sectie: de eerste wint bij lezen, beide blijven bestaan.
        assert_eq!(ini.section("SERVER").unwrap().entries.len(), 3);
        assert_eq!(ini.get("server", "x"), Some("1"));
        assert_eq!(ini.sections.len(), 3);
        assert_eq!(ini.get("SERVER", "Y"), None);
        // Commentaar, regels zonder '=' en commentaar achter de waarde blijven staan;
        // commentaar direct boven een kop blijft boven die kop. De naamloze sectie krijgt geen kop.
        let out = ini.to_text();
        assert_eq!(
            out,
            "; kop\nTOP=1\n\n# hash\n[SERVER]\nNAME=A = B\nNO_EQUALS_LINE\nX=1 ; inline\nx=2\n\n[server]\nY=3\n\n"
        );
        assert!(!out.contains('\u{feff}'));
        // Opnieuw inlezen geeft dezelfde tekst.
        assert_eq!(Ini::parse(&out).to_text(), out);
    }

    #[test]
    fn comments_and_blank_lines_survive_edits() {
        let text = "; Kop van het bestand\n\n; over SERVER\n[SERVER]\n; naam\nNAME=x ; inline uitleg\nCARS=a;b\n\n\n; over practice\n[PRACTICE]\nTIME=10\n# slot\n";
        let mut ini = Ini::parse(text);
        assert_eq!(ini.to_text(), text.replace("TIME=10\n# slot\n", "TIME=10\n# slot\n\n"));
        assert_eq!(ini.get("SERVER", "CARS"), Some("a;b"));
        assert_eq!(ini.get("SERVER", "NAME"), Some("x"));
        ini.set("SERVER", "NAME", "nieuw");
        ini.set("SERVER", "NEW", "1");
        ini.set("EXTRA", "A", "2");
        let out = ini.to_text();
        assert_eq!(
            out,
            "; Kop van het bestand\n\n; over SERVER\n[SERVER]\n; naam\nNAME=nieuw ; inline uitleg\nCARS=a;b\nNEW=1\n\n\n\
             ; over practice\n[PRACTICE]\nTIME=10\n# slot\n\n[EXTRA]\nA=2\n\n"
        );
        // Stabiel: nogmaals lezen en schrijven verandert niets.
        assert_eq!(Ini::parse(&out).to_text(), out);
        // Een verwijderde sectie neemt haar commentaar mee.
        ini.remove_section("PRACTICE");
        assert!(!ini.to_text().contains("over practice"));
    }

    #[test]
    fn set_and_remove() {
        let mut ini = Ini::parse("[A]\nK=1\nk=2\n");
        ini.set("a", "K", "9");
        assert_eq!(ini.to_text(), "[A]\nK=9\nk=2\n\n");
        // Nieuwe sectie achteraan, met de gegeven schrijfwijze.
        ini.set("New", "Key", "v");
        assert_eq!(ini.sections.last().unwrap().name, "New");
        assert!(ini.has_section("NEW"));
        ini.remove_section("new");
        assert!(!ini.has_section("New"));
        ini.set_bool("A", "B", true);
        ini.set_bool("A", "C", false);
        assert_eq!(ini.get("A", "B"), Some("1"));
        assert_eq!(ini.get("A", "C"), Some("0"));
    }

    #[test]
    fn typed_getters() {
        let ini = Ini::parse(
            "[S]\nT1=1\nT2=true\nT3=TRUE\nT4=True\nT5=yes\nT6=On\nF1=0\nF2=false\nF3=No\nF4=OFF\nN= 42 \nBAD=4x\nF=1.5\nX=maybe\n",
        );
        for k in ["T1", "T2", "T3", "T4", "T5", "T6"] {
            assert!(ini.get_bool("S", k, false), "{k}");
        }
        for k in ["F1", "F2", "F3", "F4"] {
            assert!(!ini.get_bool("S", k, true), "{k}");
        }
        assert!(ini.get_bool("S", "X", true) && !ini.get_bool("S", "X", false));
        assert!(ini.get_bool("S", "MISSING", true));
        assert_eq!(ini.get_or::<u32>("S", "N", 0), 42);
        assert_eq!(ini.get_or::<u32>("S", "BAD", 7), 7);
        assert_eq!(ini.get_or::<u32>("S", "F", 7), 7);
        assert_eq!(ini.get_or::<f32>("S", "F", 0.0), 1.5);
        assert_eq!(ini.get_or::<i32>("NOPE", "N", -1), -1);
    }
}
