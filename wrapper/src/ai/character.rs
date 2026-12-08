//! Globaal AI-karakter (wrapper_settings.json): persoonlijkheid van de coureurs, per autocategorie en
//! per automodel. Geldt voor elke server; de rest van de Rubberband-instellingen blijft per server.
//! De wrapper schrijft het bij het openen van de tab en bij Start naar de plugin-config van de server
//! (`PersonalitySpread`, `AggressionMultiplier`, `DriverTypes` en per auto `Category`, `AggressionOffset`,
//! `CautionOffset`, `SkillOffsetPercent`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Afwijking van het karakter voor coureurs in een bepaalde auto, bovenop de moeilijkheid.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Character {
    /// -0,5..0,5, opgeteld bij het agressie-midden
    pub aggression: f32,
    /// -0,5..0,5, opgeteld bij het voorzichtigheid-midden
    pub caution: f32,
    /// -10..10 %, tempo-afwijking
    pub skill_pct: f32,
}

impl Character {
    pub const fn new(aggression: f32, caution: f32, skill_pct: f32) -> Self {
        Self { aggression, caution, skill_pct }
    }

    pub fn clamped(self) -> Self {
        Self {
            aggression: self.aggression.clamp(-0.5, 0.5),
            caution: self.caution.clamp(-0.5, 0.5),
            skill_pct: self.skill_pct.clamp(-10.0, 10.0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum CarCategory {
    Race,
    Street,
    Drift,
    Vintage,
}

impl CarCategory {
    pub const ALL: [CarCategory; 4] = [CarCategory::Race, CarCategory::Street, CarCategory::Drift, CarCategory::Vintage];

    pub fn as_str(self) -> &'static str {
        match self {
            CarCategory::Race => "Race",
            CarCategory::Street => "Street",
            CarCategory::Drift => "Drift",
            CarCategory::Vintage => "Vintage",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CarCategory::Race => t!("rb.cat.race"),
            CarCategory::Street => t!("rb.cat.street"),
            CarCategory::Drift => t!("rb.cat.drift"),
            CarCategory::Vintage => t!("rb.cat.vintage"),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str().eq_ignore_ascii_case(s.trim()))
    }

    /// Schatting uit de grip als de categorie onbekend is (oude configs): zelfde indeling als car_from_ac.
    pub fn from_grip(grip: f32) -> Self {
        if grip >= 1.1 {
            CarCategory::Race
        } else if grip < 0.925 {
            CarCategory::Vintage
        } else if grip < 0.975 {
            CarCategory::Drift
        } else {
            CarCategory::Street
        }
    }

    pub fn default_character(self) -> Character {
        match self {
            CarCategory::Race => Character::new(0.15, -0.05, 0.0),
            CarCategory::Street => Character::new(-0.10, 0.10, 0.0),
            CarCategory::Drift => Character::new(0.10, -0.10, 0.0),
            CarCategory::Vintage => Character::new(-0.05, 0.15, 0.0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AiCharacter {
    /// Verschil tussen coureurs, 0..1 (PersonalitySpread)
    pub personality_spread: f32,
    /// Agressie ×, 0..2 (AggressionMultiplier)
    pub aggression_multiplier: f32,
    /// Coureurstypes (late remmer, soepel, voorzichtig, agressief)
    pub driver_types: bool,
    /// Standaardkarakter per categorie
    pub categories: BTreeMap<CarCategory, Character>,
    /// Per automodel (mapnaam, kleine letters); gaat voor de categorie
    pub models: BTreeMap<String, Character>,
}

impl Default for AiCharacter {
    fn default() -> Self {
        Self {
            personality_spread: 0.3,
            aggression_multiplier: 1.0,
            driver_types: true,
            categories: CarCategory::ALL.into_iter().map(|c| (c, c.default_character())).collect(),
            models: BTreeMap::new(),
        }
    }
}

impl AiCharacter {
    pub fn category(&self, c: CarCategory) -> Character {
        self.categories.get(&c).copied().unwrap_or_else(|| c.default_character())
    }

    pub fn model_override(&self, model: &str) -> Option<Character> {
        self.models.get(&model.to_lowercase()).copied()
    }

    /// Karakter voor een auto: eigen waarde van het model, anders die van de categorie.
    pub fn for_car(&self, model: &str, category: CarCategory) -> Character {
        self.model_override(model).unwrap_or_else(|| self.category(category)).clamped()
    }

    pub fn set_model(&mut self, model: &str, c: Option<Character>) {
        match c {
            Some(c) => self.models.insert(model.to_lowercase(), c.clamped()),
            None => self.models.remove(&model.to_lowercase()),
        };
    }

    pub fn clamp_ranges(&mut self) {
        self.personality_spread = self.personality_spread.clamp(0.0, 1.0);
        self.aggression_multiplier = self.aggression_multiplier.clamp(0.0, 2.0);
        for c in self.categories.values_mut() {
            *c = c.clamped();
        }
        for c in self.models.values_mut() {
            *c = c.clamped();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_overrides_category_and_json_roundtrip() {
        let mut a = AiCharacter::default();
        assert_eq!(a.for_car("bmw_m3_e30_dtm", CarCategory::Race), CarCategory::Race.default_character());
        a.set_model("BMW_M3_E30_DTM", Some(Character::new(0.9, 0.0, 20.0)));
        assert_eq!(a.for_car("bmw_m3_e30_dtm", CarCategory::Street), Character::new(0.5, 0.0, 10.0));
        let text = serde_json::to_string(&a).unwrap();
        let back: AiCharacter = serde_json::from_str(&text).unwrap();
        assert_eq!(back, a);
        a.set_model("bmw_m3_e30_dtm", None);
        assert!(a.models.is_empty());
        // ontbrekende velden: standaardwaarden
        let s: AiCharacter = serde_json::from_str("{}").unwrap();
        assert_eq!(s, AiCharacter::default());
    }

    #[test]
    fn category_from_grip_matches_car_from_ac() {
        assert_eq!(CarCategory::from_grip(1.30), CarCategory::Race);
        assert_eq!(CarCategory::from_grip(1.15), CarCategory::Race);
        assert_eq!(CarCategory::from_grip(1.0), CarCategory::Street);
        assert_eq!(CarCategory::from_grip(0.95), CarCategory::Drift);
        assert_eq!(CarCategory::from_grip(0.90), CarCategory::Vintage);
    }
}
