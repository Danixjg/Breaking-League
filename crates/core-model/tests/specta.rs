//! With `--features specta`, every public serde type implements `specta::Type`, so Tauri
//! commands that carry core-model types can generate TypeScript bindings (tauri-specta).
//! Default builds don't pull in specta at all.
#![cfg(feature = "specta")]

use core_model::*;

fn is_type<T: specta::Type>() {}

#[test]
fn every_public_type_implements_specta_type() {
    is_type::<SeriesId>();
    is_type::<GameId>();
    is_type::<TeamId>();
    is_type::<PlayerId>();
    is_type::<ChampionId>();
    is_type::<ItemId>();
    is_type::<Side>();
    is_type::<Role>();
    is_type::<DraftFormat>();
    is_type::<ActionKind>();
    is_type::<DraftAction>();
    is_type::<Draft>();
    is_type::<GameRef>();
    is_type::<Participant>();
    is_type::<GameRecord>();
    is_type::<Vec2>();
    is_type::<PlayerFrame>();
    is_type::<ObjectiveTimers>();
    is_type::<Frame>();
    is_type::<Objective>();
    is_type::<GameEvent>();
    is_type::<Timeline>();
    is_type::<MacroAction>();
    is_type::<Tag>();
    is_type::<Moment>();
    is_type::<Prediction>();
}
