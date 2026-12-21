//! Weighted room graph and Dijkstra routes for Soulboy.
use super::terrain::{room_terrain, RoomTerrain};
use bevy::prelude::*;
use grim::{
    Cardinal, CarriedBy, Character, DarkVision, Door, Doors, Exits, LightSource, Room, RoomDarkness,
};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

#[derive(Clone, Debug)]
pub(crate) struct RouteMap {
    pub start: Entity,
    pub best: HashMap<Entity, (u32, u32)>,
    pub parent: HashMap<Entity, (Entity, Cardinal)>,
}

impl RouteMap {
    pub fn cost(&self, room: Entity) -> Option<u32> {
        self.best.get(&room).map(|(c, _)| *c)
    }

    pub fn steps_to(&self, dest: Entity) -> Option<Vec<(Cardinal, Entity)>> {
        if dest == self.start {
            return Some(Vec::new());
        }
        self.best.get(&dest)?;
        let mut cur = dest;
        let mut rev = Vec::new();
        while cur != self.start {
            let (prev, dir) = *self.parent.get(&cur)?;
            rev.push((dir, cur));
            cur = prev;
        }
        rev.reverse();
        Some(rev)
    }
}

fn dir_rank(dir: Cardinal) -> u8 {
    match dir {
        Cardinal::North => 0,
        Cardinal::East => 1,
        Cardinal::South => 2,
        Cardinal::West => 3,
        Cardinal::Up => 4,
        Cardinal::Down => 5,
        Cardinal::Northeast => 6,
        Cardinal::Northwest => 7,
        Cardinal::Southeast => 8,
        Cardinal::Southwest => 9,
    }
}

fn actor_has_light(world: &mut World, actor: Entity) -> bool {
    if world.get::<DarkVision>(actor).is_some() || world.get::<LightSource>(actor).is_some() {
        return true;
    }
    world
        .query_filtered::<&CarriedBy, With<LightSource>>()
        .iter(world)
        .any(|held| held.carrier == actor)
}

fn lit_rooms(world: &mut World) -> HashSet<Entity> {
    world
        .query_filtered::<&grim::InRoom, With<LightSource>>()
        .iter(world)
        .map(|placed| placed.room)
        .collect()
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

fn gate_locked(world: &mut World, actor: Entity, from: &Room, dir: Cardinal) -> bool {
    from.friendly_id == "romainstwallgate"
        && dir == Cardinal::South
        && (!quest_ok(world, actor) || !super::has_soulboy(world, actor))
}

fn door_at(world: &World, room: Entity, dir: Cardinal) -> Option<Door> {
    world
        .get::<Doors>(room)
        .and_then(|d| d.doors.get(&dir).cloned())
}

pub(crate) fn step_cost(
    world: &mut World,
    actor: Entity,
    from: Entity,
    dir: Cardinal,
    to: Entity,
    actor_lit: bool,
    lit: &HashSet<Entity>,
) -> Option<u32> {
    let from_room = world.get::<Room>(from)?.clone_room();
    if let Some(door) = door_at(world, from, dir) {
        if door.hidden && !door.open {
            return None;
        }
    }
    if gate_locked(world, actor, &from_room, dir) {
        return None;
    }
    let terrain = room_terrain(world, to);
    if matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable) {
        return None;
    }
    let mut cost = 10u32;
    if let Some(door) = door_at(world, from, dir) {
        if !door.hidden && !door.open {
            cost += 5;
        }
    }
    if world.get::<RoomDarkness>(to).is_some() && !actor_lit && !lit.contains(&to) {
        cost += 70;
    }
    if terrain == RoomTerrain::Rough {
        cost += 140;
    }
    Some(cost)
}

trait CloneRoom {
    fn clone_room(&self) -> Room;
}
impl CloneRoom for Room {
    fn clone_room(&self) -> Room {
        Room {
            id: self.id,
            friendly_id: self.friendly_id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            area: self.area,
        }
    }
}

/// Snapshot weighted routes from `start_room` for this actor.
pub(crate) fn route_map(world: &mut World, actor: Entity, start_room: Entity) -> RouteMap {
    let mut best: HashMap<Entity, (u32, u32, u8, String)> = HashMap::new();
    let mut parent: HashMap<Entity, (Entity, Cardinal)> = HashMap::new();
    let start_id = world
        .get::<Room>(start_room)
        .map(|r| r.friendly_id.clone())
        .unwrap_or_default();
    best.insert(start_room, (0, 0, 0, start_id));
    let mut heap = BinaryHeap::new();
    heap.push(Reverse((0u32, 0u32, 0u8, String::new(), start_room)));
    let actor_lit = actor_has_light(world, actor);
    let lit = lit_rooms(world);
    while let Some(Reverse((cost, hops, _, _, room))) = heap.pop() {
        let Some(&(best_cost, best_hops, _, _)) = best.get(&room) else {
            continue;
        };
        if (cost, hops) > (best_cost, best_hops) {
            continue;
        }
        let exits: Vec<(Cardinal, Entity)> = world
            .get::<Exits>(room)
            .map(|e| {
                let mut dirs: Vec<_> = e.exits.iter().map(|(d, t)| (*d, *t)).collect();
                dirs.sort_by_key(|(d, _)| *d);
                dirs
            })
            .unwrap_or_default();
        for (dir, to) in exits {
            let Some(step) = step_cost(world, actor, room, dir, to, actor_lit, &lit) else {
                continue;
            };
            let next_cost = cost.saturating_add(step);
            let next_hops = hops.saturating_add(1);
            let fid = world
                .get::<Room>(to)
                .map(|r| r.friendly_id.clone())
                .unwrap_or_default();
            let rank = dir_rank(dir);
            let key = (next_cost, next_hops, rank, fid.clone());
            let better = match best.get(&to) {
                None => true,
                Some((c, h, r, id)) => key < (*c, *h, *r, id.clone()),
            };
            if better {
                best.insert(to, (next_cost, next_hops, rank, fid.clone()));
                parent.insert(to, (room, dir));
                heap.push(Reverse((next_cost, next_hops, rank, fid, to)));
            }
        }
    }
    RouteMap {
        start: start_room,
        best: best
            .into_iter()
            .map(|(e, (c, h, _, _))| (e, (c, h)))
            .collect(),
        parent,
    }
}

fn closed_hidden(world: &World, room: Entity, dir: Cardinal) -> bool {
    door_at(world, room, dir).is_some_and(|d| d.hidden && !d.open)
}

fn exits_of(world: &World, room: Entity) -> Vec<(Cardinal, Entity)> {
    world
        .get::<Exits>(room)
        .map(|e| e.exits.iter().map(|(d, t)| (*d, *t)).collect())
        .unwrap_or_default()
}

fn bfs(
    world: &World,
    seeds: impl IntoIterator<Item = Entity>,
    skip_hidden: bool,
) -> HashSet<Entity> {
    let mut seen = HashSet::new();
    let mut q = std::collections::VecDeque::new();
    for seed in seeds {
        if seen.insert(seed) {
            q.push_back(seed);
        }
    }
    while let Some(room) = q.pop_front() {
        for (dir, to) in exits_of(world, room) {
            if skip_hidden && closed_hidden(world, room, dir) {
                continue;
            }
            if seen.insert(to) {
                q.push_back(to);
            }
        }
    }
    seen
}

/// Rooms behind closed hidden doors and not otherwise visible from `start`.
pub(crate) fn concealed_rooms(world: &World, start: Entity) -> HashSet<Entity> {
    let visible = bfs(world, [start], true);
    let mut seeds = Vec::new();
    for room in &visible {
        for (dir, to) in exits_of(world, *room) {
            if closed_hidden(world, *room, dir) {
                seeds.push(to);
            }
        }
    }
    let behind = bfs(world, seeds, false);
    behind.difference(&visible).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use grim::{Character, GrimId};
    use std::collections::HashMap;

    fn spawn_room(world: &mut World, slug: &str, name: &str, desc: &str) -> Entity {
        world
            .spawn((
                Room {
                    id: GrimId::new(),
                    friendly_id: slug.into(),
                    name: name.into(),
                    description: desc.into(),
                    area: Entity::PLACEHOLDER,
                },
                Exits::default(),
            ))
            .id()
    }

    fn link(world: &mut World, a: Entity, dir: Cardinal, b: Entity) {
        world.get_mut::<Exits>(a).unwrap().exits.insert(dir, b);
        world
            .get_mut::<Exits>(b)
            .unwrap()
            .exits
            .insert(dir.opposite(), a);
    }

    fn actor_in(world: &mut World, room: Entity) -> Entity {
        world
            .spawn((
                Character {
                    credits: 0,
                    id: GrimId::new(),
                    account_id: GrimId::new(),
                    created_at: chrono::Utc::now(),
                    last_room: None,
                    roles: Vec::new(),
                    class: String::new(),
                    title: None,
                    restrings: HashMap::new(),
                    config: HashMap::new(),
                    game_state: HashMap::new(),
                },
                grim::InRoom { room },
            ))
            .id()
    }

    #[test]
    fn avoids_water_rough_dark_hidden_and_gate() {
        let mut world = World::new();
        let start = spawn_room(&mut world, "start", "Start", "A dry hall.");
        let water = spawn_room(
            &mut world,
            "morlocklakewater02",
            "South Tully Lake",
            "The surface of the water bubbles.",
        );
        let shore = spawn_room(&mut world, "shore", "Tully Lake Docks", "A dry dock.");
        let rough = spawn_room(&mut world, "bog", "Bog", "A muddy swamp.");
        let road_a = spawn_room(&mut world, "roada", "Road A", "A dry road.");
        let road_b = spawn_room(&mut world, "roadb", "Road B", "A dry road.");
        let goal = spawn_room(&mut world, "goal", "Goal", "A dry goal.");
        link(&mut world, start, Cardinal::East, water);
        link(&mut world, start, Cardinal::South, shore);
        link(&mut world, shore, Cardinal::East, goal);
        link(&mut world, start, Cardinal::North, rough);
        link(&mut world, rough, Cardinal::East, goal);
        link(&mut world, start, Cardinal::West, road_a);
        link(&mut world, road_a, Cardinal::North, road_b);
        link(&mut world, road_b, Cardinal::East, goal);
        let actor = actor_in(&mut world, start);
        let map = route_map(&mut world, actor, start);
        assert!(map.cost(water).is_none());
        let steps = map.steps_to(goal).expect("goal");
        assert!(steps.iter().all(|(_, r)| *r != rough && *r != water));

        let mut world = World::new();
        let start = spawn_room(&mut world, "s2", "Start", "Hall.");
        let dark = spawn_room(&mut world, "d2", "Dark", "Dark.");
        world.entity_mut(dark).insert(RoomDarkness);
        let lit = spawn_room(&mut world, "l2", "Lit", "Lit.");
        let end = spawn_room(&mut world, "e2", "End", "End.");
        link(&mut world, start, Cardinal::East, dark);
        link(&mut world, dark, Cardinal::East, end);
        link(&mut world, start, Cardinal::South, lit);
        link(&mut world, lit, Cardinal::East, end);
        let actor = actor_in(&mut world, start);
        let map = route_map(&mut world, actor, start);
        let steps = map.steps_to(end).unwrap();
        assert!(steps.iter().all(|(_, r)| *r != dark));
        world.entity_mut(actor).insert(DarkVision);
        let map = route_map(&mut world, actor, start);
        assert_eq!(map.steps_to(end).unwrap().len(), 2);

        let mut world = World::new();
        let start = spawn_room(&mut world, "s3", "Start", "Hall.");
        let secret = spawn_room(&mut world, "sec", "Secret", "Hidden.");
        let open = spawn_room(&mut world, "opn", "Open", "Open.");
        link(&mut world, start, Cardinal::Down, secret);
        link(&mut world, start, Cardinal::East, open);
        world.entity_mut(start).insert(Doors {
            doors: HashMap::from([(
                Cardinal::Down,
                Door {
                    name: "secret".into(),
                    keywords: vec![],
                    open: false,
                    hidden: true,
                },
            )]),
        });
        let actor = actor_in(&mut world, start);
        let map = route_map(&mut world, actor, start);
        assert!(map.cost(secret).is_none());
        assert!(map.cost(open).is_some());

        let mut world = World::new();
        let gate = spawn_room(&mut world, "romainstwallgate", "Gate", "Wall.");
        let south = spawn_room(&mut world, "road", "Road", "South.");
        link(&mut world, gate, Cardinal::South, south);
        let actor = actor_in(&mut world, gate);
        assert!(route_map(&mut world, actor, gate).cost(south).is_none());
    }

    #[test]
    fn carried_light_beats_floor_lamp_in_start_room() {
        let mut world = World::new();
        let start = spawn_room(&mut world, "start", "Start", "Hall.");
        let dark = spawn_room(&mut world, "dark", "Dark", "Dark.");
        world.entity_mut(dark).insert(RoomDarkness);
        let end = spawn_room(&mut world, "end", "End", "End.");
        let lit = spawn_room(&mut world, "lit", "Lit", "Lit.");
        let mid = spawn_room(&mut world, "mid", "Mid", "Mid.");
        link(&mut world, start, Cardinal::East, dark);
        link(&mut world, dark, Cardinal::East, end);
        link(&mut world, start, Cardinal::South, lit);
        link(&mut world, lit, Cardinal::East, mid);
        link(&mut world, mid, Cardinal::East, end);
        let actor = actor_in(&mut world, start);
        let dark_path = |world: &mut World| {
            route_map(world, actor, start)
                .steps_to(end)
                .unwrap()
                .iter()
                .any(|(_, r)| *r == dark)
        };
        assert!(!dark_path(&mut world));
        let lamp = world
            .spawn((LightSource, CarriedBy { carrier: actor }))
            .id();
        assert!(dark_path(&mut world));
        world.despawn(lamp);
        world.spawn((LightSource, grim::InRoom { room: start }));
        assert!(!dark_path(&mut world));
        world.spawn((LightSource, grim::InRoom { room: dark }));
        assert!(dark_path(&mut world));
    }

    #[test]
    fn visible_closed_doors_one_way_exits_and_unlocked_gate() {
        let mut world = World::new();
        let start = spawn_room(&mut world, "s", "Start", "Hall.");
        let dest = spawn_room(&mut world, "d", "Dest", "Hall.");
        link(&mut world, start, Cardinal::East, dest);
        world.entity_mut(start).insert(Doors {
            doors: HashMap::from([(
                Cardinal::East,
                Door {
                    name: "oak".into(),
                    keywords: vec![],
                    open: false,
                    hidden: false,
                },
            )]),
        });
        let actor = actor_in(&mut world, start);
        assert!(route_map(&mut world, actor, start).cost(dest).is_some());

        let mut world = World::new();
        let a = spawn_room(&mut world, "a", "A", "Hall.");
        let b = spawn_room(&mut world, "b", "B", "Hall.");
        world
            .get_mut::<Exits>(a)
            .unwrap()
            .exits
            .insert(Cardinal::East, b);
        let actor = actor_in(&mut world, a);
        assert!(route_map(&mut world, actor, a).cost(b).is_some());
        assert!(route_map(&mut world, actor, b).cost(a).is_none());

        let mut world = World::new();
        let gate = spawn_room(&mut world, "romainstwallgate", "Gate", "Wall.");
        let south = spawn_room(&mut world, "road", "Road", "South.");
        link(&mut world, gate, Cardinal::South, south);
        let actor = actor_in(&mut world, gate);
        world
            .get_mut::<Character>(actor)
            .unwrap()
            .game_state
            .insert("quests".into(), serde_json::json!(["Savior of Royal Oak"]));
        world.spawn((
            grim::Object,
            grim::components::Name("Soulboy".into()),
            CarriedBy { carrier: actor },
        ));
        assert!(route_map(&mut world, actor, gate).cost(south).is_some());
    }

    #[test]
    fn closed_hidden_doors_conceal_rooms_until_opened() {
        let mut world = World::new();
        let start = spawn_room(&mut world, "tavern", "Tavern", "Hall.");
        let cellar = spawn_room(&mut world, "cellar", "Cellar", "Dust.");
        let lake = spawn_room(
            &mut world,
            "lake",
            "Lake",
            "The surface of the water bubbles.",
        );
        link(&mut world, start, Cardinal::Down, cellar);
        link(&mut world, start, Cardinal::East, lake);
        world.entity_mut(start).insert(Doors {
            doors: HashMap::from([(
                Cardinal::Down,
                Door {
                    name: "secret".into(),
                    keywords: vec![],
                    open: false,
                    hidden: true,
                },
            )]),
        });
        let hidden = concealed_rooms(&world, start);
        assert!(hidden.contains(&cellar));
        assert!(!hidden.contains(&lake));
        world
            .get_mut::<Doors>(start)
            .unwrap()
            .doors
            .get_mut(&Cardinal::Down)
            .unwrap()
            .open = true;
        assert!(!concealed_rooms(&world, start).contains(&cellar));
    }
}
