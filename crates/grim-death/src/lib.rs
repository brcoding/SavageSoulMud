//! Game-agnostic player death, corpse spawn, void whispers, and regenerate.
//!
//! Games register a [`DeathPolicy`], observe [`AttemptPlayerDeath`] to choose
//! an outcome, rewrite revive snapshots on [`PreparePlayerRevive`], and sync
//! live state on [`PlayerRevived`].

mod death;
mod persist;
mod plugin;

#[cfg(test)]
mod tests;

pub use death::{
    find_room, finish_void_return, in_death_room, plan_void_return, regenerate, respawn_room,
    return_from_void, trigger_death, AttemptPlayerDeath, DeathOutcome, DeathPolicy, PlayerCorpse,
    PlayerDied, PlayerRevived, PreparePlayerDeath, PreparePlayerRevive,
};
pub use plugin::{tick_whispers, DeathPlugin, DeathWhispers};
