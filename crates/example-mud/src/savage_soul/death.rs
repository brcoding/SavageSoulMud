//! Savage Soul death glue over grim-death.

use super::*;
use crate::savage_rules::InjuryCondition;
use bevy::ecs::system::SystemParam;
use grim::death::{
    AttemptPlayerDeath, DeathOutcome, DeathPolicy, PlayerDied, PlayerRevived, PreparePlayerDeath,
    PreparePlayerRevive,
};
use grim::{Area, RoomLocation};

const WHISPER: &str = "A voice whispers: \"You may choose to regenerate into a new body here.\"";
const VOID_MSG: &str = "You have died, leaving your corpse behind. Type 'regenerate' to return to Royal Oak Med Room in a new body.";
const REGEN_MSG: &str = "With a great rush of matter and energy, you rematerialize into a corporeal state, and find yourself in the Royal Oak Med Room.";

pub(super) fn register(app: &mut App) {
    app.add_plugins(grim::death::DeathPlugin);
    app.insert_resource(DeathPolicy {
        death_room: Some(RoomLocation {
            area: "savsoul".into(),
            room: "death".into(),
        }),
        respawn_room: Some(RoomLocation {
            area: "savsoul".into(),
            room: "start".into(),
        }),
        whisper_interval_secs: 15.0,
        whisper_text: WHISPER.into(),
        void_message: VOID_MSG.into(),
        regenerate_message: REGEN_MSG.into(),
        corpse_condition: crate::conditions::fresh,
    });
    app.add_observer(on_attempt_death);
    app.add_observer(on_prepare_death);
    app.add_observer(on_prepare_revive);
    app.add_observer(on_revived);
    app.add_observer(on_died);
}

#[derive(SystemParam)]
struct Glue<'w, 's> {
    battles: Option<ResMut<'w, Battles>>,
    resting: Option<ResMut<'w, Resting>>,
    walks: Option<ResMut<'w, grim::navigation::AutoWalks>>,
    catalog: Option<Res<'w, EquipmentCatalog>>,
    policy: Option<Res<'w, DeathPolicy>>,
    starting: Option<Res<'w, grim::StartingRoom>>,
    souls: Query<'w, 's, &'static mut SoulData>,
    characters: Query<'w, 's, &'static mut Character>,
    names: Query<'w, 's, &'static GrimName>,
    held: Query<'w, 's, (Entity, &'static GrimName, &'static CarriedBy), With<Object>>,
    rooms: Query<'w, 's, (Entity, &'static grim::Room)>,
    areas: Query<'w, 's, &'static Area>,
}

fn load_kg(glue: &Glue, actor: Entity, skip: Option<Entity>) -> f64 {
    glue.held
        .iter()
        .filter(|(entity, _, carried)| carried.carrier == actor && Some(*entity) != skip)
        .filter_map(|(_, name, _)| {
            glue.catalog.as_ref().and_then(|catalog| {
                catalog
                    .0
                    .iter()
                    .find(|gear| gear.name.eq_ignore_ascii_case(&name.0))
                    .map(|gear| gear.weight_kg)
            })
        })
        .sum()
}

fn equipped_token(glue: &Glue, actor: Entity, soul: &SoulData) -> Option<Entity> {
    if soul.token.is_empty() {
        return None;
    }
    let ok = glue.catalog.as_ref().is_some_and(|catalog| {
        catalog
            .0
            .iter()
            .any(|gear| gear.kind == "token" && gear.name.eq_ignore_ascii_case(&soul.token))
    });
    if !ok {
        return None;
    }
    glue.held
        .iter()
        .find(|(_, name, carried)| {
            carried.carrier == actor && name.0.eq_ignore_ascii_case(&soul.token)
        })
        .map(|(entity, _, _)| entity)
}

fn find_room(glue: &Glue, loc: &RoomLocation) -> Option<Entity> {
    glue.rooms.iter().find_map(|(entity, room)| {
        (room.friendly_id == loc.room
            && glue
                .areas
                .get(room.area)
                .is_ok_and(|area| area.friendly_id == loc.area))
        .then_some(entity)
    })
}

fn respawn_room(glue: &Glue) -> Option<Entity> {
    if let Some(loc) = glue
        .policy
        .as_ref()
        .and_then(|policy| policy.respawn_room.clone())
    {
        if let Some(room) = find_room(glue, &loc) {
            return Some(room);
        }
    }
    glue.starting.as_ref().map(|room| room.0)
}

fn clear_live(glue: &mut Glue, actor: Entity) {
    if let Some(battles) = glue.battles.as_mut() {
        battles
            .0
            .retain(|battle| battle.player != actor && battle.npc != actor);
    }
    if let Some(resting) = glue.resting.as_mut() {
        resting.0.retain(|(entity, _, _)| *entity != actor);
    }
    if let Some(walks) = glue.walks.as_mut() {
        walks.drop_actor(actor);
    }
}

fn clear_state_keys(character: &mut Character) {
    for key in [
        "combat_opponent",
        "posture",
        "posture_room",
        "posture_display",
        "action_restriction",
        "action_restriction_allow_drop",
    ] {
        character.game_state.remove(key);
    }
    if let Some(state) = character.game_state.get_mut("royal_oak_desk") {
        state["venom_next"] = serde_json::Value::Null;
    }
}

fn write_soul_state(character: &mut Character, soul: &SoulData) {
    if let Ok(value) = serde_json::to_value(soul) {
        character.game_state.insert(STATE.into(), value);
    }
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
    } else {
        character.game_state.remove("action_restriction");
    }
    character.game_state.insert(
        "action_restriction_allow_drop".into(),
        serde_json::Value::Bool(
            soul.is_helpless()
                && !soul.stunned
                && !soul.unconscious
                && !soul.comatose
                && !soul.injury.is_dead(),
        ),
    );
}

fn on_attempt_death(mut attempt: On<AttemptPlayerDeath>, glue: Glue) {
    let actor = attempt.actor;
    let Ok(soul) = glue.souls.get(actor) else {
        return;
    };
    let Some(token_entity) = equipped_token(&glue, actor, soul) else {
        return;
    };
    let Some(med) = respawn_room(&glue) else {
        return;
    };
    let origin = attempt.origin_room;
    let name = glue
        .names
        .get(actor)
        .map(|name| name.0.clone())
        .unwrap_or_else(|_| "player".into());
    let announcement = origin
        .filter(|room| *room != med)
        .map(|_| format!("{name}'s resurrection token flashes and teleports their body away."));
    attempt.event_mut().outcome = DeathOutcome::AutoRevive {
        target_room: Some(med),
        consumed_item: Some(token_entity),
        message: "{YYour Phoenix Resurrection Token flares with blinding light as you fall!{x\nYour corpse is teleported to the Royal Oak Med Room, the med-bay restores you completely, and the spent token crumbles to ash.".into(),
        room_announcement: announcement,
    };
}

fn on_prepare_death(mut prep: On<PreparePlayerDeath>, glue: Glue) {
    let Ok(soul) = glue.souls.get(prep.actor) else {
        return;
    };
    let character = &mut prep.event_mut().character;
    clear_state_keys(character);
    write_soul_state(character, soul);
}

fn on_prepare_revive(mut prep: On<PreparePlayerRevive>, glue: Glue) {
    let actor = prep.actor;
    let Ok(soul) = glue.souls.get(actor) else {
        return;
    };
    let mut soul = soul.clone();
    let skip = prep.consumed_item;
    if prep.auto_revived {
        soul.token.clear();
    }
    soul.reset_conditions();
    soul.load_kg = load_kg(&glue, actor, skip);
    let character = &mut prep.event_mut().character;
    clear_state_keys(character);
    write_soul_state(character, &soul);
}

fn on_revived(revived: On<PlayerRevived>, mut glue: Glue) {
    let actor = revived.actor;
    if let Ok(character) = glue.characters.get(actor) {
        if let Some(saved) = character.game_state.get(STATE).cloned() {
            if let Ok(soul) = serde_json::from_value(saved) {
                if let Ok(mut live) = glue.souls.get_mut(actor) {
                    *live = soul;
                }
            }
        }
    }
    clear_live(&mut glue, actor);
}

fn on_died(died: On<PlayerDied>, mut glue: Glue) {
    if died.auto_revived {
        return;
    }
    let actor = died.actor;
    if let Ok(soul) = glue.souls.get(actor) {
        let soul = soul.clone();
        if let Ok(mut character) = glue.characters.get_mut(actor) {
            write_soul_state(&mut character, &soul);
        }
    }
    if let Ok(mut character) = glue.characters.get_mut(actor) {
        for key in [
            "combat_opponent",
            "posture",
            "posture_room",
            "posture_display",
        ] {
            character.game_state.remove(key);
        }
        if let Some(state) = character.game_state.get_mut("royal_oak_desk") {
            state["venom_next"] = serde_json::Value::Null;
        }
    }
    clear_live(&mut glue, actor);
}

pub(crate) fn on_player_death(world: &mut World, actor: Entity) {
    if world.get::<Player>(actor).is_none() {
        return;
    }
    let Some(soul) = world.get::<SoulData>(actor).cloned() else {
        return;
    };
    if !soul.injury.is_dead() || grim::death::in_death_room(world, actor) {
        return;
    }
    let kind = if soul.injury == InjuryCondition::Dead {
        "corpse"
    } else {
        "remains"
    };
    grim::death::trigger_death(world, actor, kind);
}

pub(super) fn tick(world: &mut World) {
    let dead: Vec<_> = world
        .query_filtered::<(Entity, &SoulData), With<Player>>()
        .iter(world)
        .filter(|(_, soul)| soul.injury.is_dead())
        .map(|(entity, _)| entity)
        .collect();
    for actor in dead {
        if !grim::death::in_death_room(world, actor) {
            on_player_death(world, actor);
        }
    }
    grim::death::tick_whispers(world);
}

pub(super) fn regenerate(world: &mut World, actor: Entity) -> Result<(), String> {
    let soul = world
        .get::<SoulData>(actor)
        .ok_or("Your Savage Soul record could not be loaded.")?;
    if !soul.injury.is_dead() && !grim::death::in_death_room(world, actor) {
        return Err("You can only regenerate after death.".into());
    }
    grim::death::regenerate(world, actor, true)
}

pub(super) fn return_if_void(world: &mut World, target: Entity) -> Result<(), String> {
    grim::death::return_from_void(world, target)
}
