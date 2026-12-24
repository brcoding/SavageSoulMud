//! Wizard zap and peace.

use super::super::super::*;
use grim::components::Keywords;
use std::collections::HashSet;

pub(super) fn zap(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    let room = world
        .get::<InRoom>(actor)
        .ok_or("You are not in a room.")?
        .room;
    let spec = grim::parse_target(arg, grim::ParseOptions::BEING).ok_or("Use zap <mob>.")?;
    let npc = find_creature(world, room, &spec).ok_or("That creature is not here.")?;
    if world.get::<crate::medical::Contained>(npc).is_some() {
        return Err("The table's containment field prevents you from zapping it.".into());
    }
    let npc_name = world
        .get::<GrimName>(npc)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| "creature".into());
    stop_npc_fights(world, npc, &npc_name);
    let mut soul = world.get::<SoulData>(npc).cloned().unwrap_or_default();
    soul.injury = rules::InjuryCondition::Dead;
    let respawn = crate::royal_oak::prepare_respawn(world, npc);
    commit(world, npc, soul, None)?;
    if let Some(template) = respawn {
        crate::royal_oak::queue_respawn(world, template);
    }
    reply(
        world,
        actor,
        format!("You zap {npc_name}, killing it instantly."),
    );
    announce_zap(world, actor, room, &npc_name);
    Ok(())
}

pub(super) fn peace(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    if !arg.trim().is_empty() {
        return Err("Use peace with no arguments.".into());
    }
    let room = world
        .get::<InRoom>(actor)
        .ok_or("You are not in a room.")?
        .room;
    let (count, fighters) = take_room_battles(world, room);
    if count == 0 {
        reply(world, actor, "There is no fighting here.");
        return Ok(());
    }
    for player in &fighters {
        if let Some(mut c) = world.get_mut::<Character>(*player) {
            c.game_state.remove("combat_opponent");
        }
    }
    let noun = if count == 1 { "duel" } else { "duels" };
    reply(
        world,
        actor,
        format!("Peace settles over the room. Stopped {count} {noun}."),
    );
    announce_peace(world, actor, room, &fighters);
    Ok(())
}

fn find_creature(world: &mut World, room: Entity, spec: &grim::TargetSpec) -> Option<Entity> {
    let candidates: Vec<_> = world
        .query_filtered::<(Entity, &GrimName, &InRoom, Option<&Keywords>), With<Creature>>()
        .iter(world)
        .filter(|(_, _, r, _)| r.room == room)
        .map(|(e, n, _, k)| (e, n.0.clone(), k.map(|k| k.0.clone()).unwrap_or_default()))
        .collect();
    grim::query(
        spec,
        candidates
            .iter()
            .map(|(e, n, k)| (*e, n.as_str(), k.as_slice())),
    )
    .first()
    .copied()
}

fn stop_npc_fights(world: &mut World, npc: Entity, npc_name: &str) {
    let fighters: Vec<Entity> = world
        .resource::<Battles>()
        .0
        .iter()
        .filter(|b| b.npc == npc)
        .map(|b| b.player)
        .collect();
    world.resource_mut::<Battles>().0.retain(|b| b.npc != npc);
    for player in fighters {
        combat_end(world, player, &format!("{npc_name} is struck down."), 0);
    }
}

fn take_room_battles(world: &mut World, room: Entity) -> (usize, Vec<Entity>) {
    let occupants: HashSet<Entity> = world
        .query::<(Entity, &InRoom)>()
        .iter(world)
        .filter(|(_, r)| r.room == room)
        .map(|(e, _)| e)
        .collect();
    let listed: Vec<(Entity, Entity)> = world
        .resource::<Battles>()
        .0
        .iter()
        .map(|b| (b.player, b.npc))
        .collect();
    let mut fighters = Vec::new();
    let mut seen = HashSet::new();
    let mut count = 0;
    for (player, npc) in listed {
        if occupants.contains(&player) || occupants.contains(&npc) {
            count += 1;
            if seen.insert(player) {
                fighters.push(player);
            }
        }
    }
    if count > 0 {
        world
            .resource_mut::<Battles>()
            .0
            .retain(|b| !occupants.contains(&b.player) && !occupants.contains(&b.npc));
    }
    (count, fighters)
}

fn announce_zap(world: &mut World, actor: Entity, room: Entity, npc_name: &str) {
    let hidden = world
        .get::<Character>(actor)
        .is_some_and(Character::is_hidden);
    let wiz_name = wizard_name(world, actor);
    let viewers = room_players(world, room);
    for viewer in viewers {
        if viewer == actor {
            continue;
        }
        let text = if !hidden || viewer_is_admin(world, viewer) {
            format!("{wiz_name} zaps {npc_name}, killing it instantly.")
        } else {
            format!("A bolt of force strikes {npc_name}, killing it instantly.")
        };
        reply(world, viewer, text);
    }
}

fn announce_peace(world: &mut World, actor: Entity, room: Entity, fighters: &[Entity]) {
    let hidden = world
        .get::<Character>(actor)
        .is_some_and(Character::is_hidden);
    let wiz_name = wizard_name(world, actor);
    let mut viewers: HashSet<Entity> = room_players(world, room).into_iter().collect();
    viewers.extend(fighters.iter().copied());
    for viewer in viewers {
        if viewer == actor {
            continue;
        }
        let text = if !hidden || viewer_is_admin(world, viewer) {
            format!("{wiz_name} restores peace to the room. All fighting stops.")
        } else {
            "A calm wave settles over the room. All fighting stops.".into()
        };
        reply(world, viewer, text);
    }
}

fn room_players(world: &mut World, room: Entity) -> Vec<Entity> {
    world
        .query_filtered::<(Entity, &InRoom), With<Player>>()
        .iter(world)
        .filter(|(_, r)| r.room == room)
        .map(|(e, _)| e)
        .collect()
}

fn wizard_name(world: &World, actor: Entity) -> String {
    world
        .get::<GrimName>(actor)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| "A wizard".into())
}

fn viewer_is_admin(world: &World, viewer: Entity) -> bool {
    world
        .get::<Character>(viewer)
        .is_some_and(Character::is_admin)
}
