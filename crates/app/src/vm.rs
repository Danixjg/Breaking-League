//! The `core-model` enums the screens use. They carry `specta::Type` through
//! core-model's `specta` feature, so App and the Video agent share one
//! TypeScript type per Rust type.

pub use core_model::{ActionKind, DraftFormat, Role, Side};

/// Every role, in lane order (Top, Jungle, Mid, Bot, Support).
pub const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];
