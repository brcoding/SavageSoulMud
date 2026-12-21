use super::search::{query_over_limit, search, SearchOutcome, QUERY_TOO_LONG};
use super::terrain::RoomTerrain;
use super::{dir_list, has_soulboy, reply, route_map};
use bevy::prelude::*;
use grim::{Cardinal, Character, InRoom};
use std::collections::{HashMap, VecDeque};

pub(crate) const STEP_INTERVAL_SECS: f64 = 0.65;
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
pub(crate) struct AutoWalks {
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
        .get::<grim::Exits>(from)
        .and_then(|e| e.exits.get(&dir).copied())
    else {
        return false;
    };
    let Some(name) = world
        .get::<grim::Doors>(from)
        .and_then(|d| d.doors.get(&dir))
        .filter(|door| !door.hidden && !door.open)
        .map(|door| door.name.clone())
    else {
        return false;
    };
    let back = dir.opposite();
    let reverse_ok = world
        .get::<grim::Exits>(to)
        .and_then(|e| e.exits.get(&back).copied())
        == Some(from);
    if reverse_ok
        && world
            .get::<grim::Doors>(to)
            .and_then(|d| d.doors.get(&back))
            .is_none()
    {
        return false;
    }
    if let Some(mut doors) = world.get_mut::<grim::Doors>(from) {
        if let Some(door) = doors.doors.get_mut(&dir) {
            door.open = true;
        }
    }
    if reverse_ok {
        if let Some(mut doors) = world.get_mut::<grim::Doors>(to) {
            if let Some(door) = doors.doors.get_mut(&back) {
                door.open = true;
            }
        }
    }
    world.write_message(grim::events::DoorEvent {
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
    world.resource::<Time>().elapsed_secs_f64()
}

pub(super) fn visible_closed_door(world: &World, room: Entity, dir: Cardinal) -> bool {
    world
        .get::<grim::Doors>(room)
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
pub(crate) fn cancel(world: &mut World, actor: Entity, notify: bool) -> bool {
    let active = world
        .get_resource::<AutoWalks>()
        .is_some_and(|w| w.walks.contains_key(&actor));
    if active {
        drop_walk(world, actor);
    }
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

fn walk_ready(world: &mut World, actor: Entity) -> Result<Entity, String> {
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
    world
        .get::<InRoom>(actor)
        .map(|r| r.room)
        .ok_or_else(|| "You are nowhere.".into())
}

pub(crate) fn start(world: &mut World, actor: Entity, query: &str) -> Result<(), String> {
    if query_over_limit(query) {
        return Err(QUERY_TOO_LONG.into());
    }
    let start_room = walk_ready(world, actor)?;
    if !super::search::any_match(world, query, actor, start_room) {
        return Err(format!("Soulboy found no match for '{query}'."));
    }
    let routes = route_map(world, actor, start_room);
    match search(world, query, &routes, actor) {
        SearchOutcome::NotFound => Err(format!("Soulboy found no match for '{query}'.")),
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
        return Err(format!("Soulboy found no match for '{query}'."));
    };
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
            format!("Soulboy found {display_name}, but no passable route is available from here."),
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
        .walks
        .get(&actor)
        .map(|w| w.self_commands.clone())
        .unwrap_or_default();
    if world.resource::<AutoWalks>().walks.contains_key(&actor) {
        let mut walks = world.resource_mut::<AutoWalks>();
        walks.revoke_in_flight(actor);
    }
    world.resource_mut::<AutoWalks>().walks.insert(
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
}
