//! GRID event feeds -> `GameRecord` (Data agent, `specs/02-data.md`).
//!
//! Reads Cloud9's local clone of the GRID data (`STL_DATA_DIR`, default
//! `../stl-hackathon-2026-grid-starter`), streaming each `.jsonl.zst` feed line by line.
//!
//! Layers, bottom up:
//! - [`envelope`]: envelopes and events, split into feed sessions ([`FeedReader`]).
//! - [`state`]: merges partial `seriesState` into the last full one ([`state::StateTracker`]).
//! - [`record`]: drafts, teams, participants, winner and final items per game ([`read_series`]).
//! - [`index`] and [`meta`]: `lol/series.csv` and the `meta/*.csv` tables (LoL rows only).
//! - [`timeline`]: per-minute frames and game events for one game ([`read_timeline`]).
//! - [`source`]: [`GridSource`], the `core_model::MatchSource` implementation.
//! - [`census`]: corpus-wide counts for the `census` binary.
//!
//! Not done yet (see the spec): role inference (task 5) and purchase events
//! (task 7). `Participant::role` is `None`.

pub mod census;
pub mod envelope;
pub mod error;
pub mod index;
pub mod meta;
pub mod record;
pub mod source;
pub mod state;
pub mod timeline;

pub use envelope::{open_feed, Entity, Envelope, Event, FeedReader};
pub use error::GridError;
pub use index::{SeriesEntry, SeriesIndex};
pub use record::{read_series, SeriesData, SessionData};
pub use source::{data_dir_from_env, GridSource};
pub use timeline::{read_timeline, read_timelines};
