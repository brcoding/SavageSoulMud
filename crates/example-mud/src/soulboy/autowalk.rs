use super::search::{search, SearchOutcome};
use super::terrain::RoomTerrain;
use super::{dir_list, has_soulboy, reply, route_map};
use bevy::prelude::*;
use grim::{Cardinal, Character, InRoom};
use std::collections::{HashMap, VecDeque};

pub(crate) const STEP_INTERVAL_SECS: f64 = 0.65;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelfCmd {
    Move(Cardinal),
    Open(Cardinal),
}

pub(super) struct PendingStep {
    pub from: Entity,
    pub dir: Cardinal,
    pub expected_to: Entity,
    pub opened_door: bool,
    pub ticks: u8,
}
pub(super) struct AutoWalk {
    pub destination: Entity,
    pub destination_name: String,
    pub steps: VecDeque<(Cardinal, Entity)>,
    pub next_step_at: f64,
    pub awaiting: Option<PendingStep>,
    pub self_commands: Vec<SelfCmd>,
    pub armed: bool,
}

#[derive(Resource, Default)]
pub(crate) struct AutoWalks(pub(super) HashMap<Entity, AutoWalk>);
pub(super) fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

pub(super) fn visible_closed_door(world: &World, room: Entity, dir: Cardinal) -> bool {
    world
        .get::<grim::Doors>(room)
        .and_then(|d| d.doors.get(&dir))
        .is_some_and(|door| !door.hidden && !door.open)
}

pub(super) fn stop_with(world: &mut World, actor: Entity, text: &str) {
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        walks.0.remove(&actor);
    }
    reply(world, actor, text);
}

/// Cancel auto-walk. Returns true when a walk was active.
pub(crate) fn cancel(world: &mut World, actor: Entity, notify: bool) -> bool {
    let active = world
        .get_resource_mut::<AutoWalks>()
        .is_some_and(|mut w| w.0.remove(&actor).is_some());
    if active && notify {
        reply(world, actor, "Soulboy stops auto-walk.");
    }
    active
}

pub(super) fn seated(world: &World, actor: Entity) -> bool {
    world.get::<Character>(actor).is_some_and(|c| {
        c.game_state.contains_key("posture") || c.game_state.contains_key("posture_display")
    })
}

pub(super) fn can_walk(world: &World, actor: Entity) -> Result<(), &'static str> {
    if crate::savage_soul::in_combat(world, actor) {
        return Err("Soulboy stops auto-walk: you are in combat.");
    }
    if seated(world, actor) {
        return Err("Soulboy stops auto-walk: stand up first.");
    }
    let blocked = world
        .get::<crate::savage_rules::SoulData>(actor)
        .is_some_and(|s| !s.can_move())
        || world
            .get::<Character>(actor)
            .is_some_and(|c| c.game_state.contains_key("action_restriction"));
    if blocked {
        Err("Soulboy stops auto-walk: you cannot move right now.")
    } else {
        Ok(())
    }
}

pub(crate) fn start(world: &mut World, actor: Entity, query: &str) -> Result<(), String> {
    if !has_soulboy(world, actor) {
        return Err("You need a Soulboy. Visit Nurse Sue in the medical center hub.".into());
    }
    if crate::savage_soul::in_combat(world, actor) {
        return Err("You cannot auto-walk while in combat.".into());
    }
    if seated(world, actor) {
        return Err("Stand up before auto-walking.".into());
    }
    if world
        .get::<crate::savage_rules::SoulData>(actor)
        .is_some_and(|s| !s.can_move())
        || world
            .get::<Character>(actor)
            .is_some_and(|c| c.game_state.contains_key("action_restriction"))
    {
        return Err("You cannot move right now.".into());
    }
    let start_room = world
        .get::<InRoom>(actor)
        .map(|r| r.room)
        .ok_or("You are nowhere.")?;
    let routes = route_map(world, actor, start_room);
    match search(world, query, &routes) {
        SearchOutcome::NotFound => Err(format!("Soulboy found no match for '{query}'.")),
        SearchOutcome::Found {
            room,
            display_name,
            area_name,
            fuzzy,
            route,
            terrain,
            ..
        } => {
            if room == start_room {
                cancel(world, actor, false);
                reply(
                    world,
                    actor,
                    format!("Soulboy chimes: you are already at {display_name}."),
                );
                return Ok(());
            }
            if matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable) {
                cancel(world, actor, false);
                reply(
                    world,
                    actor,
                    format!(
                        "Soulboy found {display_name}, but will not route into water or impassable terrain."
                    ),
                );
                return Ok(());
            }
            let Some(steps) = route.filter(|s| !s.is_empty()) else {
                cancel(world, actor, false);
                reply(
                    world,
                    actor,
                    format!(
                        "Soulboy found {display_name}, but no passable route is available from here."
                    ),
                );
                return Ok(());
            };
            let mut lines = Vec::new();
            if fuzzy {
                lines.push(format!(
                    "Soulboy matched '{query}' to {display_name} ({area_name})."
                ));
            }
            lines.push(format!(
                "Soulboy plots a route to {display_name} ({} steps: {}). Walking... Use 'stop' or move to cancel.",
                steps.len(),
                dir_list(&steps)
            ));
            reply(world, actor, lines.join("\n"));
            let started = now(world) + STEP_INTERVAL_SECS;
            let carried = world
                .resource::<AutoWalks>()
                .0
                .get(&actor)
                .map(|w| w.self_commands.clone())
                .unwrap_or_default();
            world.resource_mut::<AutoWalks>().0.insert(
                actor,
                AutoWalk {
                    destination: room,
                    destination_name: display_name,
                    steps: steps.into(),
                    next_step_at: started,
                    awaiting: None,
                    self_commands: carried,
                    armed: false,
                },
            );
            Ok(())
        }
    }
}
