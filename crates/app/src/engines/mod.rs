//! The engine crates the App calls, behind one module so stubs can be swapped for
//! the real crates as they merge (one line each):
//!
//! | here            | real crate              | status |
//! |-----------------|-------------------------|--------|
//! | `draft`         | `draft-engine`          | stub (`draft_stub.rs`) |
//!
//! Stubs keep the real crates' names and signatures (specs/03–05) and every view
//! built from them is flagged `stub: true` so the UI can say so.

pub mod draft_stub;

pub use draft_stub as draft;

/// True while `draft` is the stub.
pub const DRAFT_IS_STUB: bool = true;
