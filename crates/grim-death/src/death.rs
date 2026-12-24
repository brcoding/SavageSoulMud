//! Death policy, attempt/fact events, and the public death/regenerate API.

use bevy::prelude::*;
use grim_actor::{Character, InRoom, Player};
use grim_core::components::ItemCondition;
use grim_world::{Area, Room, RoomLocation, StartingRoom};

use crate::persist::{
    actor_name, announce_others, backoff_persist, clear_death_markers, clear_whisper,
    insert_whisper, look, persist_character, place_live, policy_clone, reply, room_loc,
    spawn_corpse,
};

fn default_corpse_condition(_: &World) -> ItemCondition {
    ItemCondition::default()
}

/// Marker on a spawned player corpse.
#[derive(Component, Debug, Clone, Copy)]
pub struct PlayerCorpse;

/// Set after one missing-death-room notice so retries stay quiet.
#[derive(Component)]
pub(crate) struct MissingDeathRoomNoticed;

pub(crate) const RETRY_BACKOFF_SECS: f64 = 5.0;

/// Next allowed death persist retry, as elapsed seconds.
#[derive(Component)]
pub(crate) struct DeathRetryAt(pub(crate) f64);

/// Game-supplied death rooms, messages, and corpse condition.
#[derive(Resource, Clone)]
pub struct DeathPolicy {
    pub death_room: Option<RoomLocation>,
    pub respawn_room: Option<RoomLocation>,
    pub whisper_interval_secs: f64,
    pub whisper_text: String,
    pub void_message: String,
    pub regenerate_message: String,
    pub corpse_condition: fn(&World) -> ItemCondition,
}

impl Default for DeathPolicy {
    fn default() -> Self {
        Self {
            death_room: None,
            respawn_room: None,
            whisper_interval_secs: 15.0,
            whisper_text: String::new(),
            void_message: String::new(),
            regenerate_message: String::new(),
            corpse_condition: default_corpse_condition,
        }
    }
}

/// Observer-chosen result of [`AttemptPlayerDeath`].
#[derive(Clone, Debug, Default)]
pub enum DeathOutcome {
    #[default]
    SendToVoid,
    AutoRevive {
        target_room: Option<Entity>,
        consumed_item: Option<Entity>,
        message: String,
        room_announcement: Option<String>,
    },
    Handled,
}

/// Synchronous attempt so game observers can inspect carried items.
#[derive(Event)]
pub struct AttemptPlayerDeath {
    pub actor: Entity,
    pub origin_room: Option<Entity>,
    pub corpse_kind: String,
    pub outcome: DeathOutcome,
}

/// Fired before persist so the game can rewrite the snapshot `game_state`.
#[derive(Event)]
pub struct PreparePlayerRevive {
    pub actor: Entity,
    pub auto_revived: bool,
    pub consumed_item: Option<Entity>,
    pub character: Character,
}

/// Fired before void persist so the game can rewrite the snapshot `game_state`.
#[derive(Event)]
pub struct PreparePlayerDeath {
    pub actor: Entity,
    pub character: Character,
}

/// Fired after a successful revive persist so the game can sync live state.
#[derive(Event)]
pub struct PlayerRevived {
    pub actor: Entity,
    pub auto_revived: bool,
}

/// Post-commit death fact.
#[derive(Event)]
pub struct PlayerDied {
    pub actor: Entity,
    pub origin_room: Option<Entity>,
    pub corpse: Option<Entity>,
    pub auto_revived: bool,
}

/// Resolve a room by area and room friendly ids.
pub fn find_room(world: &mut World, loc: &RoomLocation) -> Option<Entity> {
    world
        .query::<(Entity, &Room)>()
        .iter(world)
        .find(|(_, room)| {
            room.friendly_id == loc.room
                && world
                    .get::<Area>(room.area)
                    .is_some_and(|area| area.friendly_id == loc.area)
        })
        .map(|(entity, _)| entity)
}

/// True when `actor` stands in the configured death room.
pub fn in_death_room(world: &World, actor: Entity) -> bool {
    let Some(policy) = world.get_resource::<DeathPolicy>() else {
        return false;
    };
    let Some(loc) = policy.death_room.as_ref() else {
        return false;
    };
    world.get::<InRoom>(actor).is_some_and(|placed| {
        world.get::<Room>(placed.room).is_some_and(|room| {
            room.friendly_id == loc.room
                && world
                    .get::<Area>(room.area)
                    .is_some_and(|area| area.friendly_id == loc.area)
        })
    })
}

/// Configured respawn room, else [`StartingRoom`].
pub fn respawn_room(world: &mut World) -> Option<Entity> {
    if let Some(loc) = world
        .get_resource::<DeathPolicy>()
        .and_then(|p| p.respawn_room.clone())
    {
        if let Some(room) = find_room(world, &loc) {
            return Some(room);
        }
    }
    world.get_resource::<StartingRoom>().map(|room| room.0)
}

fn death_room_entity(world: &mut World) -> Option<Entity> {
    let loc = world
        .get_resource::<DeathPolicy>()
        .and_then(|p| p.death_room.clone())?;
    find_room(world, &loc)
}

/// Start player death. Observers may rewrite [`AttemptPlayerDeath::outcome`].
pub fn trigger_death(world: &mut World, actor: Entity, corpse_kind: impl Into<String>) {
    let now = world
        .get_resource::<Time>()
        .map_or(0.0, Time::elapsed_secs_f64);
    if world
        .get::<DeathRetryAt>(actor)
        .is_some_and(|retry| now < retry.0)
    {
        return;
    }
    if world.get::<Player>(actor).is_none() || in_death_room(world, actor) {
        return;
    }
    world.init_resource::<DeathPolicy>();
    let origin_room = world.get::<InRoom>(actor).map(|placed| placed.room);
    let mut attempt = AttemptPlayerDeath {
        actor,
        origin_room,
        corpse_kind: corpse_kind.into(),
        outcome: DeathOutcome::SendToVoid,
    };
    world.trigger_ref(&mut attempt);
    match attempt.outcome {
        DeathOutcome::Handled => {}
        DeathOutcome::AutoRevive { .. } => auto_revive(world, attempt),
        DeathOutcome::SendToVoid => send_to_void(world, actor, origin_room, &attempt.corpse_kind),
    }
}

fn clone_character(world: &World, actor: Entity) -> Option<Character> {
    world.get::<Character>(actor).cloned()
}

fn persist_or_log(
    world: &mut World,
    actor: Entity,
    character: &Character,
    skip: Option<Entity>,
) -> bool {
    match persist_character(world, actor, character, skip) {
        Ok(()) => true,
        Err(err) => {
            error!("{err}");
            false
        }
    }
}

fn auto_revive(world: &mut World, attempt: AttemptPlayerDeath) {
    let DeathOutcome::AutoRevive {
        target_room,
        consumed_item,
        message,
        room_announcement,
    } = attempt.outcome
    else {
        return;
    };
    let actor = attempt.actor;
    let dest = target_room.or_else(|| respawn_room(world));
    let Some(mut character) = clone_character(world, actor) else {
        return;
    };
    character.last_room = dest.and_then(|room| room_loc(world, room));
    let mut prep = PreparePlayerRevive {
        actor,
        auto_revived: true,
        consumed_item,
        character,
    };
    world.trigger_ref(&mut prep);
    if !persist_or_log(world, actor, &prep.character, consumed_item) {
        backoff_persist(world, actor);
        return;
    }
    clear_death_markers(world, actor);
    world.entity_mut(actor).insert(prep.character);
    let mut corpse = None;
    if let Some(dest) = dest {
        place_live(world, actor, dest);
        corpse = Some(spawn_corpse(world, actor, &attempt.corpse_kind, dest));
    }
    if let Some(item) = consumed_item {
        world.despawn(item);
    }
    if let (Some(origin), Some(text)) = (attempt.origin_room, room_announcement) {
        announce_others(world, origin, actor, text);
    }
    reply(world, actor, message);
    if let Some(dest) = dest {
        look(world, actor, dest);
    }
    world.trigger(PlayerRevived {
        actor,
        auto_revived: true,
    });
    world.trigger(PlayerDied {
        actor,
        origin_room: attempt.origin_room,
        corpse,
        auto_revived: true,
    });
}

fn send_to_void(world: &mut World, actor: Entity, origin_room: Option<Entity>, corpse_kind: &str) {
    let policy = policy_clone(world);
    let void = if policy.death_room.is_some() {
        match death_room_entity(world) {
            Some(room) => Some(room),
            None => {
                if world.get::<MissingDeathRoomNoticed>(actor).is_none() {
                    world.entity_mut(actor).insert(MissingDeathRoomNoticed);
                    error!(
                        "Death room is configured but missing from world; refusing void transition."
                    );
                    reply(
                        world,
                        actor,
                        "You have died. Type 'regenerate' to return in a new body.",
                    );
                }
                return;
            }
        }
    } else {
        None
    };
    let Some(mut character) = clone_character(world, actor) else {
        return;
    };
    if policy.death_room.is_some() {
        character.last_room = policy.death_room.clone();
    }
    let mut prep = PreparePlayerDeath { actor, character };
    world.trigger_ref(&mut prep);
    if !persist_or_log(world, actor, &prep.character, None) {
        backoff_persist(world, actor);
        return;
    }
    clear_death_markers(world, actor);
    world.entity_mut(actor).insert(prep.character);
    let name = actor_name(world, actor);
    let mut corpse = None;
    if let Some(origin) = origin_room {
        corpse = Some(spawn_corpse(world, actor, corpse_kind, origin));
        announce_others(world, origin, actor, format!("{name} has died."));
    }
    if let Some(void) = void {
        place_live(world, actor, void);
        insert_whisper(world, actor);
        reply(world, actor, policy.void_message);
        look(world, actor, void);
    } else {
        reply(world, actor, policy.void_message);
    }
    world.trigger(PlayerDied {
        actor,
        origin_room,
        corpse,
        auto_revived: false,
    });
}

/// Return a player from death. Persist first, then move.
pub fn regenerate(
    world: &mut World,
    actor: Entity,
    allow_outside_void: bool,
) -> Result<(), String> {
    if !(allow_outside_void || in_death_room(world, actor)) {
        return Err("You can only regenerate after death.".into());
    }
    let dest = respawn_room(world).ok_or("Respawn room is missing.")?;
    let mut character = clone_character(world, actor).ok_or("Missing character.")?;
    character.last_room = room_loc(world, dest);
    let mut prep = PreparePlayerRevive {
        actor,
        auto_revived: false,
        consumed_item: None,
        character,
    };
    world.trigger_ref(&mut prep);
    persist_character(world, actor, &prep.character, None)?;
    clear_death_markers(world, actor);
    world.entity_mut(actor).insert(prep.character);
    place_live(world, actor, dest);
    clear_whisper(world, actor);
    let message = policy_clone(world).regenerate_message;
    reply(world, actor, message);
    look(world, actor, dest);
    world.trigger(PlayerRevived {
        actor,
        auto_revived: false,
    });
    Ok(())
}

/// Resolve a staff void return. `Ok(None)` means no move is needed.
pub fn plan_void_return(
    world: &mut World,
    target: Entity,
) -> Result<Option<(Entity, Option<RoomLocation>)>, String> {
    if world.get::<Character>(target).is_none() || !in_death_room(world, target) {
        return Ok(None);
    }
    let dest = respawn_room(world).ok_or("Respawn room is missing.")?;
    Ok(Some((dest, room_loc(world, dest))))
}

/// Apply a planned void return after persist. Always drops the missing-room notice.
pub fn finish_void_return(world: &mut World, target: Entity, dest: Option<Entity>) {
    clear_death_markers(world, target);
    if let Some(dest) = dest {
        place_live(world, target, dest);
        clear_whisper(world, target);
        if world.get::<Player>(target).is_some() {
            look(world, target, dest);
        }
    }
}

/// Staff return from the death room without a regenerate reply.
pub fn return_from_void(world: &mut World, target: Entity) -> Result<(), String> {
    let Some((dest, loc)) = plan_void_return(world, target)? else {
        finish_void_return(world, target, None);
        return Ok(());
    };
    let mut character = clone_character(world, target).ok_or("Missing character.")?;
    character.last_room = loc;
    persist_character(world, target, &character, None)?;
    world.entity_mut(target).insert(character);
    finish_void_return(world, target, Some(dest));
    Ok(())
}
