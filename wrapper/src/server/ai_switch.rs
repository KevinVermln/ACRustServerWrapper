//! Eén schakelaar voor AI aan of uit.
//!
//! AI uit: `EnableAi: false`, alle AI-slots worden spelersslots en de RubberbandPlugin gaat uit.
//! Welke slots AI waren (en of de plugin aan stond) komt in `cfg/wrapper_ai_off.json`,
//! zodat AI aan precies de oude indeling terugzet.

use crate::server::plugins::{self, RUBBERBAND};
use crate::server::{AiMode, ServerFiles};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Bestandsnaam in `cfg/`. AssettoServer leest het niet; alleen de wrapper.
pub const MEMORY_FILE: &str = "wrapper_ai_off.json";

/// Wat AI uit heeft weggezet.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct AiOffMemory {
    /// Slotnummer en AI-modus (`fixed` of `auto`).
    pub slots: Vec<(usize, String)>,
    /// Stond de RubberbandPlugin aan?
    pub rubberband: bool,
}

pub fn load_memory(cfg: &Path) -> Option<AiOffMemory> {
    let text = std::fs::read_to_string(cfg.join(MEMORY_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Schrijft het geheugen, of haalt het bestand weg als er niets te onthouden is.
pub fn save_memory(cfg: &Path, memory: Option<&AiOffMemory>) -> Result<(), String> {
    let path = cfg.join(MEMORY_FILE);
    match memory {
        Some(m) => {
            let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
        }
        None if path.is_file() => std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display())),
        None => Ok(()),
    }
}

pub fn ai_count(f: &ServerFiles) -> usize {
    f.entries.iter().filter(|e| e.ai != AiMode::None).count()
}

/// AI uit: alleen spelers. Onthoudt wat er stond.
pub fn turn_off(f: &mut ServerFiles) {
    if !f.ai.enable_ai && ai_count(f) == 0 {
        return;
    }
    let slots: Vec<(usize, String)> = f
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.ai != AiMode::None)
        .map(|(i, e)| (i, e.ai.as_ini().to_string()))
        .collect();
    let rubberband = plugins::is_enabled(f, RUBBERBAND);
    for e in &mut f.entries {
        e.ai = AiMode::None;
    }
    if rubberband {
        plugins::set_enabled(f, RUBBERBAND, false);
    }
    f.ai.enable_ai = false;
    // Een tweede keer uitzetten mag het eerdere geheugen niet wissen.
    if !slots.is_empty() || f.ai_off.is_none() {
        f.ai_off = Some(AiOffMemory { slots, rubberband });
    }
}

/// AI aan: zet de onthouden indeling terug, of maakt de helft van de slots AI als er niets bekend is.
pub fn turn_on(f: &mut ServerFiles) {
    f.ai.enable_ai = true;
    if let Some(m) = f.ai_off.take() {
        for (i, mode) in &m.slots {
            if let Some(e) = f.entries.get_mut(*i) {
                e.ai = if mode == "auto" { AiMode::Auto } else { AiMode::Fixed };
            }
        }
        if m.rubberband && plugins::is_installed(&f.folder, RUBBERBAND) {
            plugins::set_enabled(f, RUBBERBAND, true);
        }
    }
    if ai_count(f) == 0 && !f.entries.is_empty() {
        set_ai_count(f, (f.entries.len() / 2).max(1));
    }
}

/// Zet het aantal AI-slots. Erbij: de laatste spelersslots worden `fixed`. Eraf: de laatste AI-slots worden spelersslots.
pub fn set_ai_count(f: &mut ServerFiles, n: usize) {
    let n = n.min(f.entries.len());
    let mut cur = ai_count(f);
    for e in f.entries.iter_mut().rev() {
        if cur >= n {
            break;
        }
        if e.ai == AiMode::None {
            e.ai = AiMode::Fixed;
            cur += 1;
        }
    }
    for e in f.entries.iter_mut().rev() {
        if cur <= n {
            break;
        }
        if e.ai != AiMode::None {
            e.ai = AiMode::None;
            cur -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::EntrySlot;

    fn files(modes: &[AiMode]) -> ServerFiles {
        let mut f = ServerFiles::new_default(Path::new("does-not-exist"), "s", "t", "");
        f.entries = modes.iter().map(|m| EntrySlot::new("car", "", *m)).collect();
        f.ai.enable_ai = modes.iter().any(|m| *m != AiMode::None);
        f
    }

    fn modes(f: &ServerFiles) -> Vec<AiMode> {
        f.entries.iter().map(|e| e.ai).collect()
    }

    #[test]
    fn off_and_on_restores_the_same_slots() {
        use AiMode::*;
        let mut f = files(&[None, Fixed, None, Auto]);
        plugins::set_enabled(&mut f, RUBBERBAND, true);
        turn_off(&mut f);
        assert_eq!(modes(&f), vec![None, None, None, None]);
        assert!(!f.ai.enable_ai);
        assert!(!plugins::is_enabled(&f, RUBBERBAND));
        assert_eq!(f.ai_off.as_ref().unwrap().slots, vec![(1, "fixed".into()), (3, "auto".into())]);
        // Twee keer uit wist het geheugen niet.
        turn_off(&mut f);
        assert_eq!(f.ai_off.as_ref().unwrap().slots.len(), 2);
        turn_on(&mut f);
        assert_eq!(modes(&f), vec![None, Fixed, None, Auto]);
        assert!(f.ai.enable_ai && f.ai_off.is_none());
    }

    #[test]
    fn on_without_memory_makes_half_ai() {
        let mut f = files(&[AiMode::None; 5]);
        turn_on(&mut f);
        assert_eq!(ai_count(&f), 2);
        assert_eq!(f.entries[4].ai, AiMode::Fixed);
        assert_eq!(f.entries[0].ai, AiMode::None);
    }

    #[test]
    fn set_count_grows_and_shrinks_from_the_end() {
        use AiMode::*;
        let mut f = files(&[None, None, Auto, None]);
        set_ai_count(&mut f, 3);
        assert_eq!(modes(&f), vec![None, Fixed, Auto, Fixed]);
        set_ai_count(&mut f, 1);
        assert_eq!(modes(&f), vec![None, Fixed, None, None]);
        set_ai_count(&mut f, 99);
        assert_eq!(ai_count(&f), 4);
    }

    #[test]
    fn memory_file_round_trip_and_cleanup() {
        let dir = std::env::temp_dir().join(format!("acwrap_ai_switch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m = AiOffMemory { slots: vec![(2, "fixed".into())], rubberband: true };
        save_memory(&dir, Some(&m)).unwrap();
        assert_eq!(load_memory(&dir), Some(m));
        save_memory(&dir, Option::None).unwrap();
        assert!(!dir.join(MEMORY_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
