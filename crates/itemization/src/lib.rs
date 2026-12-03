//! Composition-aware item builds (Draft agent, specs/03-draft.md).
//!
//! Statistics with evidence, no black box: every [`ItemPick`] carries its rate in
//! the situation, the overall rate and the sample behind it.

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

pub use store::{ModelError, ITEM_MODEL_FILE, MODEL_FORMAT};
