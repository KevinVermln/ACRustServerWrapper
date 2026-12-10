//! `AiParams.CarSpecificOverrides` in extra_cfg.yml lezen en schrijven: AI-instellingen per automodel.
//! Alleen de keys die de gebruiker zet, komen in het bestand; de rest volgt de algemene AiParams.

/// Eén override: het model plus de gezette keys (in volgorde) en eventueel de toegestane rijstroken.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarOverride {
    pub model: String,
    pub values: Vec<(String, String)>,
    /// `None` = niet gezet (alle rijstroken).
    pub lanes: Option<Vec<String>>,
}

/// Keys die een override mag hebben, met standaardwaarde en uitleg uit de referentie van AssettoServer.
pub fn known_keys() -> &'static [(String, String, String)] {
    static KEYS: std::sync::OnceLock<Vec<(String, String, String)>> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        let r = super::EXTRA_CFG_REFERENCE;
        let mut out = Vec::new();
        let mut comment = String::new();
        let mut inside = false;
        for line in r.lines() {
            if line.starts_with("  CarSpecificOverrides:") {
                inside = true;
                continue;
            }
            if !inside {
                continue;
            }
            let ind = line.len() - line.trim_start().len();
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if ind <= 2 && !t.starts_with('-') {
                break;
            }
            let t = t.trim_start_matches("- ").trim_start_matches('-').trim();
            if let Some(c) = t.strip_prefix('#') {
                comment = c.trim().to_string();
                continue;
            }
            if ind > 4 {
                continue;
            }
            if let Some((k, v)) = t.split_once(':') {
                let k = k.trim();
                if k != "Model" && k != "AllowedLanes" {
                    out.push((k.to_string(), v.trim().to_string(), std::mem::take(&mut comment)));
                }
            }
        }
        out
    })
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

/// Regelbereik [start, end) van het blok `  CarSpecificOverrides:` onder `AiParams:`.
fn block(lines: &[&str]) -> Option<(usize, usize)> {
    let ai = lines.iter().position(|l| l.trim_end() == "AiParams:" || l.starts_with("AiParams:"))?;
    let mut i = ai + 1;
    while i < lines.len() {
        let l = lines[i];
        let t = l.trim();
        if !t.is_empty() && !t.starts_with('#') && indent(l) == 0 {
            return None;
        }
        if indent(l) == 2 && t.starts_with("CarSpecificOverrides:") {
            let mut end = i + 1;
            while end < lines.len() {
                let le = lines[end];
                let te = le.trim();
                if te.is_empty() {
                    end += 1;
                    continue;
                }
                let ind = indent(le);
                // Commentaar op niveau 2 hoort bij de volgende key, niet meer bij dit blok.
                if ind < 2 || (ind == 2 && !te.starts_with('-')) {
                    break;
                }
                end += 1;
            }
            // Lege regels aan het eind niet meenemen.
            while end > i + 1 && lines[end - 1].trim().is_empty() {
                end -= 1;
            }
            return Some((i, end));
        }
        i += 1;
    }
    None
}

fn unquote(v: &str) -> String {
    let v = v.split(" #").next().unwrap_or(v).trim();
    if v.len() >= 2 && ((v.starts_with('\'') && v.ends_with('\'')) || (v.starts_with('"') && v.ends_with('"'))) {
        v[1..v.len() - 1].replace("''", "'")
    } else {
        v.to_string()
    }
}

pub fn read(text: &str) -> Vec<CarOverride> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((start, end)) = block(&lines) else { return Vec::new() };
    let mut out: Vec<CarOverride> = Vec::new();
    let mut in_lanes = false;
    for l in &lines[start + 1..end] {
        let ind = indent(l);
        let mut t = l.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if ind == 2 && t.starts_with('-') {
            out.push(CarOverride::default());
            in_lanes = false;
            t = t[1..].trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
        } else if in_lanes && ind == 4 && t.starts_with('-') {
            if let Some(o) = out.last_mut() {
                o.lanes.get_or_insert_with(Vec::new).push(unquote(t[1..].trim()));
            }
            continue;
        }
        let Some(o) = out.last_mut() else { continue };
        let Some((k, v)) = t.split_once(':') else { continue };
        let (k, v) = (k.trim(), v.trim());
        in_lanes = false;
        match k {
            "Model" => o.model = unquote(v),
            "AllowedLanes" => {
                in_lanes = true;
                let v = unquote(v);
                if let Some(list) = v.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    o.lanes = Some(list.split(',').map(|s| unquote(s.trim())).filter(|s| !s.is_empty()).collect());
                    in_lanes = false;
                } else {
                    o.lanes.get_or_insert_with(Vec::new);
                }
            }
            _ => o.values.push((k.to_string(), unquote(v))),
        }
    }
    out
}

fn quote(v: &str) -> String {
    let plain = !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) && !matches!(v, "true" | "false" | "null" | "~");
    if plain {
        v.to_string()
    } else {
        format!("'{}'", v.replace('\'', "''"))
    }
}

fn render(list: &[CarOverride]) -> String {
    if list.is_empty() {
        return "  CarSpecificOverrides: []".into();
    }
    let mut s = String::from("  CarSpecificOverrides:");
    for o in list {
        s += &format!("\n  - Model: {}", quote(&o.model));
        for (k, v) in &o.values {
            s += &format!("\n    {k}: {v}");
        }
        if let Some(lanes) = &o.lanes {
            if lanes.is_empty() {
                s += "\n    AllowedLanes: []";
            } else {
                s += "\n    AllowedLanes:";
                for l in lanes {
                    s += &format!("\n    - {l}");
                }
            }
        }
    }
    s
}

/// Vervangt het hele blok (of voegt het toe onder AiParams).
pub fn write(text: &str, list: &[CarOverride]) -> String {
    let mut text = text.to_string();
    if block(&text.lines().collect::<Vec<_>>()).is_none() {
        text = super::yaml_edit::set(&text, &["AiParams", "CarSpecificOverrides"], "[]");
    }
    let lines: Vec<&str> = text.lines().collect();
    let Some((start, end)) = block(&lines) else { return text };
    let mut out: Vec<String> = lines[..start].iter().map(|s| s.to_string()).collect();
    out.push(render(list));
    out.extend(lines[end..].iter().map(|s| s.to_string()));
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_example_and_known_keys() {
        let list = read(super::super::EXTRA_CFG_REFERENCE);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model, "my_car_model");
        assert_eq!(list[0].lanes.as_deref(), Some(&["Left".to_string(), "Middle".into(), "Right".into()][..]));
        assert!(list[0].values.iter().any(|(k, v)| k == "CorneringSpeedFactor" && v == "0.5"));
        let keys = known_keys();
        assert!(keys.len() >= 20, "{}", keys.len());
        let (_, def, help) = keys.iter().find(|(k, _, _)| k == "EngineMaxRpm").unwrap();
        assert_eq!(def, "3000");
        assert!(help.contains("RPM"));
    }

    #[test]
    fn write_round_trips_and_keeps_neighbours() {
        let text = "EnableAi: true\nAiParams:\n  MaxSpeedKph: 80\n  # Override some settings\n  CarSpecificOverrides:\n  - Model: old\n    EngineMaxRpm: 1\n  # Default dec\n  DefaultDeceleration: 8.5\nOther: 1\n";
        let list = vec![
            CarOverride { model: "ks_mazda_mx5_cup".into(), values: vec![("CorneringSpeedFactor".into(), "0.9".into())], lanes: None },
            CarOverride { model: "my car".into(), values: vec![], lanes: Some(vec!["Left".into()]) },
        ];
        let out = write(text, &list);
        assert_eq!(read(&out), list);
        assert!(out.contains("  # Default dec\n  DefaultDeceleration: 8.5\nOther: 1\n"));
        assert!(out.contains("- Model: 'my car'"));
        let empty = write(&out, &[]);
        assert!(empty.contains("  CarSpecificOverrides: []\n"));
        assert!(read(&empty).is_empty());
    }

    #[test]
    fn write_adds_block_when_missing() {
        let out = write("AiParams:\n  MaxSpeedKph: 80\n", &[CarOverride { model: "a".into(), ..Default::default() }]);
        assert_eq!(read(&out).len(), 1);
        assert!(out.contains("  MaxSpeedKph: 80"));
    }
}
