//! Death plugin resources and void whisper ticking.

use bevy::prelude::*;
use grim_actor::Player;
use grim_core::events::InfoMessage;
use std::collections::HashMap;

use crate::death::{in_death_room, DeathPolicy};

/// Next whisper due time per player in the death room.
#[derive(Resource, Default)]
pub struct DeathWhispers(pub HashMap<Entity, f64>);

/// Seeds [`DeathPolicy`] and [`DeathWhispers`], then ticks void whispers.
pub struct DeathPlugin;

impl Plugin for DeathPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DeathPolicy>()
            .init_resource::<DeathWhispers>()
            .add_message::<InfoMessage>()
            .add_message::<grim_core::events::LookRoom>()
            .add_systems(Update, tick_whispers);
    }
}

fn now(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0)
}

fn whisper_text(world: &World) -> (f64, String) {
    world
        .get_resource::<DeathPolicy>()
        .map(|p| (p.whisper_interval_secs, p.whisper_text.clone()))
        .unwrap_or((15.0, String::new()))
}

/// Seed missing void players and whisper on the policy interval.
pub fn tick_whispers(world: &mut World) {
    world.init_resource::<DeathWhispers>();
    let now = now(world);
    let (interval, text) = whisper_text(world);
    let in_void: Vec<_> = world
        .query_filtered::<Entity, With<Player>>()
        .iter(world)
        .filter(|actor| in_death_room(world, *actor))
        .collect();
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        for actor in &in_void {
            whispers.0.entry(*actor).or_insert(now + interval);
        }
    }
    let waiting: Vec<_> = world
        .get_resource::<DeathWhispers>()
        .map(|w| w.0.iter().map(|(e, t)| (*e, *t)).collect())
        .unwrap_or_default();
    let mut next = HashMap::new();
    for (actor, due) in waiting {
        if world.get::<Player>(actor).is_none() || !in_death_room(world, actor) {
            continue;
        }
        if now >= due {
            if !text.is_empty() {
                world.write_message(InfoMessage {
                    target: actor,
                    text: text.clone(),
                });
            }
            next.insert(actor, now + interval);
        } else {
            next.insert(actor, due);
        }
    }
    if let Some(mut whispers) = world.get_resource_mut::<DeathWhispers>() {
        whispers.0 = next;
    }
}
