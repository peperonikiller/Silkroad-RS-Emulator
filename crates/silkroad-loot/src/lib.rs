//! Definition loading, validation, compilation, and runtime generation for
//! Silkroad loot tables.
//!
//! This crate deliberately has no ECS or agent dependency. Callers compile an
//! immutable [`LootTables`] value from their Media catalogues, then invoke it
//! from their own game-loop adapter.

mod character;
pub use character::CHARACTER_ITEMS;
mod compiler;
mod definition;
mod runtime;
pub mod managed;
mod coverage;
pub use coverage::Coverage;

pub use definition::{LootStartupError, LootValidationIssue};
pub use runtime::{Kill, LootRandom, LootTables, SystemRandom};
