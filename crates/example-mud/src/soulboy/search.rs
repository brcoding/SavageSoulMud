//! Loose destination search for Soulboy.
use super::routing::{concealed_rooms, RouteMap};
use super::terrain::{room_terrain, RoomTerrain};
use bevy::prelude::*;
use grim::components::Name as GrimName;
use grim::{Area, Character, Creature, InRoom, Room};
use std::collections::HashSet;

pub(crate) const QUERY_TOO_LONG: &str = "Keep location queries under 64 characters.";

pub(crate) fn query_over_limit(query: &str) -> bool {
    let n = normalize(query);
    n.chars().count() > 64 || n.split_whitespace().count() > 8
}

#[derive(Debug)]
pub(crate) enum SearchOutcome {
    Found {
        room: Entity,
        display_name: String,
        area_name: String,
        fuzzy: bool,
        route: Option<Vec<(grim::Cardinal, Entity)>>,
        terrain: RoomTerrain,
        alternatives: Vec<String>,
    },
    NotFound,
}

pub(crate) fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            space = false;
        } else if !out.is_empty() && !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim().to_string()
}

pub(crate) fn damerau(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                dp[i][j] = dp[i][j].min(dp[i - 2][j - 2] + 1);
            }
        }
    }
    dp[n][m]
}

fn token_budget(len: usize) -> usize {
    match len {
        0..=2 => 0,
        3..=4 => 1,
        5..=8 => 2,
        _ => 3,
    }
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

fn prefix_tokens(query: &str, cand: &str) -> bool {
    let q = words(query);
    let c = words(cand);
    !q.is_empty() && q.iter().all(|qt| c.iter().any(|cw| cw.starts_with(qt)))
}

fn damerau_within(a: &str, b: &str, max_edits: usize) -> Option<usize> {
    if a.chars().count().abs_diff(b.chars().count()) > max_edits {
        return None;
    }
    let d = damerau(a, b);
    (d <= max_edits).then_some(d)
}

fn fuzzy_tokens(query: &str, cand: &str) -> Option<usize> {
    let q = words(query);
    let c = words(cand);
    if q.is_empty() {
        return None;
    }
    let mut cost = 0;
    for qt in q {
        let budget = token_budget(qt.len());
        let best = c
            .iter()
            .filter_map(|cw| damerau_within(qt, cw, budget))
            .min()?;
        cost += best;
    }
    Some(cost)
}

fn whole_budget(query: &str) -> usize {
    let n = query.chars().filter(|c| !c.is_whitespace()).count();
    1.max(3.min(n / 3))
}

fn whole_fuzzy(query: &str, cand: &str) -> Option<usize> {
    let budget = whole_budget(query);
    let nq = normalize(query);
    let nc = normalize(cand);
    let compact_q: String = nq.chars().filter(|c| !c.is_whitespace()).collect();
    let compact_c: String = nc.chars().filter(|c| !c.is_whitespace()).collect();
    let d1 = damerau_within(&nq, &nc, budget);
    let d2 = damerau_within(&compact_q, &compact_c, budget);
    match (d1, d2) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn short_query(query: &str) -> bool {
    normalize(query).chars().count() < 3
}

fn score_text(query: &str, cand: &str, npc: bool, area_exact: bool) -> Option<(u8, usize)> {
    let q = normalize(query);
    let c = normalize(cand);
    if q.is_empty() || c.is_empty() {
        return None;
    }
    if q == c {
        return Some((if npc || area_exact { 1 } else { 0 }, 0));
    }
    if short_query(query) {
        return None;
    }
    if !npc && (c.starts_with(&q) || words(&c).iter().any(|w| w.starts_with(&q))) {
        return Some((1, 0));
    }
    if c.contains(&q) || prefix_tokens(&q, &c) {
        return Some((2, 0));
    }
    if let Some(cost) = fuzzy_tokens(&q, &c) {
        return Some((3, cost));
    }
    whole_fuzzy(&q, &c).map(|cost| (3, cost))
}

struct Hit {
    room: Entity,
    display_name: String,
    area_name: String,
    friendly_id: String,
    tier: u8,
    is_npc: bool,
    edit_cost: usize,
    blocked: bool,
    unreachable: bool,
    route_cost: u32,
    name_len: usize,
}

fn rank_key(h: &Hit) -> (u8, bool, usize, bool, bool, u32, usize, String) {
    let close = h.tier <= 1;
    let blocked_rank = !close && h.blocked;
    (
        h.tier,
        h.is_npc,
        h.edit_cost,
        blocked_rank,
        h.unreachable,
        h.route_cost,
        h.name_len,
        h.friendly_id.clone(),
    )
}

fn hidden_for(world: &World, actor: Entity, start: Entity) -> HashSet<Entity> {
    if world.get::<Character>(actor).is_some_and(|c| c.is_admin()) {
        HashSet::new()
    } else {
        concealed_rooms(world, start)
    }
}

fn room_hits(world: &mut World, query: &str, hidden: &HashSet<Entity>) -> Vec<Hit> {
    let mut hits = Vec::new();
    let rooms: Vec<(Entity, String, String, Entity)> = world
        .query::<(Entity, &Room)>()
        .iter(world)
        .map(|(e, r)| (e, r.name.clone(), r.friendly_id.clone(), r.area))
        .collect();
    for (entity, name, friendly_id, area_ent) in rooms {
        if hidden.contains(&entity) {
            continue;
        }
        let area = world.get::<Area>(area_ent);
        let area_name = area.map(|a| a.name.clone()).unwrap_or_default();
        let area_id = area.map(|a| a.friendly_id.clone()).unwrap_or_default();
        let labels = [
            name.clone(),
            friendly_id.clone(),
            format!("{area_name} {name}"),
            format!("{area_id} {name}"),
        ];
        let mut best: Option<(u8, usize)> = None;
        let multi = normalize(query).contains(' ');
        for (i, label) in labels.iter().enumerate() {
            if i >= 2 && !multi {
                continue;
            }
            if let Some(score) = score_text(
                query,
                label,
                false,
                i >= 2 && normalize(query) == normalize(label),
            ) {
                best = Some(best.map_or(score, |b| b.min(score)));
            }
        }
        if !short_query(query) && area.is_some_and(|a| normalize(&a.name) == normalize(query)) {
            best = Some(best.map_or((1, 0), |b| b.min((1, 0))));
        }
        let Some((tier, edit_cost)) = best else {
            continue;
        };
        let terrain = room_terrain(world, entity);
        hits.push(Hit {
            room: entity,
            display_name: name.clone(),
            area_name,
            friendly_id,
            tier,
            is_npc: false,
            edit_cost,
            blocked: matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable),
            unreachable: false,
            route_cost: 0,
            name_len: name.len(),
        });
    }
    hits
}

fn npc_hits(world: &mut World, query: &str, hidden: &HashSet<Entity>) -> Vec<Hit> {
    let npcs: Vec<(String, Entity)> = world
        .query_filtered::<(
            &GrimName,
            &InRoom,
            Option<&crate::savage_rules::SoulData>,
        ), With<Creature>>()
        .iter(world)
        .filter(|(_, _, soul)| soul.is_none_or(|s| !s.is_incapacitated()))
        .map(|(n, loc, _)| (n.0.clone(), loc.room))
        .collect();
    let mut hits = Vec::new();
    for (name, room) in npcs {
        if hidden.contains(&room) {
            continue;
        }
        let Some((tier, edit_cost)) = score_text(query, &name, true, false) else {
            continue;
        };
        let Some(r) = world.get::<Room>(room) else {
            continue;
        };
        let friendly_id = r.friendly_id.clone();
        let area = r.area;
        let area_name = world
            .get::<Area>(area)
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let terrain = room_terrain(world, room);
        hits.push(Hit {
            room,
            display_name: name.clone(),
            area_name,
            friendly_id,
            tier,
            is_npc: true,
            edit_cost,
            blocked: matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable),
            unreachable: false,
            route_cost: 0,
            name_len: name.len(),
        });
    }
    hits
}

fn apply_routes(hits: &mut [Hit], routes: &RouteMap) {
    for hit in hits {
        let route_cost = routes.cost(hit.room).unwrap_or(u32::MAX);
        hit.route_cost = route_cost;
        hit.unreachable = route_cost == u32::MAX && hit.room != routes.start;
    }
}

pub(crate) fn any_match(world: &mut World, query: &str, actor: Entity, start: Entity) -> bool {
    if query_over_limit(query) {
        return false;
    }
    let hidden = hidden_for(world, actor, start);
    !room_hits(world, query, &hidden).is_empty() || !npc_hits(world, query, &hidden).is_empty()
}

/// Find the best room or NPC destination for `query`.
pub(crate) fn search(
    world: &mut World,
    query: &str,
    routes: &RouteMap,
    actor: Entity,
) -> SearchOutcome {
    if query_over_limit(query) {
        return SearchOutcome::NotFound;
    }
    let hidden = hidden_for(world, actor, routes.start);
    let mut hits = room_hits(world, query, &hidden);
    hits.extend(npc_hits(world, query, &hidden));
    apply_routes(&mut hits, routes);
    hits.sort_by_key(rank_key);
    let Some(best) = hits.first() else {
        return SearchOutcome::NotFound;
    };
    let alternatives = hits
        .iter()
        .skip(1)
        .filter(|h| h.display_name != best.display_name || h.room != best.room)
        .take(3)
        .map(|h| format!("{} ({})", h.display_name, h.area_name))
        .collect();
    SearchOutcome::Found {
        room: best.room,
        display_name: best.display_name.clone(),
        area_name: best.area_name.clone(),
        fuzzy: best.tier == 3,
        route: routes.steps_to(best.room),
        terrain: room_terrain(world, best.room),
        alternatives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soulboy::routing::route_map;
    use grim::{Exits, GrimId};

    fn spawn_area(world: &mut World) -> Entity {
        world
            .spawn(Area {
                id: GrimId::new(),
                friendly_id: "foundry-works".into(),
                name: "Southfield Foundry Works".into(),
            })
            .id()
    }

    fn spawn_room(world: &mut World, area: Entity, slug: &str, name: &str) -> Entity {
        world
            .spawn((
                Room {
                    id: GrimId::new(),
                    friendly_id: slug.into(),
                    name: name.into(),
                    description: "A dry hall.".into(),
                    area,
                },
                Exits::default(),
            ))
            .id()
    }

    #[test]
    fn matches_exact_prefix_typos_and_rejects_garbage() {
        assert_eq!(damerau("foudnry", "foundry"), 1);
        assert_eq!(normalize("Foundry, Concourse!"), "foundry concourse");
        let mut world = World::new();
        let area = spawn_area(&mut world);
        let conc = spawn_room(&mut world, area, "foundry-concourse", "Foundry Concourse");
        let crib = spawn_room(&mut world, area, "foundry-store", "Foundry Supply Crib");
        let south = spawn_room(&mut world, area, "southfieldcityeast02", "East Southfield");
        world
            .get_mut::<Exits>(south)
            .unwrap()
            .exits
            .insert(grim::Cardinal::West, conc);
        world
            .get_mut::<Exits>(conc)
            .unwrap()
            .exits
            .insert(grim::Cardinal::East, south);
        world
            .get_mut::<Exits>(conc)
            .unwrap()
            .exits
            .insert(grim::Cardinal::South, crib);
        world
            .get_mut::<Exits>(crib)
            .unwrap()
            .exits
            .insert(grim::Cardinal::North, conc);
        world.spawn((
            Creature,
            GrimName("Foreman Rigs".into()),
            InRoom { room: conc },
        ));
        let actor = world.spawn_empty().id();
        let routes = route_map(&mut world, actor, south);
        let found = |q: &str, world: &mut World| match search(world, q, &routes, actor) {
            SearchOutcome::Found { room, fuzzy, .. } => (room, fuzzy),
            SearchOutcome::NotFound => panic!("no match for {q}"),
        };
        assert_eq!(found("Foundry Concourse", &mut world).0, conc);
        assert_eq!(found("foundry conc", &mut world).0, conc);
        assert_eq!(found("foun conc", &mut world).0, conc);
        assert_eq!(found("supply crib", &mut world).0, crib);
        assert_eq!(found("faundry concorse", &mut world), (conc, true));
        assert_eq!(found("foudnry", &mut world).0, conc);
        assert_eq!(found("soutfeild", &mut world).0, south);
        assert_eq!(found("suply crb", &mut world).0, crib);
        assert_eq!(found("foundryconcourse", &mut world).0, conc);
        match search(&mut world, "foreman rigs", &routes, actor) {
            SearchOutcome::Found { room, .. } => assert_eq!(room, conc),
            SearchOutcome::NotFound => panic!("npc"),
        }
        assert!(matches!(
            search(&mut world, "xyzzy plugh", &routes, actor),
            SearchOutcome::NotFound
        ));
    }

    #[test]
    fn short_queries_duplicates_and_live_npcs() {
        let mut world = World::new();
        let area = spawn_area(&mut world);
        let conc = spawn_room(&mut world, area, "foundry-concourse", "Foundry Concourse");
        let named = spawn_room(&mut world, area, "e-room", "E");
        let near = spawn_room(&mut world, area, "twin-near", "Twin Hall");
        let far = spawn_room(&mut world, area, "twin-far", "Twin Hall");
        let south = spawn_room(&mut world, area, "southfieldcityeast02", "East Southfield");
        world
            .get_mut::<Exits>(south)
            .unwrap()
            .exits
            .insert(grim::Cardinal::West, conc);
        world
            .get_mut::<Exits>(conc)
            .unwrap()
            .exits
            .insert(grim::Cardinal::East, south);
        world
            .get_mut::<Exits>(conc)
            .unwrap()
            .exits
            .insert(grim::Cardinal::North, near);
        world
            .get_mut::<Exits>(near)
            .unwrap()
            .exits
            .insert(grim::Cardinal::South, conc);
        world
            .get_mut::<Exits>(near)
            .unwrap()
            .exits
            .insert(grim::Cardinal::West, far);
        world
            .get_mut::<Exits>(far)
            .unwrap()
            .exits
            .insert(grim::Cardinal::East, near);
        world.spawn((
            Creature,
            GrimName("Foreman Rigs".into()),
            InRoom { room: conc },
        ));
        world.spawn((
            Creature,
            GrimName("Stunned Guard".into()),
            InRoom { room: conc },
            crate::savage_rules::SoulData {
                stunned: true,
                ..Default::default()
            },
        ));
        let actor = world.spawn_empty().id();
        let routes = route_map(&mut world, actor, south);
        assert!(matches!(
            search(&mut world, "e", &routes, actor),
            SearchOutcome::Found { room, .. } if room == named
        ));
        assert!(matches!(
            search(&mut world, "a", &routes, actor),
            SearchOutcome::NotFound
        ));
        assert!(matches!(
            search(&mut world, "ea", &routes, actor),
            SearchOutcome::NotFound
        ));
        match search(&mut world, "Twin Hall", &routes, actor) {
            SearchOutcome::Found { room, .. } => assert_eq!(room, near),
            SearchOutcome::NotFound => panic!("twin"),
        }
        match search(&mut world, "foreman rigs", &routes, actor) {
            SearchOutcome::Found { room, .. } => assert_eq!(room, conc),
            SearchOutcome::NotFound => panic!("npc"),
        }
        assert!(matches!(
            search(&mut world, "stunned guard", &routes, actor),
            SearchOutcome::NotFound
        ));
        assert!(matches!(
            search(&mut world, "E", &routes, actor),
            SearchOutcome::Found { room, .. } if room == named
        ));
    }

    #[test]
    fn rejects_overlong_queries_without_matching() {
        let long = "a".repeat(65);
        assert!(query_over_limit(&long));
        assert!(query_over_limit(
            "one two three four five six seven eight nine"
        ));
        assert!(!query_over_limit("foundry concourse"));
        let mut world = World::new();
        let area = spawn_area(&mut world);
        let conc = spawn_room(&mut world, area, "foundry-concourse", "Foundry Concourse");
        let actor = world.spawn_empty().id();
        let routes = route_map(&mut world, actor, conc);
        assert!(matches!(
            search(&mut world, &long, &routes, actor),
            SearchOutcome::NotFound
        ));
        assert!(matches!(
            search(
                &mut world,
                "one two three four five six seven eight nine",
                &routes,
                actor
            ),
            SearchOutcome::NotFound
        ));
        assert!(!any_match(&mut world, &long, actor, conc));
    }
}
