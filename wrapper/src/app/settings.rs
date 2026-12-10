//! Instellingen van de wrapper zelf (wrapper_settings.json).

use crate::content::ac_content::default_ac_folder;
use crate::app::WrapperApp;
use crate::server::provision;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AppSettings {
    pub ac_folder: String,
    /// Map met AssettoServer.exe + dll's + plugins die naar nieuwe servers gekopieerd wordt.
    pub template_folder: String,
    /// Standaard bovenliggende map voor nieuwe servers.
    pub servers_root: String,
    pub copy_track_kn5: bool,
    /// Content naar servers als hardlink plaatsen in plaats van kopiëren (geen dubbele bestanden).
    pub link_content: bool,
    pub servers: Vec<ServerRef>,
    pub dark_mode: bool,
    /// Uploaddienst voor downloadlinks (catbox.moe, Dropbox).
    pub share: crate::content::content_share::ShareSettings,
    /// Karakter van de Rubberband-AI (persoonlijkheid, per soort auto en per model), voor alle servers.
    pub ai_character: crate::ai::character::AiCharacter,
    /// Taal van de schermteksten; bij een nieuw bestand de taal van Windows.
    pub language: crate::i18n::Lang,
    /// Bij het starten op GitHub kijken of er een nieuwere wrapper is.
    pub check_updates: bool,
    /// Versie waarvoor de gebruiker "Deze versie overslaan" koos.
    pub skipped_version: String,
}

/// Eén server in de lijst. Ontbrekende velden worden leeg, zodat één kapotte regel niet het hele bestand onbruikbaar maakt.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct ServerRef {
    pub name: String,
    pub folder: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        let template = provision::find_template_folder();
        let servers_root = template
            .as_ref()
            .map(|t| t.join("servers").to_string_lossy().to_string())
            .unwrap_or_default();
        Self {
            ac_folder: default_ac_folder(),
            template_folder: template
                .map(|t| t.to_string_lossy().to_string())
                .unwrap_or_default(),
            servers_root,
            copy_track_kn5: true,
            link_content: false,
            servers: Vec::new(),
            dark_mode: true,
            share: Default::default(),
            ai_character: Default::default(),
            language: Default::default(),
            check_updates: true,
            skipped_version: String::new(),
        }
    }
}

impl AppSettings {
    /// Leest wrapper_settings.json; bij een ontbrekend of onleesbaar bestand de standaardwaarden.
    /// Is het bestand er wel maar onleesbaar, dan komt er eerst een kopie naast (`.bak`), zodat
    /// het volgende opslaan de oude instellingen niet ongemerkt wegschrijft. Geeft dan ook een melding terug.
    pub(crate) fn load(path: &Path) -> (Self, Option<String>) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return (Self::default(), None);
        };
        match serde_json::from_str(&text) {
            Ok(s) => (s, None),
            Err(e) => {
                let warn = match backup_unreadable(path) {
                    Ok(bak) => format!(
                        "{} kon niet gelezen worden ({e}); standaardinstellingen gebruikt. Het oude bestand staat in {}.",
                        path.display(),
                        bak.display()
                    ),
                    Err(be) => format!(
                        "{} kon niet gelezen worden ({e}) en er kon geen reservekopie gemaakt worden ({be}).",
                        path.display()
                    ),
                };
                (Self::default(), Some(warn))
            }
        }
    }
}

/// Kopieert `path` naar `<naam>.bak`, of `<naam>.<tijdstempel>.bak` als die al bestaat.
fn backup_unreadable(path: &Path) -> std::io::Result<std::path::PathBuf> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut bak = path.with_file_name(format!("{name}.bak"));
    if bak.exists() {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut n = 0;
        loop {
            let suffix = if n == 0 { String::new() } else { format!("_{n}") };
            bak = path.with_file_name(format!("{name}.{secs}{suffix}.bak"));
            if !bak.exists() {
                break;
            }
            n += 1;
        }
    }
    std::fs::copy(path, &bak)?;
    Ok(bak)
}

impl WrapperApp {
    pub(crate) fn save_settings(&mut self) {
        self.settings.servers = self
            .servers
            .iter()
            .map(|s| ServerRef {
                name: s.name.clone(),
                folder: s.folder.to_string_lossy().to_string(),
            })
            .collect();
        match serde_json::to_string_pretty(&self.settings) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&self.settings_path, text) {
                    self.err(format!("Instellingen opslaan mislukt: {e}"));
                }
            }
            Err(e) => self.err(format!("Instellingen opslaan mislukt: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_settings_roundtrip_and_defaults() {
        let mut s = AppSettings {
            ac_folder: "C:\\AC".into(),
            template_folder: "C:\\T".into(),
            servers_root: "C:\\S".into(),
            copy_track_kn5: false,
            link_content: true,
            servers: vec![ServerRef { name: "A".into(), folder: "C:\\S\\A".into() }],
            dark_mode: false,
            share: Default::default(),
            ai_character: Default::default(),
            language: Default::default(),
            check_updates: false,
            skipped_version: "0.6.5".into(),
        };
        s.ai_character.set_model("bmw_m3_e30_dtm", Some(crate::ai::character::Character::new(0.3, -0.1, 2.0)));
        s.share.provider = crate::content::content_share::Provider::Dropbox;
        s.share.port = 9000;
        s.share.public_host = "my.ddns".into();
        let text = serde_json::to_string_pretty(&s).unwrap();
        // Veldnamen staan zo in wrapper_settings.json; hernoemen breekt oude bestanden.
        for key in [
            "ac_folder", "template_folder", "servers_root", "copy_track_kn5", "link_content", "servers", "dark_mode",
            "share", "provider", "catbox_userhash", "dropbox_app_key", "dropbox_refresh_token", "port", "public_host",
            "ai_character", "personality_spread", "aggression_multiplier", "driver_types", "categories", "models",
            "Race", "Street", "Drift", "Vintage", "bmw_m3_e30_dtm", "check_updates", "skipped_version",
        ] {
            assert!(text.contains(&format!("\"{key}\"")), "{key} ontbreekt in {text}");
        }
        assert!(text.contains("\"Dropbox\""));
        let back: AppSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_string_pretty(&back).unwrap(), text);
    }

    #[test]
    fn app_settings_old_file_still_loads() {
        // Oud bestand: zonder link_content, dark_mode en share, met een onbekend veld.
        let old = r#"{"ac_folder":"D:\\AC","template_folder":"","servers_root":"","copy_track_kn5":false,
            "servers":[{"name":"A","folder":"D:\\srv\\A"}],"removed_option":1}"#;
        let s: AppSettings = serde_json::from_str(old).unwrap();
        assert_eq!(s.ac_folder, "D:\\AC");
        assert!(!s.copy_track_kn5);
        assert!(!s.link_content);
        assert!(s.dark_mode);
        assert!(s.check_updates, "oude bestanden checken standaard op updates");
        assert_eq!(s.servers.len(), 1);
        assert_eq!(s.servers[0].folder, "D:\\srv\\A");
        assert_eq!(s.share.provider, crate::content::content_share::Provider::None);
        assert_eq!(s.share.port(), crate::content::content_share::DEFAULT_PORT);
        assert_eq!(s.ai_character, crate::ai::character::AiCharacter::default());
        // Leeg object geeft de standaardwaarden.
        let s: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(s.copy_track_kn5 && !s.link_content && s.dark_mode && s.servers.is_empty());
        // Een server met een ontbrekend veld breekt het bestand niet.
        let s: AppSettings = serde_json::from_str(r#"{"servers":[{"name":"A"},{"folder":"F"}]}"#).unwrap();
        assert_eq!((s.servers[0].name.as_str(), s.servers[0].folder.as_str()), ("A", ""));
        assert_eq!((s.servers[1].name.as_str(), s.servers[1].folder.as_str()), ("", "F"));
    }

    #[test]
    fn load_from_file() {
        let t = crate::test_util::TempDir::new("settings_load");
        let p = t.join("wrapper_settings.json");
        // Ontbrekend bestand: standaardwaarden zonder waarschuwing.
        let (s, warn) = AppSettings::load(&p);
        assert!(s.servers.is_empty() && warn.is_none());
        crate::test_util::write(&p, r#"{"servers":[{"name":"A","folder":"X"}],"dark_mode":false}"#);
        let (s, warn) = AppSettings::load(&p);
        assert_eq!(s.servers[0].name, "A");
        assert!(!s.dark_mode && warn.is_none());
        assert!(!t.join("wrapper_settings.json.bak").exists());
    }

    #[test]
    fn unreadable_file_is_backed_up_before_defaults() {
        let t = crate::test_util::TempDir::new("settings_bak");
        let p = t.join("wrapper_settings.json");
        crate::test_util::write(&p, "{kapot");
        let (s, warn) = AppSettings::load(&p);
        assert!(s.servers.is_empty() && s.dark_mode);
        let bak = t.join("wrapper_settings.json.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "{kapot");
        assert!(warn.unwrap().contains("wrapper_settings.json.bak"));
        // Bestaat .bak al, dan een naam met tijdstempel; de oude .bak blijft staan.
        crate::test_util::write(&p, "{nog kapot");
        let (_, warn) = AppSettings::load(&p);
        let warn = warn.unwrap();
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "{kapot");
        let names: Vec<String> = crate::test_util::files(t.path());
        let stamped: Vec<&String> = names.iter().filter(|n| n.starts_with("wrapper_settings.json.") && n.ends_with(".bak") && n.as_str() != "wrapper_settings.json.bak").collect();
        assert_eq!(stamped.len(), 1, "{names:?}");
        assert!(warn.contains(stamped[0].as_str()), "{warn}");
        assert_eq!(std::fs::read_to_string(t.join(stamped[0])).unwrap(), "{nog kapot");
    }
}
