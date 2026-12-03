//! Synthetic games with invented values (safe to commit): one champion's builds
//! into different enemy compositions.
#![allow(dead_code)]

use core_model::split::is_test;
use core_model::{
    ActionKind, ChampionId, Draft, DraftAction, DraftFormat, GameEvent, GameId, GameRecord,
    GameRef, ItemId, Participant, PlayerId, Role, SeriesId, Side, TeamId, Timeline,
};

pub fn c(id: &str) -> ChampionId {
    ChampionId(id.into())
}

pub const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

pub const SUNFIRE: ItemId = ItemId(3068);
pub const THORNMAIL: ItemId = ItemId(3075);
pub const JAKSHO: ItemId = ItemId(6665);
pub const KAENIC: ItemId = ItemId(2504);
pub const RANDUIN: ItemId = ItemId(3143);
pub const MERCS: ItemId = ItemId(3111);
pub const STEELCAPS: ItemId = ItemId(3047);
/// Not an item at all: must never be counted.
pub const BOGUS: ItemId = ItemId(999_999);
/// A component, not a completed item.
pub const TEAR: ItemId = ItemId(3070);

/// Top, Jungle, Mid, Bot, Support.
pub const MAGIC_COMP: [&str; 5] = ["Gwen", "XinZhao", "Syndra", "Lucian", "Milio"];
pub const PHYSICAL_COMP: [&str; 5] = ["Renekton", "Viego", "Zed", "Jinx", "Nautilus"];

pub fn train_series(n: usize) -> Vec<String> {
    (0..)
        .map(|i| format!("isynth-{i}"))
        .filter(|s| !is_test(&SeriesId(s.clone())))
        .take(n)
        .collect()
}

pub fn test_series(n: usize) -> Vec<String> {
    (0..)
        .map(|i| format!("isynth-{i}"))
        .filter(|s| is_test(&SeriesId(s.clone())))
        .take(n)
        .collect()
}

/// Our KSante top (Blue) against `enemy`, ending with `items`.
/// Blue teammates are fixed; enemy players end with no items.
pub fn game(series: &str, n: u8, enemy: [&str; 5], items: &[ItemId]) -> GameRecord {
    let blue = ["KSante", "Vi", "Azir", "Varus", "Rell"];
    let mut participants = Vec::new();
    let mut actions = Vec::new();
    for (side, comp) in [(Side::Blue, blue), (Side::Red, enemy)] {
        for (i, champ) in comp.iter().enumerate() {
            participants.push(Participant {
                player: PlayerId(format!("{side:?}-{i}")),
                name: format!("{side:?}{i}"),
                team: TeamId(format!("{side:?}")),
                side,
                champion: c(champ),
                role: Some(ROLES[i]),
            });
            actions.push(DraftAction {
                seq: actions.len() as u8,
                side,
                kind: ActionKind::Pick,
                champion: c(champ),
                team: None,
            });
        }
    }
    GameRecord {
        game: GameRef {
            series_id: SeriesId(series.into()),
            game_id: GameId(format!("{series}-{n}")),
            game_number: n,
            session: 1,
            valid: true,
        },
        patch: Some("99.1".into()),
        teams: [
            (TeamId("Blue".into()), "Blue".into(), Side::Blue),
            (TeamId("Red".into()), "Red".into(), Side::Red),
        ],
        draft: Draft {
            format: DraftFormat::Tournament,
            actions,
        },
        participants,
        winner: Some(Side::Blue),
        final_items: vec![(PlayerId("Blue-0".into()), items.to_vec())],
        duration_s: Some(1800),
    }
}

/// Purchases at 60 s, 600 s, 900 s, … in the order of `final_items`.
pub fn timeline(g: &GameRecord) -> Timeline {
    let mut events = Vec::new();
    for (player, items) in &g.final_items {
        for (i, item) in items.iter().enumerate() {
            events.push(GameEvent::ItemPurchased {
                t: if i == 0 { 60 } else { 300 + 300 * i as u32 },
                player: player.clone(),
                item: *item,
            });
        }
    }
    Timeline {
        game: g.game.clone(),
        frames: Vec::new(),
        events,
    }
}

/// `n_magic` games vs a magic-heavy comp (Kaenic + Mercs) and `n_phys` vs a
/// physical-heavy comp (Randuin + Steelcaps). Sunfire, Thornmail and Jak'Sho always.
pub fn dataset(n_magic: usize, n_phys: usize) -> Vec<GameRecord> {
    let ids = train_series(n_magic + n_phys);
    let mut out = Vec::new();
    for (i, s) in ids.iter().enumerate() {
        if i < n_magic {
            out.push(game(
                s,
                1,
                MAGIC_COMP,
                &[MERCS, SUNFIRE, KAENIC, THORNMAIL, JAKSHO, TEAR, BOGUS],
            ));
        } else {
            out.push(game(
                s,
                1,
                PHYSICAL_COMP,
                &[STEELCAPS, SUNFIRE, THORNMAIL, RANDUIN, JAKSHO],
            ));
        }
    }
    out
}
