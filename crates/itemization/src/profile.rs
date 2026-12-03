//! Composition features from the hand-tagged table in `data/damage.toml`.

use core_model::ChampionId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const BUNDLED: &str = include_str!("../data/damage.toml");

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("damage table: {0}")]
    Parse(#[from] toml::de::Error),
}

/// Main damage type a team has to itemize against.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum DamageClass {
    Magic,
    Physical,
    Mixed,
    Utility,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChampionTags {
    pub class: DamageClass,
    #[serde(default)]
    pub sustain: bool,
    #[serde(default)]
    pub tank: bool,
    #[serde(default)]
    pub marksman: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct DamageTable {
    pub patch: String,
    pub champions: BTreeMap<ChampionId, ChampionTags>,
}

impl DamageTable {
    pub fn parse(text: &str) -> Result<Self, ProfileError> {
        Ok(toml::from_str(text)?)
    }

    /// The reviewed table shipped with the crate.
    pub fn bundled() -> Result<Self, ProfileError> {
        Self::parse(BUNDLED)
    }

    pub fn tags(&self, c: &ChampionId) -> Option<&ChampionTags> {
        self.champions.get(c)
    }

    pub fn class(&self, c: &ChampionId) -> Option<DamageClass> {
        self.tags(c).map(|t| t.class)
    }

    /// Profile of a (possibly partial) enemy team. Unknown champions are skipped.
    pub fn profile(&self, enemy: &[ChampionId]) -> DamageProfile {
        let mut p = DamageProfile::default();
        let mut sustain = 0u8;
        for t in enemy.iter().filter_map(|c| self.tags(c)) {
            p.known += 1;
            match t.class {
                DamageClass::Magic => p.magic_threats += 1,
                DamageClass::Physical => p.physical_threats += 1,
                // Mixed damage threatens both resistances.
                DamageClass::Mixed => {
                    p.magic_threats += 1;
                    p.physical_threats += 1;
                }
                DamageClass::Utility => p.utility += 1,
            }
            sustain += u8::from(t.sustain);
            p.tank_count += u8::from(t.tank);
            p.crit_carry |= t.marksman;
        }
        p.healing_heavy = sustain >= HEALING_HEAVY;
        p
    }
}

/// `healing_heavy` at this many sustain champions.
const HEALING_HEAVY: u8 = 2;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct DamageProfile {
    /// Magic + mixed champions.
    pub magic_threats: u8,
    /// Physical + mixed champions.
    pub physical_threats: u8,
    pub utility: u8,
    /// ≥ 2 champions with strong sustain.
    pub healing_heavy: bool,
    /// At least one marksman.
    pub crit_carry: bool,
    pub tank_count: u8,
    /// Champions found in the table (partial teams during champ select).
    pub known: u8,
}

/// Composition bucket the item statistics are split by.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bucket {
    /// ≥ 2 magic threats (checked first: magic resist is the rarer adaptation).
    MagicHeavy,
    /// ≥ 3 physical threats.
    PhysicalHeavy,
    Mixed,
}

impl DamageProfile {
    pub fn bucket(&self) -> Bucket {
        if self.magic_threats >= 2 {
            Bucket::MagicHeavy
        } else if self.physical_threats >= 3 {
            Bucket::PhysicalHeavy
        } else {
            Bucket::Mixed
        }
    }

    /// Small distance between profiles, used to break ties between examples.
    pub fn distance(&self, o: &DamageProfile) -> u32 {
        let d = |a: u8, b: u8| u32::from(a.abs_diff(b));
        d(self.magic_threats, o.magic_threats)
            + d(self.physical_threats, o.physical_threats)
            + d(self.utility, o.utility)
            + d(self.tank_count, o.tank_count)
            + u32::from(self.healing_heavy != o.healing_heavy)
            + u32::from(self.crit_carry != o.crit_carry)
    }
}

fn bundled_table() -> &'static DamageTable {
    static TABLE: OnceLock<DamageTable> = OnceLock::new();
    // The bundled table is checked by a test; an unparsable table means no profile data.
    TABLE.get_or_init(|| DamageTable::bundled().unwrap_or_default())
}

/// Profile of an enemy team using the bundled table.
pub fn damage_profile(enemy: &[ChampionId]) -> DamageProfile {
    bundled_table().profile(enemy)
}

/// Class of one champion using the bundled table.
pub fn damage_class(c: &ChampionId) -> Option<DamageClass> {
    bundled_table().class(c)
}
