//! Rivet core: the platform-independent model behind the native app.
//!
//! Nothing here touches the operating system. Windows-specific work lives in `rivet-win`;
//! the UI in `app`. Everything in this crate is deterministic and unit-tested.

pub mod commands;
pub mod compare;
pub mod meta;
pub mod plugins;
pub mod rules;
pub mod treemap;
pub mod vt;
pub mod format;
pub mod git;
pub mod item;
pub mod journal;
pub mod names;
pub mod nav;
pub mod query;
pub mod select;
pub mod settings;
pub mod sort;
pub mod workspace;

pub use item::{Item, ItemKind};
