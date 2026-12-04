//! Bans, picks and pick-order suggestions (Draft agent, specs/03-draft.md).
//!
//! One scoring core ([`DraftModel`]) with three views: [`DraftModel::suggest_bans`],
//! [`DraftModel::suggest_picks`] and [`DraftModel::plan_pick_order`]. Every
//! suggestion carries [`Evidence`] with sample sizes.

mod state;

pub use state::{is_skipped_ban, sequence, DraftError, DraftState, PlayerSlot, Turn, NO_BAN};
mod model;

pub use model::{
    is_training_draft, ChampStats, DraftModel, Evidence, EvidenceKind, Suggestion, Weights,
    MIN_RESPONSE_SAMPLE, ROLES,
};
mod plan;

pub use plan::{PickPlan, PlannedPick};
mod metrics;

pub use metrics::{is_test_draft, DraftMetrics, HitRate};
mod store;

pub use store::{ModelError, DRAFT_MODEL_FILE, MODEL_FORMAT};
