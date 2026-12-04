//! Next-minute macro action model (Predict agent, specs/05-predict.md).
//!
//! Given the game state at minute `t`, predicts what a player does in the next
//! 60 s ([`MacroAction`](core_model::MacroAction)) and where, framed in the UI
//! as "what pros did here", never "the right move".
//!
//! - [`zones`]: map zones from `map.bounds`.
//! - [`labels`]: what a player actually did in `(t, t + 60]` (first matching rule).
//! - [`features`]: state at `t`, computed on a view that ends at `t`.
//! - [`forest`]: deterministic random forest with class probabilities.
//! - [`predictor`]: model file, training, evaluation, [`Predictor`].

pub mod cli;
pub mod dataset;
pub mod features;
pub mod forest;
pub mod labels;
pub mod metrics;
pub mod predictor;
#[doc(hidden)]
pub mod synth;
pub mod view;
pub mod zones;

pub use predictor::{Model, PredictError, Predictor};
