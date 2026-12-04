//! Video sync and overlay geometry (Video agent, specs/07-video.md).
//!
//! Pure, unit-tested logic behind the video player: mapping game time to video time
//! ([`sync`]), map coordinates to minimap pixels ([`geometry`], [`overlay`]),
//! recognising files the webview can't play ([`probe`]), picking calibration events
//! ([`calibration`]) and saving the sync per (video, game) ([`store`], [`service`]).
//! The `tauri` feature adds the commands the frontend calls ([`commands`]).

pub mod calibration;
#[cfg(feature = "tauri")]
pub mod commands;
pub mod geometry;
pub mod overlay;
pub mod probe;
pub mod scene;
pub mod service;
pub mod store;
pub mod sync;

pub use sync::{Residual, Segment, SyncError, VideoSync};
