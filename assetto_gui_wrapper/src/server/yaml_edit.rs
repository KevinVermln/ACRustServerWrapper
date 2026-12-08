//! Regelgebaseerd lezen en aanpassen van scalars in extra_cfg.yml.
//! Een volledige YAML-parser zou het commentaar uit het bestand gooien;
//! deze aanpak laat alles staan en vervangt alleen de betreffende regel.

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_content(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with('#')
}

fn key_of(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with('-') {
        return None;
    }
    let (k, _) = t.split_once(':')?;
    Some(k.trim())
}

/// Zoekt `key` op het inspringniveau van het blok `[start, end)`.
fn find_in(lines: &[String], start: usize, end: usize, key: &str) -> Option<usize> {
    let block_indent = lines[start..end]
        .iter()
        .find(|l| is_content(l))
        .map(|l| indent_of(l))?;
    (start..end).find(|&i| {
        let l = &lines[i];
        is_content(l) && indent_of(l) == block_indent && key_of(l) == Some(key)
    })
}

/// Eerste regel na het blok dat bij regel `idx` hoort.
fn block_end(lines: &[String], idx: usize) -> usize {
    let ind = indent_of(&lines[idx]);
    let mut j = idx + 1;
    while j < lines.len() {
        let l = &lines[j];
        if is_content(l) {
            let li = indent_of(l);
            let same_level_list = li == ind && l.trim_start().starts_with('-');
            if li <= ind && !same_level_list {
                break;
            }
        }
        j += 1;
    }
    // Commentaar direct voor de volgende key hoort bij die key.
    while j > idx + 1 && !is_content(&lines[j - 1]) {
        j -= 1;
    }
    j
}

/// Alles na de eerste `:` van een regel.
fn after_colon(line: &str) -> &str {
    line.trim_start().split_once(':').map(|(_, v)| v).unwrap_or("")
}

/// Leest een scalar: (waarde, rest van de regel erna, bijv. `  # uitleg`).
/// Enkele quotes: `''` is een quote. Dubbele quotes: backslash-escapes.
/// Zonder quotes is ` #` (witruimte + #) het begin van commentaar.
fn parse_scalar(v: &str) -> (String, &str) {
    let v = v.trim_start();
    let mut chars = v.char_indices().peekable();
    match chars.next() {
        Some((_, '\'')) => {
            let mut out = String::new();
            while let Some((i, c)) = chars.next() {
                if c == '\'' {
                    if chars.peek().map(|(_, n)| *n) == Some('\'') {
                        chars.next();
                        out.push('\'');
                    } else {
                        return (out, v[i + 1..].trim_end());
                    }
                } else {
                    out.push(c);
                }
            }
        }
        Some((_, '"')) => {
            let mut out = String::new();
            while let Some((i, c)) = chars.next() {
                match c {
                    '\\' => match chars.next().map(|(_, n)| n) {
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some(o) => {
                            out.push('\\');
                            out.push(o);
                        }
                        None => out.push('\\'),
                    },
                    '"' => return (out, v[i + 1..].trim_end()),
                    c => out.push(c),
                }
            }
        }
        _ => {}
    }
    // Zonder (afgesloten) quotes.
    let bytes = v.as_bytes();
    let cut = v
        .char_indices()
        .find(|&(i, c)| c == '#' && i > 0 && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t'))
        .map(|(i, _)| i)
        .unwrap_or(v.len());
    let value = v[..cut].trim_end();
    (value.to_string(), v[value.len()..].trim_end())
}

fn raw_value(line: &str) -> String {
    parse_scalar(after_colon(line)).0
}

/// Commentaar achter de waarde van een regel (met de witruimte ervoor), of leeg.
fn trailing_comment(line: &str) -> &str {
    let rest = parse_scalar(after_colon(line)).1;
    if rest.trim_start().starts_with('#') {
        rest
    } else {
        ""
    }
}

/// Regeleinde en BOM van de oorspronkelijke tekst, zodat `set` die behoudt.
struct Style {
    bom: bool,
    crlf: bool,
}

impl Style {
    fn of(text: &str) -> Self {
        Self { bom: text.starts_with('\u{feff}'), crlf: text.contains("\r\n") }
    }
}

fn split_lines(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.to_string())
        .collect()
}

pub fn get(text: &str, path: &[&str]) -> Option<String> {
    let lines = split_lines(text);
    let (mut start, mut end) = (0, lines.len());
    for (depth, seg) in path.iter().enumerate() {
        if start >= end {
            return None;
        }
        let i = find_in(&lines, start, end, seg)?;
        if depth == path.len() - 1 {
            return Some(raw_value(&lines[i]));
        }
        start = i + 1;
        end = block_end(&lines, i);
    }
    None
}

pub fn get_parsed<T: std::str::FromStr>(text: &str, path: &[&str], default: T) -> T {
    get(text, path)
        .and_then(|v| v.parse::<T>().ok())
        .unwrap_or(default)
}

pub fn get_bool(text: &str, path: &[&str], default: bool) -> bool {
    match get(text, path).as_deref() {
        Some("true") | Some("True") => true,
        Some("false") | Some("False") => false,
        _ => default,
    }
}

/// Zet een scalar. `value` wordt letterlijk weggeschreven (gebruik `quote` voor strings).
pub fn set(text: &str, path: &[&str], value: &str) -> String {
    let style = Style::of(text);
    let mut lines = split_lines(text);
    let (mut start, mut end) = (0, lines.len());
    let mut parent_indent: Option<usize> = None;

    for (depth, seg) in path.iter().enumerate() {
        let found = if start < end {
            find_in(&lines, start, end, seg)
        } else {
            None
        };
        match found {
            Some(i) if depth == path.len() - 1 => {
                let ind = indent_of(&lines[i]);
                let comment = trailing_comment(&lines[i]).to_string();
                lines[i] = format!("{}{}: {}{}", " ".repeat(ind), seg, value, comment);
                return join(lines, &style);
            }
            Some(i) => {
                parent_indent = Some(indent_of(&lines[i]));
                start = i + 1;
                end = block_end(&lines, i);
            }
            None => {
                // Ontbrekende keys toevoegen aan het einde van het huidige blok.
                let base = if start < end {
                    lines[start..end]
                        .iter()
                        .find(|l| is_content(l))
                        .map(|l| indent_of(l))
                } else {
                    None
                }
                .unwrap_or_else(|| parent_indent.map(|p| p + 2).unwrap_or(0));
                let mut new_lines = Vec::new();
                for (k, rest) in path[depth..].iter().enumerate() {
                    let pad = " ".repeat(base + k * 2);
                    if depth + k == path.len() - 1 {
                        new_lines.push(format!("{}{}: {}", pad, rest, value));
                    } else {
                        new_lines.push(format!("{}{}:", pad, rest));
                    }
                }
                let at = end.min(lines.len());
                for (n, l) in new_lines.into_iter().enumerate() {
                    lines.insert(at + n, l);
                }
                return join(lines, &style);
            }
        }
    }
    join(lines, &style)
}

fn join(lines: Vec<String>, style: &Style) -> String {
    let nl = if style.crlf { "\r\n" } else { "\n" };
    let mut s = String::new();
    if style.bom {
        s.push('\u{feff}');
    }
    s.push_str(&lines.join(nl));
    s.push_str(nl);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# comment\nEnableAi: false\nEnablePlugins: []\nIgnoreConfigurationErrors:\n  MissingCarChecksums: false\nAiParams:\n  # radius\n  PlayerRadiusMeters: 200\n  CarSpecificOverrides:\n  - Model: x\n    MaxSpeedKph: 1\n  MaxPlayerCount: 0\n  TyreDiameterMeters: 0.65\n";

    #[test]
    fn get_values() {
        assert!(!get_bool(SAMPLE, &["EnableAi"], true));
        assert_eq!(get(SAMPLE, &["AiParams", "MaxPlayerCount"]).as_deref(), Some("0"));
        assert_eq!(get(SAMPLE, &["AiParams", "MaxSpeedKph"]), None);
        assert_eq!(get(SAMPLE, &["AiParams", "TyreDiameterMeters"]).as_deref(), Some("0.65"));
    }

    #[test]
    fn set_existing_and_new() {
        let t = set(SAMPLE, &["EnableAi"], "true");
        let t = set(&t, &["AiParams", "MaxPlayerCount"], "8");
        let t = set(&t, &["AiParams", "MaxSpeedKph"], "90");
        let t = set(&t, &["NewTop"], "1");
        let t = set(&t, &["Brand", "New"], "2");
        assert!(get_bool(&t, &["EnableAi"], false));
        assert_eq!(get(&t, &["AiParams", "MaxPlayerCount"]).as_deref(), Some("8"));
        assert_eq!(get(&t, &["AiParams", "MaxSpeedKph"]).as_deref(), Some("90"));
        assert_eq!(get(&t, &["NewTop"]).as_deref(), Some("1"));
        assert_eq!(get(&t, &["Brand", "New"]).as_deref(), Some("2"));
        assert!(t.contains("# radius"));
        assert!(t.contains("    MaxSpeedKph: 1"));
        assert!(t.contains("  MaxSpeedKph: 90"));
    }

    #[test]
    fn set_in_empty_text() {
        let t = set("", &["AiParams", "MaxPlayerCount"], "4");
        assert_eq!(t, "AiParams:\n  MaxPlayerCount: 4\n");
    }

    #[test]
    fn set_keeps_everything_else_byte_for_byte() {
        let t = set(SAMPLE, &["AiParams", "MaxPlayerCount"], "8");
        assert_eq!(t, SAMPLE.replace("MaxPlayerCount: 0", "MaxPlayerCount: 8"));
        // Zelfde waarde: tekst blijft gelijk.
        assert_eq!(set(SAMPLE, &["EnableAi"], "false"), SAMPLE);
    }

    #[test]
    fn quoted_values_and_comments() {
        let t = "A: 'it''s'\nB: \"dq\"\nC: 5 # uitleg\nD: ''\nE:\nF: True\nG: yes\nH: \"it''s \\\"q\\\" \\\\n\\n\"\nI: 'a # b' # echt\nJ: a#b\nK: \"x\"   # c\nL: 'open\n";
        assert_eq!(get(t, &["A"]).as_deref(), Some("it's"));
        assert_eq!(get(t, &["B"]).as_deref(), Some("dq"));
        assert_eq!(get(t, &["D"]).as_deref(), Some(""));
        assert_eq!(get(t, &["E"]).as_deref(), Some(""));
        // Commentaar achter een waarde hoort niet bij de waarde.
        assert_eq!(get(t, &["C"]).as_deref(), Some("5"));
        assert_eq!(get_parsed(t, &["C"], 1), 5);
        assert!(get_bool(t, &["F"], false));
        assert!(!get_bool(t, &["G"], false));
        // Dubbele quotes: backslash-escapes, '' blijft ''.
        assert_eq!(get(t, &["H"]).as_deref(), Some("it''s \"q\" \\n\n"));
        // # binnen quotes of zonder spatie ervoor is geen commentaar.
        assert_eq!(get(t, &["I"]).as_deref(), Some("a # b"));
        assert_eq!(get(t, &["J"]).as_deref(), Some("a#b"));
        assert_eq!(get(t, &["K"]).as_deref(), Some("x"));
        // Niet afgesloten quote: letterlijk.
        assert_eq!(get(t, &["L"]).as_deref(), Some("'open"));
        // set houdt het commentaar erachter.
        assert_eq!(set(t, &["C"], "6").lines().nth(2), Some("C: 6 # uitleg"));
        assert_eq!(set(t, &["K"], "\"y\"").lines().nth(10), Some("K: \"y\"   # c"));
        assert_eq!(set(t, &["B"], "1").lines().nth(1), Some("B: 1"));
    }

    #[test]
    fn nested_lookup_and_insert() {
        let t = "Top:\n  Mid:\n    Leaf: 1\n  Other: 2\nNext: 3\n";
        assert_eq!(get(t, &["Top", "Mid", "Leaf"]).as_deref(), Some("1"));
        assert_eq!(get(t, &["Top", "Leaf"]), None);
        assert_eq!(get(t, &["Leaf"]), None);
        assert_eq!(get(t, &["Next"]).as_deref(), Some("3"));
        let t2 = set(t, &["Top", "Mid", "New"], "x");
        assert_eq!(t2, "Top:\n  Mid:\n    Leaf: 1\n    New: x\n  Other: 2\nNext: 3\n");
        let t3 = set(t, &["Top", "A", "B"], "y");
        assert_eq!(t3, "Top:\n  Mid:\n    Leaf: 1\n  Other: 2\n  A:\n    B: y\nNext: 3\n");
        // Commentaar vóór de volgende key blijft bij die key.
        let c = "A:\n  x: 1\n# over B\nB: 2\n";
        assert_eq!(set(c, &["A", "y"], "2"), "A:\n  x: 1\n  y: 2\n# over B\nB: 2\n");
    }

    #[test]
    fn bom_and_crlf() {
        let t = "\u{feff}A: 1\r\nB: 2\r\n";
        assert_eq!(get(t, &["A"]).as_deref(), Some("1"));
        // BOM en CRLF blijven staan, ook bij een nieuwe key.
        assert_eq!(set(t, &["B"], "3"), "\u{feff}A: 1\r\nB: 3\r\n");
        assert_eq!(set(t, &["N", "M"], "4"), "\u{feff}A: 1\r\nB: 2\r\nN:\r\n  M: 4\r\n");
        assert_eq!(set("A: 1\n", &["A"], "2"), "A: 2\n");
    }
}
