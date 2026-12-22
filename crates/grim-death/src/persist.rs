//! Atomic character persist and corpse spawn helpers.

use bevy::prelude::*;
use grim_actor::{Actor, Character, InRoom, Player, StoredCharacter};
use grim_core::components::{Description, Keywords, Name as GrimName, RoomDescription};
use grim_core::events::{InfoMessage, LookRoom};
use grim_object::Object;
use grim_persistence::PersistenceConfig;
use grim_world::{Area, Room, RoomLocation};

use crate::death::{
    DeathPolicy, DeathRetryAt, MissingDeathRoomNoticed, PlayerCorpse, RETRY_BACKOFF_SECS,
};
use crate::plugin::DeathWhispers;

pub(crate) fn room_loc(world: &World, dest: Entity) -> Option<RoomLocation> {
    world.get::<Room>(dest).and_then(|room| {
        world.get::<Area>(room.area).map(|area| RoomLocation {
            area: area.friendly_id.clone(),
            room: room.friendly_id.clone(),
        })
    })
}

pub(crate) fn actor_name(world: &World, actor: Entity) -> String {
    world
        .get::<GrimName>(actor)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| "player".into())
}

pub(crate) fn place_live(world: &mut World, actor: Entity, dest: Entity) {
    if let Some(mut ir) = world.get_mut::<InRoom>(actor) {
        ir.room = dest;
    }
}

pub(crate) fn reply(world: &mut World, actor: Entity, text: impl Into<String>) {
    world.write_message(InfoMessage {
        target: actor,
        text: text.into(),
    });
}

pub(crate) fn look(world: &mut World, actor: Entity, room: Entity) {
    world.write_message(LookRoom {
        target: actor,
        room,
    });
}

pub(crate) fn announce_others(world: &mut World, room: Entity, actor: Entity, text: String) {
    let viewers: Vec<_> = world
        .query_filtered::<(Entity, &InRoom), With<Player>>()
        .iter(world)
        .filter(|(entity, placed)| placed.room == room && *entity != actor)
        .map(|(entity, _)| entity)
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

pub(crate) fn spawn_corpse(world: &mut World, actor: Entity, kind: &str, room: Entity) -> Entity {
    let hidden = world
        .get::<Character>(actor)
        .is_some_and(Character::is_hidden);
    let name = if hidden {
        "someone".into()
    } else {
        actor_name(world, actor)
    };
    let mut keywords = vec![
        "corpse".into(),
        "body".into(),
        "remains".into(),
        "player_corpse".into(),
    ];
    if !hidden {
        keywords.push(name.to_lowercase());
    }
    keywords.sort();
    keywords.dedup();
    let condition = world
        .get_resource::<DeathPolicy>()
        .map(|policy| (policy.corpse_condition)(world))
        .unwrap_or_default();
    world
        .spawn((
            Object,
            PlayerCorpse,
            condition,
            GrimName(format!("{kind} of {name}")),
            Keywords(keywords),
            Description(vec![format!("The {kind} of {name}.")]),
            RoomDescription(format!("The {kind} of {name} lies here.")),
            InRoom { room },
        ))
        .id()
}

pub(crate) fn persist_character(
    world: &mut World,
    actor: Entity,
    character: &Character,
    skip: Option<Entity>,
) -> Result<(), String> {
    let mut stored = StoredCharacter::from_components(
        world.get::<GrimName>(actor).ok_or("Missing name")?,
        world.get::<Actor>(actor).ok_or("Missing actor")?,
        character,
    );
    stored.inventory = grim_object::carried_objects(world, actor)
        .into_iter()
        .filter(|(entity, _)| Some(*entity) != skip)
        .map(|(_, stored)| stored)
        .collect();
    stored.inventory.sort_by(|a, b| a.name.cmp(&b.name));
    write_stored(world, &stored)
}

fn write_stored(world: &World, stored: &StoredCharacter) -> Result<(), String> {
    let dir = world
        .get_resource::<PersistenceConfig>()
        .ok_or("Missing persistence config.")?
        .characters_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not save character: {e}."))?;
    let dest = dir.join(format!("{}.json", stored.name));
    let temp = dir.join(format!("{}.death.tmp", stored.name));
    let bytes =
        serde_json::to_vec_pretty(stored).map_err(|e| format!("Could not save character: {e}."))?;
    use std::io::Write;
    let mut file =
        std::fs::File::create(&temp).map_err(|e| format!("Could not save character: {e}."))?;
    file.write_all(&bytes)
        .map_err(|e| format!("Could not save character: {e}."))?;
    file.sync_all()
        .map_err(|e| format!("Could not save character: {e}."))?;
    drop(file);
    std::fs::rename(temp, dest).map_err(|e| format!("Could not save character: {e}."))?;
    Ok(())
}

pub(crate) fn insert_whisper(world: &mut World, actor: Entity) {
    world.init_resource::<DeathWhispers>();
    let interval = world
        .get_resource::<DeathPolicy>()
        .map(|p| p.whisper_interval_secs)
        .unwrap_or(15.0);
    let now = world
        .get_resource::<Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0);
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        whispers.0.insert(actor, now + interval);
    }
}

pub(crate) fn clear_whisper(world: &mut World, actor: Entity) {
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        whispers.0.remove(&actor);
    }
}

pub(crate) fn policy_clone(world: &World) -> DeathPolicy {
    world
        .get_resource::<DeathPolicy>()
        .cloned()
        .unwrap_or_default()
}

fn elapsed_secs(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map_or(0.0, Time::elapsed_secs_f64)
}

pub(crate) fn clear_death_markers(world: &mut World, actor: Entity) {
    let mut entity = world.entity_mut(actor);
    entity.remove::<DeathRetryAt>();
    entity.remove::<MissingDeathRoomNoticed>();
}

pub(crate) fn backoff_persist(world: &mut World, actor: Entity) {
    if world.get::<DeathRetryAt>(actor).is_none() {
        reply(
            world,
            actor,
            "Death transition could not be saved yet. Retrying shortly, or type 'regenerate' once saving recovers.",
        );
    }
    let until = elapsed_secs(world) + RETRY_BACKOFF_SECS;
    world.entity_mut(actor).insert(DeathRetryAt(until));
}
