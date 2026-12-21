//! Player death, corpse spawn, void whispers, and regeneration.

use super::*;
use crate::savage_rules::InjuryCondition;
use grim::components::{Description, Keywords, RoomDescription};
use grim::{Area, Room};
use std::collections::HashMap;

const WHISPER: &str = "A voice whispers: \"You may choose to regenerate into a new body here.\"";
const VOID_MSG: &str = "You have died, leaving your corpse behind. Type 'regenerate' to return to Royal Oak Med Room in a new body.";
#[derive(Resource, Default)]
pub(super) struct DeathWhispers(HashMap<Entity, f64>);

pub(super) fn find_room(world: &mut World, area: &str, slug: &str) -> Option<Entity> {
    world
        .query::<(Entity, &Room)>()
        .iter(world)
        .find(|(_, r)| {
            r.friendly_id == slug
                && world
                    .get::<Area>(r.area)
                    .is_some_and(|a| a.friendly_id == area)
        })
        .map(|(e, _)| e)
}

fn med_room(world: &mut World) -> Option<Entity> {
    find_room(world, "savsoul", "start")
        .or_else(|| world.get_resource::<grim::StartingRoom>().map(|r| r.0))
}

fn in_slug(world: &World, actor: Entity, area: &str, slug: &str) -> bool {
    world.get::<InRoom>(actor).is_some_and(|ir| {
        world.get::<Room>(ir.room).is_some_and(|r| {
            r.friendly_id == slug
                && world
                    .get::<Area>(r.area)
                    .is_some_and(|a| a.friendly_id == area)
        })
    })
}

fn room_loc(world: &World, dest: Entity) -> Option<grim::RoomLocation> {
    world.get::<Room>(dest).and_then(|r| {
        world.get::<Area>(r.area).map(|a| grim::RoomLocation {
            area: a.friendly_id.clone(),
            room: r.friendly_id.clone(),
        })
    })
}

fn place_live(world: &mut World, actor: Entity, dest: Entity) {
    if let Some(mut ir) = world.get_mut::<InRoom>(actor) {
        ir.room = dest;
    }
}

fn look(world: &mut World, actor: Entity, room: Entity) {
    world.write_message(grim::events::LookRoom {
        target: actor,
        room,
    });
}

fn announce_others(world: &mut World, room: Entity, actor: Entity, text: String) {
    let viewers: Vec<_> = world
        .query_filtered::<(Entity, &InRoom), With<Player>>()
        .iter(world)
        .filter(|(e, r)| r.room == room && *e != actor)
        .map(|(e, _)| e)
        .collect();
    let hidden = world
        .get::<Character>(actor)
        .is_some_and(Character::is_hidden);
    for target in viewers {
        if hidden
            && !world
                .get::<Character>(target)
                .is_some_and(Character::is_admin)
        {
            continue;
        }
        reply(world, target, text.clone());
    }
}

fn spawn_player_corpse(world: &mut World, name: &str, injury: InjuryCondition, room: Entity) {
    let kind = if injury == InjuryCondition::Dead {
        "corpse"
    } else {
        "remains"
    };
    let mut keywords = vec![
        "corpse".into(),
        "body".into(),
        "remains".into(),
        "player_corpse".into(),
        name.to_lowercase(),
    ];
    keywords.sort();
    keywords.dedup();
    world.spawn((
        Object,
        crate::conditions::fresh(world),
        GrimName(format!("{kind} of {name}")),
        Keywords(keywords),
        Description(vec![format!("The {kind} of {name}.")]),
        RoomDescription(format!("The {kind} of {name} lies here.")),
        InRoom { room },
    ));
}

fn clear_downed(world: &mut World, actor: Entity) {
    if let Some(mut battles) = world.get_resource_mut::<Battles>() {
        battles.0.retain(|b| b.player != actor && b.npc != actor);
    }
    if let Some(mut resting) = world.get_resource_mut::<Resting>() {
        resting.0.retain(|(e, _, _)| *e != actor);
    }
    crate::soulboy::cancel(world, actor, false);
    if let Some(mut c) = world.get_mut::<Character>(actor) {
        for key in [
            "combat_opponent",
            "posture",
            "posture_room",
            "posture_display",
        ] {
            c.game_state.remove(key);
        }
        if let Some(state) = c.game_state.get_mut("royal_oak_desk") {
            state["venom_next"] = serde_json::Value::Null;
        }
    }
}

fn load_kg(world: &mut World, actor: Entity, skip: Option<Entity>) -> f64 {
    crate::shop::held(world, actor)
        .into_iter()
        .filter(|(e, _)| Some(*e) != skip)
        .filter_map(|(_, o)| {
            world.get_resource::<EquipmentCatalog>().and_then(|c| {
                c.0.iter()
                    .find(|g| g.name.eq_ignore_ascii_case(&o.name))
                    .map(|g| g.weight_kg)
            })
        })
        .sum()
}

fn persist(
    world: &mut World,
    actor: Entity,
    soul: &SoulData,
    skip: Option<Entity>,
    dest: Option<Entity>,
) -> Result<(), String> {
    let mut character = world
        .get::<Character>(actor)
        .ok_or("Missing character.")?
        .clone();
    if let Some(dest) = dest {
        character.last_room = room_loc(world, dest);
    }
    character.game_state.insert(
        STATE.into(),
        serde_json::to_value(soul).map_err(|e| e.to_string())?,
    );
    character.game_state.insert(
        "equipment_display".into(),
        serde_json::Value::String(equipment_display(soul)),
    );
    if !soul.can_move() {
        character.game_state.insert(
            "action_restriction".into(),
            serde_json::Value::String(
                "You cannot act while incapacitated or helpless from your load.".into(),
            ),
        );
        character.game_state.insert(
            "action_restriction_allow_drop".into(),
            serde_json::Value::Bool(false),
        );
    } else {
        character.game_state.remove("action_restriction");
        character.game_state.remove("action_restriction_allow_drop");
    }
    let mut stored = StoredCharacter::from_components(
        world.get::<GrimName>(actor).ok_or("Missing name")?,
        world.get::<Actor>(actor).ok_or("Missing actor")?,
        &character,
    );
    stored.inventory = crate::shop::held(world, actor)
        .into_iter()
        .filter(|(e, _)| Some(*e) != skip)
        .map(|(_, o)| o)
        .collect();
    stored.inventory.sort_by(|a, b| a.name.cmp(&b.name));
    crate::shop::persist(world, &stored).map_err(|e| format!("Could not save character: {e}."))?;
    world.entity_mut(actor).insert((character, soul.clone()));
    Ok(())
}

fn equipped_token(world: &mut World, actor: Entity, soul: &SoulData) -> Option<Entity> {
    if soul.token.is_empty() {
        return None;
    }
    let ok = world.get_resource::<EquipmentCatalog>().is_some_and(|c| {
        c.0.iter()
            .any(|g| g.kind == "token" && g.name.eq_ignore_ascii_case(&soul.token))
    });
    if !ok {
        return None;
    }
    crate::shop::held(world, actor)
        .into_iter()
        .find(|(_, o)| o.name.eq_ignore_ascii_case(&soul.token))
        .map(|(e, _)| e)
}

fn actor_name(world: &World, actor: Entity) -> String {
    world
        .get::<GrimName>(actor)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| "player".into())
}

fn token_save(world: &mut World, actor: Entity, origin: Entity, token_entity: Entity) {
    let Some(med) = med_room(world) else { return };
    let Some(mut soul) = world.get::<SoulData>(actor).cloned() else {
        return;
    };
    let injury = soul.injury;
    let name = actor_name(world, actor);
    soul.token.clear();
    soul.reset_conditions();
    soul.load_kg = load_kg(world, actor, Some(token_entity));
    if persist(world, actor, &soul, Some(token_entity), Some(med)).is_err() {
        error!("Token resurrection save failed for {actor:?}");
        return;
    }
    place_live(world, actor, med);
    world.despawn(token_entity);
    spawn_player_corpse(world, &name, injury, med);
    if origin != med {
        announce_others(
            world,
            origin,
            actor,
            format!("{name}'s resurrection token flashes and teleports their body away."),
        );
    }
    reply(world, actor, "{YYour Phoenix Resurrection Token flares with blinding light as you fall!{x\nYour corpse is teleported to the Royal Oak Med Room, the med-bay restores you completely, and the spent token crumbles to ash.");
    look(world, actor, med);
}

fn void_death(world: &mut World, actor: Entity, origin: Entity) {
    let Some(soul) = world.get::<SoulData>(actor).cloned() else {
        return;
    };
    let name = actor_name(world, actor);
    let void = find_room(world, "savsoul", "death");
    if persist(world, actor, &soul, None, void).is_err() {
        error!("Void death save failed for {actor:?}");
        return;
    }
    if origin != Entity::PLACEHOLDER {
        spawn_player_corpse(world, &name, soul.injury, origin);
        announce_others(world, origin, actor, format!("{name} has died."));
    }
    if let Some(void) = void {
        place_live(world, actor, void);
        let now = world
            .get_resource::<Time>()
            .map(|t| t.elapsed_secs_f64())
            .unwrap_or(0.0);
        if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
            whispers.0.insert(actor, now + 15.0);
        }
        reply(world, actor, VOID_MSG);
        look(world, actor, void);
    } else {
        reply(world, actor, VOID_MSG);
    }
}

pub(crate) fn on_player_death(world: &mut World, actor: Entity) {
    if world.get::<Player>(actor).is_none() {
        return;
    }
    let Some(soul) = world.get::<SoulData>(actor).cloned() else {
        return;
    };
    if !soul.injury.is_dead() || in_slug(world, actor, "savsoul", "death") {
        return;
    }
    let origin = world
        .get::<InRoom>(actor)
        .map(|r| r.room)
        .unwrap_or(Entity::PLACEHOLDER);
    clear_downed(world, actor);
    if let Some(token_entity) = equipped_token(world, actor, &soul) {
        token_save(world, actor, origin, token_entity);
    } else {
        void_death(world, actor, origin);
    }
}

pub(super) fn tick(world: &mut World) {
    let dead: Vec<_> = world
        .query_filtered::<(Entity, &SoulData), With<Player>>()
        .iter(world)
        .filter(|(_, s)| s.injury.is_dead())
        .map(|(e, _)| e)
        .collect();
    for actor in dead {
        if !in_slug(world, actor, "savsoul", "death") {
            on_player_death(world, actor);
        }
    }
    let now = world
        .get_resource::<Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0);
    let in_void: Vec<_> = world
        .query_filtered::<Entity, With<Player>>()
        .iter(world)
        .filter(|e| in_slug(world, *e, "savsoul", "death"))
        .collect();
    for actor in in_void {
        if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
            whispers.0.entry(actor).or_insert(now + 15.0);
        }
    }
    let waiting: Vec<_> = world
        .get_resource::<DeathWhispers>()
        .map(|w| w.0.iter().map(|(e, t)| (*e, *t)).collect())
        .unwrap_or_default();
    let mut next = HashMap::new();
    for (actor, due) in waiting {
        if world.get::<Player>(actor).is_none() || !in_slug(world, actor, "savsoul", "death") {
            continue;
        }
        if now >= due {
            reply(world, actor, WHISPER);
            next.insert(actor, now + 15.0);
        } else {
            next.insert(actor, due);
        }
    }
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        whispers.0 = next;
    }
}

pub(super) fn regenerate(world: &mut World, actor: Entity) -> Result<(), String> {
    let mut soul = world
        .get::<SoulData>(actor)
        .ok_or("Your Savage Soul record could not be loaded.")?
        .clone();
    if !soul.injury.is_dead() && !in_slug(world, actor, "savsoul", "death") {
        return Err("You can only regenerate after death.".into());
    }
    soul.reset_conditions();
    clear_downed(world, actor);
    let med = med_room(world).ok_or("Royal Oak Med Room is missing.")?;
    persist(world, actor, &soul, None, Some(med))?;
    place_live(world, actor, med);
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        whispers.0.remove(&actor);
    }
    reply(world, actor, "With a great rush of matter and energy, you rematerialize into a corporeal state, and find yourself in the Royal Oak Med Room.");
    look(world, actor, med);
    Ok(())
}
pub(super) fn return_if_void(world: &mut World, target: Entity) {
    if world.get::<Player>(target).is_none() || !in_slug(world, target, "savsoul", "death") {
        return;
    }
    let Some(med) = med_room(world) else { return };
    let Some(soul) = world.get::<SoulData>(target).cloned() else {
        return;
    };
    if persist(world, target, &soul, None, Some(med)).is_err() {
        error!("Void soulheal save failed for {target:?}");
        return;
    }
    place_live(world, target, med);
    look(world, target, med);
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        whispers.0.remove(&target);
    }
}
