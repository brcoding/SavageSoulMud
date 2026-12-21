//! Soulboy destination search, routing, and auto-walk.
use bevy::prelude::*;
use grim::components::Name as GrimName;
use grim::events::{Command, EngineCommand, InfoMessage};
use grim::{CarriedBy, InRoom, Object};

mod autowalk;
mod hub;
mod pace;
mod routing;
mod search;
mod terrain;

pub(crate) use autowalk::{cancel, start as start_walk, AutoWalks};
pub(crate) use pace::{revoke_cancel_input, tick};
pub(crate) use routing::route_map;
pub(crate) use search::{search, SearchOutcome};
pub use terrain::RoomTerrain;

pub(crate) fn guard_revoked_move(mut walk: On<grim::AttemptWalk>, mut walks: ResMut<AutoWalks>) {
    if walks.consume_revoked(walk.actor, walk.room, walk.direction) {
        walk.event_mut().denied = true;
        walks.clear_pending(walk.actor);
    }
}

pub(crate) fn reply(world: &mut World, actor: Entity, text: impl Into<String>) {
    world.write_message(InfoMessage {
        target: actor,
        text: text.into(),
    });
}

pub(crate) fn has_soulboy(world: &mut World, actor: Entity) -> bool {
    world
        .query_filtered::<(&GrimName, &CarriedBy), With<Object>>()
        .iter(world)
        .any(|(name, held)| held.carrier == actor && name.0.eq_ignore_ascii_case("soulboy"))
}

pub(crate) fn emit(world: &mut World, actor: Entity, command: Command) {
    world.write_message(EngineCommand {
        client: actor,
        command,
    });
}

pub(super) fn need_soulboy(world: &mut World, actor: Entity) -> Result<(), String> {
    if has_soulboy(world, actor) {
        Ok(())
    } else {
        Err("You need a Soulboy. Visit Nurse Sue in the medical center hub.".into())
    }
}

fn short_dir(dir: grim::Cardinal) -> &'static str {
    match dir {
        grim::Cardinal::North => "n",
        grim::Cardinal::East => "e",
        grim::Cardinal::South => "s",
        grim::Cardinal::West => "w",
        grim::Cardinal::Up => "u",
        grim::Cardinal::Down => "d",
        grim::Cardinal::Northeast => "ne",
        grim::Cardinal::Northwest => "nw",
        grim::Cardinal::Southeast => "se",
        grim::Cardinal::Southwest => "sw",
    }
}

pub(crate) fn dir_list(steps: &[(grim::Cardinal, Entity)]) -> String {
    steps
        .iter()
        .map(|(d, _)| short_dir(*d))
        .collect::<Vec<_>>()
        .join(", ")
}

fn blocked_note(name: &str, terrain: RoomTerrain, reachable: bool) -> Option<String> {
    if matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable) {
        Some(format!(
            "Soulboy found {name}, but will not route into water or impassable terrain."
        ))
    } else if !reachable {
        Some(format!(
            "Soulboy found {name}, but no passable route is available from here."
        ))
    } else {
        None
    }
}

fn show_find(world: &mut World, actor: Entity, query: &str) -> Result<(), String> {
    need_soulboy(world, actor)?;
    if search::query_over_limit(query) {
        return Err(search::QUERY_TOO_LONG.into());
    }
    let start = world
        .get::<InRoom>(actor)
        .map(|r| r.room)
        .ok_or("You are nowhere.")?;
    if !search::any_match(world, query, actor, start) {
        return Err(format!("Soulboy found no match for '{query}'."));
    }
    let routes = route_map(world, actor, start);
    match search(world, query, &routes, actor) {
        SearchOutcome::NotFound => Err(format!("Soulboy found no match for '{query}'.")),
        SearchOutcome::Found {
            display_name,
            area_name,
            fuzzy,
            route,
            terrain,
            alternatives,
            room,
        } => {
            let mut lines = Vec::new();
            if fuzzy {
                lines.push(format!(
                    "Soulboy matched '{query}' to {display_name} ({area_name})."
                ));
            } else {
                lines.push(format!("Soulboy found {display_name} ({area_name})."));
            }
            let reachable = route.is_some() || room == start;
            if let Some(note) = blocked_note(&display_name, terrain, reachable) {
                lines.push(note);
            } else if room == start {
                lines.push("You are already there.".into());
            } else if let Some(steps) = route {
                lines.push(format!("{} steps: {}", steps.len(), dir_list(&steps)));
            }
            if !alternatives.is_empty() {
                lines.push(format!("Also: {}", alternatives.join(", ")));
            }
            reply(world, actor, lines.join("\n"));
            Ok(())
        }
    }
}

pub(super) fn walk_progress(world: &World, actor: Entity) -> Option<(String, usize)> {
    let walk = world.get_resource::<AutoWalks>()?.walks.get(&actor)?;
    Some((
        walk.destination_name.clone(),
        walk.steps.len() + usize::from(walk.awaiting.is_some()),
    ))
}

/// Bare `soulboy` shows the hub. Other verbs open modules, search, walk, or stop.
pub(crate) fn command(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    let arg = arg.trim();
    if arg.is_empty() {
        return hub::status(world, actor);
    }
    let (verb, rest) = arg
        .split_once(char::is_whitespace)
        .map(|(v, r)| (v, r.trim()))
        .unwrap_or((arg, ""));
    let verb_lower = verb.to_ascii_lowercase();
    if let Some(res) = hub::dispatch(world, actor, &verb_lower, rest) {
        return res;
    }
    match verb_lower.as_str() {
        "find" | "search" | "route" | "where" => {
            if rest.is_empty() {
                Err("Use soulboy find <place>.".into())
            } else {
                show_find(world, actor, rest)
            }
        }
        "walk" | "go" | "nav" | "to" | "autowalk" => walk_command(world, actor, rest),
        "stop" | "cancel" => {
            if cancel(world, actor, true) {
                Ok(())
            } else {
                Err("Soulboy is not auto-walking.".into())
            }
        }
        _ => show_find(world, actor, arg),
    }
}

pub(crate) fn walk_command(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    let query = arg.trim();
    if query.is_empty() {
        return Err("Use soulboy walk <place>.".into());
    }
    start_walk(world, actor, query)
}
