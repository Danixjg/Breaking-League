//! Identifiers and small enums. IDs are newtypes over GRID's string IDs
//! (never join on names); they serialize as plain strings/numbers.

use serde::{Deserialize, Serialize};

macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[cfg_attr(feature = "specta", derive(specta::Type))]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

string_id!(
    /// GRID series ID, e.g. `"2754338"` (same as in the file name).
    SeriesId
);
string_id!(
    /// GRID game ID (one map/game inside a series).
    GameId
);
string_id!(
    /// GRID team ID.
    TeamId
);
string_id!(
    /// GRID player ID.
    PlayerId
);
string_id!(
    /// Canonical champion ID = Data Dragon `id`, e.g. `"MonkeyKing"` for Wukong.
    ChampionId
);

/// Data Dragon item ID, e.g. `2504` (resolved from GRID item names).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(transparent)]
pub struct ItemId(pub u32);

/// Map side. Blue starts bottom-left, Red top-right.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Side {
    Blue,
    Red,
}

impl Side {
    /// The other side.
    pub fn opponent(self) -> Side {
        match self {
            Side::Blue => Side::Red,
            Side::Red => Side::Blue,
        }
    }
}

/// Lane role. GRID never fills it; the Data agent infers it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Role {
    Top,
    Jungle,
    Mid,
    Bot,
    Support,
}
