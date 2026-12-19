//! Orien battles: teams of three Oriens fight turn by turn with cards their
//! body parts give them. The Market runs every battle from a seed and the
//! players' card picks; the apps only draw what happened. Any battle can be
//! replayed from its seed and picks and checked.
//!
//! The first mode is the adventure "Back Through the Checkpoints": on the
//! way back to Orien's early days, Oriens passed checkpoints that never
//! made it into the chain's history. Bits of them took shape as stray
//! checkpoints ("Strays"): lost, glitchy little creatures, never evil.
//! Beating one calms it. Three chapters of ten stages, each ending with a
//! boss. Everything is rewarded in Rays, never ORN, within a daily game
//! cap of its own.
//!
//! - `parts`: what an Orien is made of, drawn from its seed exactly as the
//!   apps draw it (features/pets/orien.ts `looks`).
//! - `cards`: the six classes, the 23 cards, the eight eye traits, stats.
//! - `engine`: one battle, round by round, from a seed.
//! - `strays`: the adventure's stages and the Strays in each.
//! - `team`: which Oriens someone can field, their own and borrowed ones.
//! - `adventure`: progress, battles kept for replay, rewards and the cap.
//! - `routes`: the HTTP API under /api/market/battle.

pub(crate) mod cards;
pub(crate) mod engine;
pub(crate) mod parts;
pub(crate) mod strays;
mod adventure;
mod routes;
mod team;

pub(crate) use routes::routes;
