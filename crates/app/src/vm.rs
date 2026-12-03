//! Small view-model mirrors of `core-model` enums, so they can carry `specta::Type`
//! without changing the frozen contract crate. Convert with `From`.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Blue,
    Red,
}

#[derive(
    Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord,
)]
pub enum Role {
    Top,
    Jungle,
    Mid,
    Bot,
    Support,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionKind {
    Ban,
    Pick,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DraftFormat {
    RankedSolo,
    Tournament,
}
impl Role {
    pub const ALL: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];
}

macro_rules! mirror {
    ($vm:ident, $core:path, [$($v:ident),*]) => {
        impl From<$core> for $vm {
            fn from(x: $core) -> Self {
                match x { $(<$core>::$v => $vm::$v),* }
            }
        }
        impl From<$vm> for $core {
            fn from(x: $vm) -> Self {
                match x { $($vm::$v => <$core>::$v),* }
            }
        }
    };
}

mirror!(Side, core_model::Side, [Blue, Red]);
mirror!(Role, core_model::Role, [Top, Jungle, Mid, Bot, Support]);
mirror!(ActionKind, core_model::ActionKind, [Ban, Pick]);
mirror!(
    DraftFormat,
    core_model::DraftFormat,
    [RankedSolo, Tournament]
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_round_trip_and_serialize_like_core_model() {
        for r in Role::ALL {
            let core: core_model::Role = r.into();
            assert_eq!(Role::from(core), r);
            assert_eq!(
                serde_json::to_string(&r).ok(),
                serde_json::to_string(&core).ok()
            );
        }
        for s in [Side::Blue, Side::Red] {
            let core: core_model::Side = s.into();
            assert_eq!(Side::from(core), s);
            assert_eq!(
                serde_json::to_string(&s).ok(),
                serde_json::to_string(&core).ok()
            );
        }
    }
}
