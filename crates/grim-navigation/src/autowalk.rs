use super::routing::route_map;
use super::search::{any_match, query_over_limit, search, SearchOutcome, QUERY_TOO_LONG};
use super::terrain::RoomTerrain;
use crate::hooks::hooks;
use bevy::prelude::*;
use grim_actor::{AttemptWalk, InRoom};
use grim_core::events::InfoMessage;
use grim_core::Cardinal;
use grim_world::{Doors, Exits};
use std::collections::{HashMap, VecDeque};

pub const STEP_INTERVAL_SECS: f64 = 0.65;

pub fn short_dir(dir: Cardinal) -> &'static str {
    match dir {
        Cardinal::North => "n",
        Cardinal::East => "e",
        Cardinal::South => "s",
        Cardinal::West => "w",
        Cardinal::Up => "u",
        Cardinal::Down => "d",
        Cardinal::Northeast => "ne",
        Cardinal::Northwest => "nw",
        Cardinal::Southeast => "se",
        Cardinal::Southwest => "sw",
    }
}

pub fn dir_list(steps: &[(Cardinal, Entity)]) -> String {
    steps
        .iter()
        .map(|(d, _)| short_dir(*d))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn reply(world: &mut World, actor: Entity, text: impl Into<String>) {
    world.write_message(InfoMessage {
        target: actor,
        text: text.into(),
    });
}

pub fn guard_revoked_move(mut walk: On<AttemptWalk>, mut walks: ResMut<AutoWalks>) {
    if walks.consume_revoked(walk.actor, walk.room, walk.direction) {
        walk.event_mut().denied = true;
        walks.clear_pending(walk.actor);
    }
}

pub fn walk_progress(world: &World, actor: Entity) -> Option<(String, usize)> {
    let walk = world.get_resource::<AutoWalks>()?.walks.get(&actor)?;
    let arrived_pending = walk
        .awaiting
        .as_ref()
        .is_some_and(|p| world.get::<InRoom>(actor).map(|r| r.room) == Some(p.expected_to));
    Some((
        walk.destination_name.clone(),
        walk.steps
            .len()
            .saturating_sub(usize::from(arrived_pending)),
    ))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelfCmd {
    Move(Cardinal),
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
    pub in_flight_move: Option<(Entity, Cardinal)>,
    pub paused: bool,
    pub pause_ticks: u8,
}

struct Revoked {
    from: Entity,
    dir: Cardinal,
    tick: u64,
}

#[derive(Resource, Default)]
pub struct AutoWalks {
    pub(super) walks: HashMap<Entity, AutoWalk>,
    revoked_moves: HashMap<Entity, Vec<Revoked>>,
    tick: u64,
}

impl AutoWalks {
    pub(crate) fn consume_revoked(&mut self, actor: Entity, room: Entity, dir: Cardinal) -> bool {
        let Some(list) = self.revoked_moves.get_mut(&actor) else {
            return false;
        };
        let Some(i) = list.iter().position(|r| r.from == room && r.dir == dir) else {
            return false;
        };
        list.remove(i);
        if list.is_empty() {
            self.revoked_moves.remove(&actor);
        }
        true
    }

    pub(super) fn expire_revoked(&mut self) {
        let tick = self.tick;
        self.revoked_moves.retain(|_, list| {
            list.retain(|r| r.tick >= tick);
            !list.is_empty()
        });
    }

    pub(super) fn bump_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }

    pub fn drop_actor(&mut self, actor: Entity) {
        self.revoke_in_flight(actor);
        self.walks.remove(&actor);
    }

    pub(super) fn revoke_in_flight(&mut self, actor: Entity) {
        let tick = self.tick;
        let Some(walk) = self.walks.get_mut(&actor) else {
            return;
        };
        let Some((from, dir)) = walk.in_flight_move.take() else {
            return;
        };
        self.revoked_moves
            .entry(actor)
            .or_default()
            .push(Revoked { from, dir, tick });
    }

    pub(crate) fn clear_pending(&mut self, actor: Entity) {
        if let Some(walk) = self.walks.get_mut(&actor) {
            walk.awaiting = None;
            walk.in_flight_move = None;
        }
    }

    pub(super) fn pause_for_cancel(&mut self, actor: Entity, current_room: Option<Entity>) {
        self.revoke_in_flight(actor);
        if let Some(walk) = self.walks.get_mut(&actor) {
            if let Some(pending) = walk.awaiting.as_ref() {
                if current_room == Some(pending.expected_to) {
                    walk.steps.pop_front();
                }
            }
            walk.awaiting = None;
            walk.in_flight_move = None;
            walk.paused = true;
            walk.pause_ticks = 0;
        }
    }
}

/// Flip a visible closed door in `from` and the reverse side when linked.
pub(super) fn open_visible_door(
    world: &mut World,
    actor: Entity,
    from: Entity,
    dir: Cardinal,
) -> bool {
    let Some(to) = world
        .get::<Exits>(from)
        .and_then(|e| e.exits.get(&dir).copied())
    else {
        return false;
    };
    let Some(name) = world
        .get::<Doors>(from)
        .and_then(|d| d.doors.get(&dir))
        .filter(|door| !door.hidden && !door.open)
        .map(|door| door.name.clone())
    else {
        return false;
    };
    let back = dir.opposite();
    let reverse_ok = world
        .get::<Exits>(to)
        .and_then(|e| e.exits.get(&back).copied())
        == Some(from);
    if reverse_ok
        && world
            .get::<Doors>(to)
            .and_then(|d| d.doors.get(&back))
            .is_none()
    {
        return false;
    }
    if let Some(mut doors) = world.get_mut::<Doors>(from) {
        if let Some(door) = doors.doors.get_mut(&dir) {
            door.open = true;
        }
    }
    if reverse_ok {
        if let Some(mut doors) = world.get_mut::<Doors>(to) {
            if let Some(door) = doors.doors.get_mut(&back) {
                door.open = true;
            }
        }
    }
    world.write_message(grim_core::events::DoorEvent {
        actor,
        from,
        to,
        direction: dir,
        opened: true,
        name,
    });
    true
}

pub(super) fn now(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0)
}

pub(super) fn visible_closed_door(world: &World, room: Entity, dir: Cardinal) -> bool {
    world
        .get::<Doors>(room)
        .and_then(|d| d.doors.get(&dir))
        .is_some_and(|door| !door.hidden && !door.open)
}

pub(super) fn drop_walk(world: &mut World, actor: Entity) {
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        walks.revoke_in_flight(actor);
        walks.walks.remove(&actor);
    }
}

pub(super) fn stop_with(world: &mut World, actor: Entity, text: &str) {
    drop_walk(world, actor);
    reply(world, actor, text);
}

/// Cancel auto-walk. Returns true when a walk was active.
pub fn cancel(world: &mut World, actor: Entity, notify: bool) -> bool {
    let active = world
        .get_resource::<AutoWalks>()
        .is_some_and(|w| w.walks.contains_key(&actor));
    if active {
        drop_walk(world, actor);
    }
    if active && notify {
        let brand = hooks(world).brand;
        reply(world, actor, format!("{brand} stops auto-walk."));
    }
    active
}

fn walk_ready(world: &mut World, actor: Entity) -> Result<Entity, String> {
    let hooks = hooks(world);
    (hooks.can_navigate)(world, actor)?;
    (hooks.can_step)(world, actor)?;
    world
        .get::<InRoom>(actor)
        .map(|r| r.room)
        .ok_or_else(|| "You are nowhere.".into())
}

pub fn start_walk(world: &mut World, actor: Entity, query: &str) -> Result<(), String> {
    if query_over_limit(query) {
        return Err(QUERY_TOO_LONG.into());
    }
    let start_room = walk_ready(world, actor)?;
    let brand = hooks(world).brand;
    if !any_match(world, query, actor, start_room) {
        return Err(format!("{brand} found no match for '{query}'."));
    }
    let routes = route_map(world, actor, start_room);
    match search(world, query, &routes, actor) {
        SearchOutcome::NotFound => Err(format!("{brand} found no match for '{query}'.")),
        found => finish_start(world, actor, query, start_room, found),
    }
}

fn finish_start(
    world: &mut World,
    actor: Entity,
    query: &str,
    start_room: Entity,
    found: SearchOutcome,
) -> Result<(), String> {
    let SearchOutcome::Found {
        room,
        display_name,
        area_name,
        fuzzy,
        route,
        terrain,
        ..
    } = found
    else {
        let brand = hooks(world).brand;
        return Err(format!("{brand} found no match for '{query}'."));
    };
    let policy = hooks(world);
    let brand = policy.brand;
    if room == start_room {
        cancel(world, actor, false);
        reply(
            world,
            actor,
            format!("{brand} chimes: you are already at {display_name}."),
        );
        return Ok(());
    }
    if matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable) {
        cancel(world, actor, false);
        reply(
            world,
            actor,
            format!(
                "{brand} found {display_name}, but will not route into water or impassable terrain."
            ),
        );
        return Ok(());
    }
    let Some(steps) = route.filter(|s| !s.is_empty()) else {
        cancel(world, actor, false);
        reply(
            world,
            actor,
            format!("{brand} found {display_name}, but no passable route is available from here."),
        );
        return Ok(());
    };
    let mut lines = Vec::new();
    if fuzzy {
        lines.push(format!(
            "{brand} matched '{query}' to {display_name} ({area_name})."
        ));
    }
    lines.push(format!(
        "{brand} plots a route to {display_name} ({} steps: {}). Walking... Use 'stop' or move to cancel.",
        steps.len(),
        dir_list(&steps)
    ));
    reply(world, actor, lines.join("\n"));
    world.init_resource::<AutoWalks>();
    let started = now(world) + policy.step_interval_secs;
    let carried = world
        .get_resource::<AutoWalks>()
        .and_then(|w| w.walks.get(&actor).map(|walk| walk.self_commands.clone()))
        .unwrap_or_default();
    if world
        .get_resource::<AutoWalks>()
        .is_some_and(|w| w.walks.contains_key(&actor))
    {
        if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
            walks.revoke_in_flight(actor);
        }
    }
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        walks.walks.insert(
            actor,
            AutoWalk {
                destination: room,
                destination_name: display_name,
                steps: steps.into(),
                next_step_at: started,
                awaiting: None,
                self_commands: carried,
                armed: false,
                in_flight_move: None,
                paused: false,
                pause_ticks: 0,
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_acks_committed_step() {
        let mut world = World::new();
        let actor = world.spawn_empty().id();
        let from = world.spawn_empty().id();
        let to = world.spawn_empty().id();
        let dest = world.spawn_empty().id();
        let mut walks = AutoWalks::default();
        walks.walks.insert(
            actor,
            AutoWalk {
                destination: dest,
                destination_name: "Dest".into(),
                steps: VecDeque::from([(Cardinal::North, to), (Cardinal::East, dest)]),
                next_step_at: 0.0,
                awaiting: Some(PendingStep {
                    from,
                    dir: Cardinal::North,
                    expected_to: to,
                    opened_door: false,
                    ticks: 0,
                }),
                self_commands: Vec::new(),
                armed: true,
                in_flight_move: Some((from, Cardinal::North)),
                paused: false,
                pause_ticks: 0,
            },
        );
        walks.pause_for_cancel(actor, Some(to));
        let walk = walks.walks.get(&actor).unwrap();
        assert_eq!(walk.steps.front().copied(), Some((Cardinal::East, dest)));
        assert!(walk.awaiting.is_none());
        assert!(walk.paused);
    }

    #[test]
    fn pause_at_destination_pops_committed_step() {
        let mut world = World::new();
        let actor = world.spawn_empty().id();
        let from = world.spawn_empty().id();
        let dest = world.spawn_empty().id();
        let mut walks = AutoWalks::default();
        walks.walks.insert(
            actor,
            AutoWalk {
                destination: dest,
                destination_name: "Dest".into(),
                steps: VecDeque::from([(Cardinal::North, dest)]),
                next_step_at: 0.0,
                awaiting: Some(PendingStep {
                    from,
                    dir: Cardinal::North,
                    expected_to: dest,
                    opened_door: false,
                    ticks: 0,
                }),
                self_commands: Vec::new(),
                armed: true,
                in_flight_move: Some((from, Cardinal::North)),
                paused: false,
                pause_ticks: 0,
            },
        );
        walks.pause_for_cancel(actor, Some(dest));
        let walk = walks.walks.get(&actor).unwrap();
        assert!(walk.steps.is_empty());
        assert!(walk.awaiting.is_none());
        assert_eq!(walk.destination, dest);
        assert!(walk.paused);
    }

    #[test]
    fn walk_progress_drops_arrived_pending_step() {
        let mut world = World::new();
        let actor = world.spawn_empty().id();
        let from = world.spawn_empty().id();
        let to = world.spawn_empty().id();
        let dest = world.spawn_empty().id();
        world.entity_mut(actor).insert(InRoom { room: from });
        let mut walks = AutoWalks::default();
        walks.walks.insert(
            actor,
            AutoWalk {
                destination: dest,
                destination_name: "Dest".into(),
                steps: VecDeque::from([(Cardinal::North, to), (Cardinal::East, dest)]),
                next_step_at: 0.0,
                awaiting: Some(PendingStep {
                    from,
                    dir: Cardinal::North,
                    expected_to: to,
                    opened_door: false,
                    ticks: 0,
                }),
                self_commands: Vec::new(),
                armed: true,
                in_flight_move: Some((from, Cardinal::North)),
                paused: false,
                pause_ticks: 0,
            },
        );
        world.insert_resource(walks);
        assert_eq!(walk_progress(&world, actor), Some(("Dest".into(), 2)));
        world.entity_mut(actor).insert(InRoom { room: to });
        assert_eq!(walk_progress(&world, actor), Some(("Dest".into(), 1)));
    }
}
