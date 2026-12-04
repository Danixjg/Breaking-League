//! Composition-aware item builds (Draft agent, specs/03-draft.md).
//!
//! Statistics with evidence, no black box: every [`ItemPick`] carries its rate in
//! the situation, the overall rate and the sample behind it.
//!
//! The App loads the trained model with [`ItemModel::load`] from
//! `<cache>/`[`ITEM_MODEL_FILE`]; `cargo run --release -p itemization --bin train`
//! writes it (and `<cache>/`[`ITEM_METRICS_FILE`]) from the GRID data.

mod model;
mod profile;

pub use model::{
    is_training_game, BuildPlan, ItemModel, ItemParams, ItemPick, ItemReason, PlanNote, ProExample,
    CORE_SIZE, MIN_BUCKET_SAMPLE, MIN_LANE_SAMPLE, MIN_LIFT, MIN_SITUATIONAL_RATE, SITUATIONAL_MAX,
};
pub use profile::{
    damage_class, damage_profile, Bucket, ChampionTags, DamageClass, DamageProfile, DamageTable,
    ProfileError,
};
mod metrics;

pub use metrics::{is_test_game, ItemMetrics};
mod store;

pub use store::{
    collect_games, ModelError, ITEM_METRICS_FILE, ITEM_MODEL_FILE, MODEL_FORMAT, MODEL_MAGIC,
};
mod train;

pub use train::{fit, is_validation_series, train_and_report, ItemReport, OutputPaths};
