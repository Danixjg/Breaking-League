//! Bans, picks and pick-order suggestions (Draft agent, specs/03-draft.md).
//!
//! One scoring core ([`DraftModel`]) with three views: [`DraftModel::suggest_bans`],
//! [`DraftModel::suggest_picks`] and [`DraftModel::plan_pick_order`]. Every
//! suggestion carries [`Evidence`] with sample sizes.
//!
//! The App loads the trained model with [`DraftModel::load`] from
//! `<cache>/`[`DRAFT_MODEL_FILE`]; `cargo run --release -p draft-engine --bin train`
//! writes it (and `<cache>/`[`DRAFT_METRICS_FILE`]) from the GRID data.

mod state;

pub use state::{is_skipped_ban, sequence, DraftError, DraftState, PlayerSlot, Turn, NO_BAN};
mod model;

pub use model::{
    is_training_draft, ChampStats, DraftModel, Evidence, EvidenceKind, Suggestion, Weights,
    MIN_RESPONSE_SAMPLE, ROLES,
};
mod plan;

pub use plan::{PickPlan, PlannedPick};
mod series;

pub use series::{Fearless, Series, SeriesError, SeriesGame, UsedChampion};
mod metrics;

pub use metrics::{
    is_test_draft, is_validation_draft, is_validation_series, DraftMetrics, HitRate,
};
mod store;

pub use store::{
    collect_games, ModelError, DRAFT_METRICS_FILE, DRAFT_MODEL_FILE, MODEL_FORMAT, MODEL_MAGIC,
};
mod train;

pub use train::{fit, train_and_report, DraftReport, OutputPaths, METRIC_K};
