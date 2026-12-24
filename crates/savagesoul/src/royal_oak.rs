//! Recovered Royal Oak interactions: mist dagger quest, Sue's Soulboy and Tully.
use crate::savage_rules::SoulData;
use bevy::prelude::*;
use grim::components::{Description, Keywords, Name as GrimName, RoomDescription};
use grim::events::InfoMessage;
use grim::{
    Actor, CarriedBy, Character, Creature, InRoom, Object, Player, Room, StoredCharacter,
    StoredObject,
};
use std::collections::HashMap;
mod dialogue;
pub(crate) use dialogue::{ask, route_tell};

const QUEST: &str = "Savior of Royal Oak";
#[derive(Resource, Default)]
pub(crate) struct Progress {
    visits: HashMap<Entity, Entity>,
    respawn: Vec<Respawn>,
}
pub(crate) struct Respawn {
    at: f64,
    room: Entity,
    actor: Actor,
    name: String,
    description: Vec<String>,
    keywords: Vec<String>,
    room_description: String,
}
fn reply(world: &mut World, actor: Entity, text: impl Into<String>) {
    world.write_message(InfoMessage {
        target: actor,
        text: text.into(),
    });
}

fn key() -> StoredObject {
    StoredObject {
        condition: None,
        name: "metal gate key".into(),
        description: vec!["The key to the Royal Oak Village Gate.".into()],
        keywords: vec![
            "key".into(),
            "gate key".into(),
            "ROGateKey".into(),
            "metal".into(),
        ],
        room_description: "A metal gate key lies here.".into(),
    }
}
fn soulboy() -> StoredObject {
    StoredObject{ condition: None,name:"Soulboy".into(),description:vec!["A wrist-mounted personal data pad for character stats, quests, world maps, and navigation. Use 'soulboy' to open your hub or 'soulboy help' for commands.".into()],keywords:vec!["soulboy".into(),"data pad".into(),"pad".into()],room_description:"A Soulboy lies here.".into()}
}

fn save(
    world: &mut World,
    actor: Entity,
    mut character: Character,
    soul: SoulData,
    remove: &[Entity],
    add: &[StoredObject],
) -> Result<(), String> {
    character.game_state.insert(
        "savage_soul".into(),
        serde_json::to_value(&soul).map_err(|e| e.to_string())?,
    );
    character.game_state.insert(
        "equipment_display".into(),
        serde_json::Value::String(crate::savage_soul::equipment_display(&soul)),
    );
    let mut stored = StoredCharacter::from_components(
        world.get::<GrimName>(actor).ok_or("Missing name.")?,
        world.get::<Actor>(actor).ok_or("Missing actor.")?,
        &character,
    );
    stored.inventory = crate::shop::held(world, actor)
        .into_iter()
        .filter(|(e, _)| !remove.contains(e))
        .map(|(_, o)| o)
        .chain(add.iter().cloned())
        .collect();
    stored.inventory.sort_by(|a, b| a.name.cmp(&b.name));
    crate::shop::persist(world, &stored).map_err(|e| {
        format!("Could not save quest progress: {e}. No reward or item change applied.")
    })?;
    world.entity_mut(actor).insert((character, soul));
    for entity in remove {
        world.despawn(*entity);
    }
    for o in add {
        world.spawn((
            Object,
            GrimName(o.name.clone()),
            Description(o.description.clone()),
            Keywords(o.keywords.clone()),
            RoomDescription(o.room_description.clone()),
            o.condition.clone().unwrap_or_default(),
            CarriedBy { carrier: actor },
        ));
    }
    Ok(())
}

fn is_marsh_archwraith(world: &World, npc: Entity) -> bool {
    world
        .get::<GrimName>(npc)
        .is_some_and(|n| n.0.eq_ignore_ascii_case("archwraith"))
        && world
            .get::<InRoom>(npc)
            .and_then(|r| world.get::<Room>(r.room))
            .is_some_and(|r| r.friendly_id == "zombiemarsh07")
}

fn build_respawn(world: &World, npc: Entity) -> Result<Respawn, String> {
    let room = world
        .get::<InRoom>(npc)
        .ok_or("The wraith is no longer here.")?
        .room;
    Ok(Respawn {
        at: world.resource::<Time>().elapsed_secs_f64() + 60.0,
        room,
        actor: world
            .get::<Actor>(npc)
            .ok_or("Missing wraith data.")?
            .clone(),
        name: world.get::<GrimName>(npc).unwrap().0.clone(),
        description: world
            .get::<Description>(npc)
            .map(|d| d.0.clone())
            .unwrap_or_default(),
        keywords: world
            .get::<Keywords>(npc)
            .map(|k| k.0.clone())
            .unwrap_or_default(),
        room_description: world
            .get::<RoomDescription>(npc)
            .map(|d| d.0.clone())
            .unwrap_or_default(),
    })
}

pub(crate) fn prepare_respawn(world: &World, npc: Entity) -> Option<Respawn> {
    if !is_marsh_archwraith(world, npc) || world.get::<crate::population::Member>(npc).is_some() {
        return None;
    }
    build_respawn(world, npc).ok()
}

pub(crate) fn queue_respawn(world: &mut World, template: Respawn) {
    world
        .get_resource_or_init::<Progress>()
        .respawn
        .push(template);
}

/// `None` lets ordinary NPC combat proceed. This encounter never enters a duel.
pub(crate) fn attack(world: &mut World, actor: Entity, npc: Entity) -> Option<Result<(), String>> {
    if !is_marsh_archwraith(world, npc) {
        return None;
    }
    Some(defeat(world, actor, npc))
}
fn defeat(world: &mut World, actor: Entity, npc: Entity) -> Result<(), String> {
    let mut character = world
        .get::<Character>(actor)
        .ok_or("Missing character.")?
        .clone();
    let mut quests: Vec<String> = character
        .game_state
        .get("quests")
        .map(|v| serde_json::from_value(v.clone()).map_err(|_| "Your quest record needs repair."))
        .transpose()?
        .unwrap_or_default();
    if quests.iter().any(|q| q == QUEST) {
        return Err(
            "You have already banished the Archwraith and completed Savior of Royal Oak.".into(),
        );
    }
    let mut soul = world
        .get::<SoulData>(actor)
        .ok_or("Missing Savage Soul record.")?
        .clone();
    let pack = crate::shop::held(world, actor);
    let dagger = pack
        .iter()
        .find(|(_, o)| o.name == "mist dagger")
        .map(|(e, _)| *e);
    let Some(dagger) = dagger else {
        return Err("Your ordinary weapons cannot harm the Archwraith. Find the mist dagger described in the inn's note.".into());
    };
    if soul.weapon != "mist dagger" {
        return Err("Sensing the danger of the dagger in your possession, the wraith keeps its distance. Wield dagger before attacking.".into());
    }
    let points = match character.game_state.get("quest_points") {
        None => 0,
        Some(v) => v.as_u64().ok_or("Your quest-point record needs repair.")?,
    };
    character.game_state.insert(
        "quest_points".into(),
        serde_json::json!(points.checked_add(10).ok_or("Quest-point overflow.")?),
    );
    quests.push(QUEST.into());
    character
        .game_state
        .insert("quests".into(), serde_json::json!(quests));
    soul.total_xp = soul.total_xp.checked_add(2000).ok_or("XP overflow.")?;
    soul.weapon.clear();
    let additions = if pack.iter().any(|(_, o)| {
        o.keywords
            .iter()
            .any(|k| k.eq_ignore_ascii_case("ROGateKey"))
    }) {
        Vec::new()
    } else {
        vec![key()]
    };
    let template = build_respawn(world, npc)?;
    save(world, actor, character, soul, &[dagger], &additions)?;
    let managed = world.get::<crate::population::Member>(npc).is_some();
    world.despawn(npc);
    if !managed {
        queue_respawn(world, template);
    }
    if crate::preferences::detail(world, actor) == crate::preferences::Detail::Brief {
        reply(world,actor,"Archwraith defeated. Savior of Royal Oak complete. XP +2000. Quest points +10. Gate key received; mist dagger consumed.");
    } else {
        reply(world,actor,"With the sound of ripping paper, the mist dagger plunges into the wraith, tearing through dimensional walls. With a pop, the wraith disappears along with your dagger.\nYou have completed Savior of Royal Oak! You receive 10 quest points and 2000 XP. Your gate key and quest progress are saved. Return to Royal Oak's south gate with your Soulboy.");
    }
    Ok(())
}

pub(crate) fn activate(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    let trimmed = arg.trim();
    if let Some((head, rest)) = trimmed.split_once(char::is_whitespace) {
        if head.eq_ignore_ascii_case("soulboy") {
            return crate::soulboy::command(world, actor, rest);
        }
    }
    if !trimmed.eq_ignore_ascii_case("soulboy") {
        return Err("Use activate soulboy.".into());
    }
    crate::soulboy::command(world, actor, "")
}

pub(crate) fn tick(world: &mut World) {
    let mut progress = world.remove_resource::<Progress>().unwrap_or_default();
    let now = world.resource::<Time>().elapsed_secs_f64();
    let mut pending = Vec::new();
    for template in progress.respawn.drain(..) {
        if now < template.at {
            pending.push(template);
            continue;
        }
        if world.get::<Room>(template.room).is_some() {
            world.spawn((
                Creature,
                template.actor,
                GrimName(template.name),
                Description(template.description),
                Keywords(template.keywords),
                RoomDescription(template.room_description),
                InRoom {
                    room: template.room,
                },
                SoulData {
                    total_xp: 0,
                    ..Default::default()
                },
            ));
        }
    }
    progress.respawn = pending;
    let visits: Vec<_> = world
        .query_filtered::<(Entity, &InRoom), With<Player>>()
        .iter(world)
        .map(|(e, r)| (e, r.room))
        .collect();
    progress
        .visits
        .retain(|e, _| visits.iter().any(|(v, _)| v == e));
    for (actor, room) in visits {
        if progress.visits.insert(actor, room) == Some(room) {
            continue;
        }
        if !world
            .get::<Room>(room)
            .is_some_and(|r| r.friendly_id == "medical-center-hub")
        {
            continue;
        }
        let nurse = world
            .query_filtered::<(&GrimName, &InRoom, &SoulData), With<Creature>>()
            .iter(world)
            .any(|(n, r, s)| {
                r.room == room && n.0.eq_ignore_ascii_case("Sue Rodgers") && !s.is_incapacitated()
            });
        if !nurse {
            continue;
        }
        let Some(soul) = world.get::<SoulData>(actor).cloned() else {
            continue;
        };
        if soul.is_incapacitated() {
            continue;
        }
        if crate::shop::held(world, actor)
            .iter()
            .any(|(_, o)| o.name.eq_ignore_ascii_case("soulboy"))
        {
            continue;
        }
        let Some(character) = world.get::<Character>(actor).cloned() else {
            continue;
        };
        match save(world,actor,character,soul,&[],&[soulboy()]) {
            Ok(())=>reply(world,actor,"Nurse Sue says, 'You shouldn't be running around without a Soulboy. I have one for you here.'\nSue gives you a Soulboy. Use 'soulboy' to open your hub or 'help soulboy' for commands."),
            Err(error)=>reply(world,actor,error),
        }
    }
    world.insert_resource(progress);
}

#[cfg(test)]
mod trainer_tests {
    use super::*;
    #[test]
    fn conversational_questions_keep_personal_context_and_require_local_npc() {
        let mut world = World::new();
        world.init_resource::<Messages<InfoMessage>>();
        let room = world.spawn_empty().id();
        let actor = world.spawn((SoulData::default(), InRoom { room })).id();
        let npc = world
            .spawn((
                Creature,
                GrimName("tully".into()),
                Keywords(vec!["old man tully".into()]),
                InRoom { room },
            ))
            .id();
        ask(&mut world, actor, "tully how much does melee attack cost?").unwrap();
        assert_eq!(
            world
                .get::<crate::trainer::Conversation>(actor)
                .unwrap()
                .attribute,
            "melee_attack"
        );
        ask(&mut world, actor, "tully can I afford it?").unwrap();
        ask(&mut world, actor, "to old man tully how do I level up?").unwrap();
        let messages = world.resource::<Messages<InfoMessage>>();
        let mut cursor = messages.get_cursor();
        let texts: Vec<_> = cursor
            .read(messages)
            .map(|message| message.text.clone())
            .collect();
        assert!(texts[1].contains("Your base melee attack is"));
        assert!(texts[1].contains("You can afford it"));
        assert!(texts[2].contains("no automatic class-level"));
        assert_eq!(world.get::<SoulData>(actor).unwrap().available_xp(), 600);
        let elsewhere = world.spawn_empty().id();
        world.entity_mut(npc).insert(InRoom { room: elsewhere });
        assert!(ask(&mut world, actor, "tully for help").is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grim::Gender;

    fn room(world: &mut World, friendly_id: &str) -> Entity {
        world
            .spawn(Room {
                id: grim::GrimId::new(),
                friendly_id: friendly_id.into(),
                name: friendly_id.into(),
                description: String::new(),
                area: Entity::PLACEHOLDER,
            })
            .id()
    }

    fn creature(world: &mut World, room: Entity, name: &str) -> Entity {
        world
            .spawn((
                Creature,
                GrimName(name.into()),
                Description(vec!["A shadowy form.".into()]),
                Keywords(vec![name.into()]),
                RoomDescription(format!("a {name} is here.")),
                InRoom { room },
                Actor {
                    race: "wraith".into(),
                    level: 20,
                    gender: Gender::Neutral,
                },
            ))
            .id()
    }

    #[test]
    fn prepare_respawn_is_exclusive_to_unmanaged_marsh_archwraith() {
        let mut world = World::new();
        world.init_resource::<Time>();
        let marsh = room(&mut world, "zombiemarsh07");
        let elsewhere = room(&mut world, "zombiemarsh08");
        let unmanaged = creature(&mut world, marsh, "Archwraith");
        assert!(prepare_respawn(&world, unmanaged).is_some());

        let managed = creature(&mut world, marsh, "archwraith");
        world.entity_mut(managed).insert(crate::population::Member {
            point: "marsh".into(),
            home: marsh,
            next_move: 0.0,
        });
        assert!(prepare_respawn(&world, managed).is_none());

        let outside = creature(&mut world, elsewhere, "archwraith");
        assert!(prepare_respawn(&world, outside).is_none());

        let other = creature(&mut world, marsh, "rat");
        assert!(prepare_respawn(&world, other).is_none());
    }
}
