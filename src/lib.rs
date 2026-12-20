//! PTCG-headless. See docs/engine/rules.md for the rules used by the engine.

// Card data and compiled effects.
mod attacks;
mod bindings;
pub mod card_art;
pub mod cards;
pub mod client;
mod english;
pub mod formula;
pub mod library;
pub mod links;
pub mod mechanics;
pub mod special;

// Match execution and policies.
pub mod arena;
pub mod environment;
pub mod game;
pub mod learned;
pub mod neural;
pub mod policy;
pub mod tournament;
pub mod zero;

pub use cards::{Catalog, Deck};
pub use environment::Environment;
pub use game::{Action, Game, Outcome, Phase};
