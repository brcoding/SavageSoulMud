//! Soulboy destination search, routing, and auto-walk glue.
use bevy::prelude::*;
use grim::components::Name as GrimName;
use grim::events::{Command, EngineCommand, InfoMessage};
use grim::navigation::{
    any_match, query_over_limit, route_map, search, SearchOutcome, QUERY_TOO_LONG,
};
use grim::{CarriedBy, Character, InRoom, Object};

mod hub;

pub use grim::navigation::RoomTerrain;
pub(crate) use grim::navigation::{cancel, concealed_rooms};

pub(crate) fn register(app: &mut App) {
    app.insert_resource(grim::navigation::NavigationHooks {
        brand: "Soulboy",
        step_interval_secs: grim::navigation::STEP_INTERVAL_SECS,
        can_navigate: need_soulboy,
        is_exit_blocked: gate_locked,
        can_step: savage_soul_can_step,
        command_pauses_walk: savage_soul_pauses,
        npc_listed,
    });
    app.add_plugins(grim::navigation::NavigationPlugin);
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

fn has_soulboy_world(world: &World, actor: Entity) -> bool {
    world
        .try_query_filtered::<(&GrimName, &CarriedBy), With<Object>>()
        .map(|mut query| {
            query
                .iter(world)
                .any(|(name, held)| held.carrier == actor && name.0.eq_ignore_ascii_case("soulboy"))
        })
        .unwrap_or(false)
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

fn seated(world: &World, actor: Entity) -> bool {
    world.get::<Character>(actor).is_some_and(|c| {
        c.game_state.contains_key("posture") || c.game_state.contains_key("posture_display")
    })
}

fn savage_soul_can_step(world: &mut World, actor: Entity) -> Result<(), String> {
    if crate::savage_soul::in_combat(world, actor) {
        return Err("Soulboy stops auto-walk: you are in combat.".into());
    }
    if seated(world, actor) {
        return Err("Soulboy stops auto-walk: stand up first.".into());
    }
    let blocked = world
        .get::<crate::savage_rules::SoulData>(actor)
        .is_some_and(|s| !s.can_move())
        || world
            .get::<Character>(actor)
            .is_some_and(|c| c.game_state.contains_key("action_restriction"));
    if blocked {
        Err("Soulboy stops auto-walk: you cannot move right now.".into())
    } else {
        Ok(())
    }
}

fn start_ready(world: &mut World, actor: Entity) -> Result<(), String> {
    need_soulboy(world, actor)?;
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
    Ok(())
}

fn quest_ok(world: &World, actor: Entity) -> bool {
    world
        .get::<Character>(actor)
        .and_then(|c| c.game_state.get("quests"))
        .and_then(|v| v.as_array())
        .is_some_and(|quests| {
            quests
                .iter()
                .filter_map(|v| v.as_str())
                .any(|q| matches!(q, "Escape from Royal Oak" | "Savior of Royal Oak"))
        })
}

fn gate_locked(world: &World, actor: Entity, from: &grim::Room, dir: grim::Cardinal) -> bool {
    from.friendly_id == "romainstwallgate"
        && dir == grim::Cardinal::South
        && (!quest_ok(world, actor) || !has_soulboy_world(world, actor))
}

fn npc_listed(world: &World, entity: Entity) -> bool {
    world
        .get::<crate::savage_rules::SoulData>(entity)
        .is_none_or(|soul| !soul.is_incapacitated())
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or("")
}

fn soulboy_nav(arg: &str) -> bool {
    matches!(
        first_word(arg).to_ascii_lowercase().as_str(),
        "walk" | "go" | "nav" | "to" | "autowalk" | "stop" | "cancel"
    )
}

fn activate_soulboy_nav(arg: &str) -> bool {
    let mut words = arg.split_whitespace();
    words
        .next()
        .is_some_and(|h| h.eq_ignore_ascii_case("soulboy"))
        && words.next().is_some_and(|sub| {
            matches!(
                sub.to_ascii_lowercase().as_str(),
                "walk" | "go" | "nav" | "to" | "autowalk" | "stop" | "cancel"
            )
        })
}

fn savage_soul_pauses(cmd: &Command) -> bool {
    match cmd {
        Command::Move { .. } | Command::Recall | Command::Goto { .. } | Command::Quit => true,
        Command::SavageSoul { verb, arg } => {
            let verb = verb.to_ascii_lowercase();
            matches!(
                verb.as_str(),
                "stop" | "autowalk" | "kill" | "attack" | "trample" | "stomp"
            ) || (verb == "soulboy" && soulboy_nav(arg))
                || (verb == "activate" && activate_soulboy_nav(arg))
        }
        _ => false,
    }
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
    if query_over_limit(query) {
        return Err(QUERY_TOO_LONG.into());
    }
    let start = world
        .get::<InRoom>(actor)
        .map(|r| r.room)
        .ok_or("You are nowhere.")?;
    if !any_match(world, query, actor, start) {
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
                lines.push(format!(
                    "{} steps: {}",
                    steps.len(),
                    grim::navigation::dir_list(&steps)
                ));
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
    grim::navigation::walk_progress(world, actor)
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
    start_ready(world, actor)?;
    grim::navigation::start_walk(world, actor, query)
}
