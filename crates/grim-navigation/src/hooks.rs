//! Game hooks and the navigation plugin.

use bevy::prelude::*;
use grim_actor::ActorSystems;
use grim_core::events::Command;
use grim_core::Cardinal;
use grim_world::Room;

use crate::autowalk::{guard_revoked_move, AutoWalks};
use crate::pace::{revoke_cancel_input, tick};

/// Ordering handle so games can advance walks after command handling.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationSystems {
    Tick,
}

fn allow_navigate(_: &mut World, _: Entity) -> Result<(), String> {
    Ok(())
}

fn never_blocked(_: &World, _: Entity, _: &Room, _: Cardinal) -> bool {
    false
}

fn default_can_step(_: &mut World, _: Entity) -> Result<(), String> {
    Ok(())
}

fn default_pauses(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Move { .. } | Command::Recall | Command::Goto { .. } | Command::Quit
    )
}

fn all_npcs(_: &World, _: Entity) -> bool {
    true
}

/// Game-supplied navigation policy.
#[derive(Resource, Clone)]
pub struct NavigationHooks {
    pub brand: &'static str,
    pub step_interval_secs: f64,
    pub can_navigate: fn(&mut World, Entity) -> Result<(), String>,
    pub is_exit_blocked: fn(&World, Entity, &Room, Cardinal) -> bool,
    pub can_step: fn(&mut World, Entity) -> Result<(), String>,
    pub command_pauses_walk: fn(&Command) -> bool,
    pub npc_listed: fn(&World, Entity) -> bool,
}

impl Default for NavigationHooks {
    fn default() -> Self {
        Self {
            brand: "Navigation",
            step_interval_secs: 0.65,
            can_navigate: allow_navigate,
            is_exit_blocked: never_blocked,
            can_step: default_can_step,
            command_pauses_walk: default_pauses,
            npc_listed: all_npcs,
        }
    }
}

/// Seeds walk state and hooks, then guards revoked auto-walk moves.
pub struct NavigationPlugin;

impl Plugin for NavigationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AutoWalks>();
        if !app.world().contains_resource::<NavigationHooks>() {
            app.init_resource::<NavigationHooks>();
        }
        app.add_observer(guard_revoked_move).add_systems(
            Update,
            (
                revoke_cancel_input.before(ActorSystems::Move),
                tick.in_set(NavigationSystems::Tick)
                    .after(revoke_cancel_input)
                    .after(ActorSystems::Move),
            ),
        );
    }
}

pub(crate) fn hooks(world: &World) -> NavigationHooks {
    world
        .get_resource::<NavigationHooks>()
        .cloned()
        .unwrap_or_default()
}
