//! Shared types for Breaking League. Pure data, no I/O.
//!
//! This crate is the contract between all agents (see `specs/01-foundation.md`).
//! Change it only through a PR tagged `contract`, reviewed by the Foundation agent.

pub mod draft;
pub mod game;
pub mod ids;
pub mod moment;
pub mod source;
pub mod split;
pub mod timeline;

pub use draft::{ActionKind, Draft, DraftAction, DraftFormat};
pub use game::{GameRecord, GameRef, Participant};
pub use ids::{ChampionId, GameId, ItemId, PlayerId, Role, SeriesId, Side, TeamId};
pub use moment::{MacroAction, Moment, Prediction, Tag};
pub use source::MatchSource;
pub use timeline::{Frame, GameEvent, Objective, ObjectiveTimers, PlayerFrame, Timeline, Vec2};
