//! Engine death tests with no game-specific types.

use super::*;
use crate::death::{DeathRetryAt, MissingDeathRoomNoticed};
use bevy::prelude::*;
use chrono::Utc;
use grim_actor::{Actor, Character, InRoom, Player, Role, StoredCharacter};
use grim_core::character::Gender;
use grim_core::components::{Description, Keywords, Name as GrimName, RoomDescription};
use grim_core::events::{InfoMessage, LookRoom};
use grim_core::id::GrimId;
use grim_object::{CarriedBy, Object};
use grim_persistence::PersistenceConfig;
use grim_world::{Area, Room, RoomLocation};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Resource)]
struct ReviveTo {
    room: Entity,
    item: Entity,
}

fn loc(area: &str, room: &str) -> RoomLocation {
    RoomLocation {
        area: area.into(),
        room: room.into(),
    }
}

fn spawn_room(world: &mut World, area: Entity, slug: &str) -> Entity {
    world
        .spawn(Room {
            id: GrimId::new(),
            friendly_id: slug.into(),
            name: slug.into(),
            description: String::new(),
            area,
        })
        .id()
}

fn character() -> Character {
    Character {
        id: GrimId::new(),
        account_id: GrimId::new(),
        credits: 0,
        created_at: Utc::now(),
        last_room: None,
        roles: Vec::new(),
        class: String::new(),
        title: None,
        restrings: HashMap::new(),
        config: HashMap::new(),
        game_state: HashMap::new(),
    }
}

struct Setup {
    app: App,
    actor: Entity,
    origin: Entity,
    void: Entity,
    dest: Entity,
    dir: PathBuf,
}

fn setup() -> Setup {
    let dir = std::env::temp_dir().join(format!("grim-death-{}", GrimId::new()));
    let _ = std::fs::create_dir_all(dir.join("characters"));
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(DeathPlugin)
        .insert_resource(PersistenceConfig { dir: dir.clone() })
        .insert_resource(DeathPolicy {
            death_room: Some(loc("test", "void")),
            respawn_room: Some(loc("test", "dest")),
            whisper_interval_secs: 15.0,
            whisper_text: "whisper".into(),
            void_message: "voided".into(),
            regenerate_message: "revived".into(),
            corpse_condition: |_| grim_core::components::ItemCondition::default(),
        });
    let world = app.world_mut();
    let area = world
        .spawn(Area {
            id: GrimId::new(),
            friendly_id: "test".into(),
            name: "test".into(),
        })
        .id();
    let origin = spawn_room(world, area, "origin");
    let void = spawn_room(world, area, "void");
    let dest = spawn_room(world, area, "dest");
    let conn = world.spawn_empty().id();
    let actor = world
        .spawn((
            GrimName("Mortal".into()),
            Actor {
                race: "human".into(),
                level: 1,
                gender: Gender::Neutral,
            },
            character(),
            Player { connection: conn },
            InRoom { room: origin },
        ))
        .id();
    Setup {
        app,
        actor,
        origin,
        void,
        dest,
        dir,
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn infos(app: &App, actor: Entity) -> Vec<String> {
    let Some(messages) = app.world().get_resource::<Messages<InfoMessage>>() else {
        return Vec::new();
    };
    let mut cursor = messages.get_cursor();
    cursor
        .read(messages)
        .filter(|m| m.target == actor)
        .map(|m| m.text.clone())
        .collect()
}

const SAVE_RETRY_NOTICE: &str =
    "Death transition could not be saved yet. Retrying shortly, or type 'regenerate' once saving recovers.";

fn save_retry_notices(app: &App, actor: Entity) -> usize {
    infos(app, actor)
        .iter()
        .filter(|t| t.as_str() == SAVE_RETRY_NOTICE)
        .count()
}

fn look_rooms(app: &App, actor: Entity) -> usize {
    let Some(messages) = app.world().get_resource::<Messages<LookRoom>>() else {
        return 0;
    };
    let mut cursor = messages.get_cursor();
    cursor.read(messages).filter(|m| m.target == actor).count()
}

fn saved(dir: &Path, name: &str) -> StoredCharacter {
    let path = dir.join("characters").join(format!("{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn corpses_in(world: &mut World, room: Entity) -> usize {
    world
        .query_filtered::<&InRoom, With<PlayerCorpse>>()
        .iter(world)
        .filter(|placed| placed.room == room)
        .count()
}

#[test]
fn void_death_persists_moves_and_spawns_corpse() {
    let mut setup = setup();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    let world = setup.app.world();
    assert_eq!(world.get::<InRoom>(setup.actor).unwrap().room, setup.void);
    assert_eq!(corpses_in(setup.app.world_mut(), setup.origin), 1);
    let stored = saved(&setup.dir, "Mortal");
    assert_eq!(stored.last_room, Some(loc("test", "void")));
    assert!(infos(&setup.app, setup.actor)
        .iter()
        .any(|t| t.contains("voided")));
}

fn on_revive(mut attempt: On<AttemptPlayerDeath>, revive: Res<ReviveTo>) {
    attempt.event_mut().outcome = DeathOutcome::AutoRevive {
        target_room: Some(revive.room),
        consumed_item: Some(revive.item),
        message: "token flared".into(),
        room_announcement: Some("teleported away.".into()),
    };
}

#[test]
fn auto_revive_consumes_item_after_persist() {
    let mut setup = setup();
    let item = setup
        .app
        .world_mut()
        .spawn((
            Object,
            GrimName("token".into()),
            CarriedBy {
                carrier: setup.actor,
            },
        ))
        .id();
    setup.app.insert_resource(ReviveTo {
        room: setup.dest,
        item,
    });
    setup.app.add_observer(on_revive);
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.dest
    );
    assert!(setup.app.world().get_entity(item).is_err());
    assert_eq!(corpses_in(setup.app.world_mut(), setup.dest), 1);
    let stored = saved(&setup.dir, "Mortal");
    assert!(stored.inventory.is_empty());
    assert_eq!(stored.last_room, Some(loc("test", "dest")));
}

#[test]
fn persist_failure_leaves_live_state() {
    let mut setup = setup();
    let before = setup
        .app
        .world()
        .get::<Character>(setup.actor)
        .unwrap()
        .clone();
    let blocker = setup.dir.join("characters");
    let _ = std::fs::remove_dir_all(&blocker);
    std::fs::write(&blocker, b"nope").unwrap();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
    assert_eq!(corpses_in(setup.app.world_mut(), setup.origin), 0);
    let after = setup.app.world().get::<Character>(setup.actor).unwrap();
    assert_eq!(after.last_room, before.last_room);
    assert_eq!(after.game_state, before.game_state);
}

#[test]
fn auto_revive_persist_failure_keeps_token_and_room() {
    let mut setup = setup();
    let item = setup
        .app
        .world_mut()
        .spawn((
            Object,
            GrimName("token".into()),
            CarriedBy {
                carrier: setup.actor,
            },
        ))
        .id();
    setup.app.insert_resource(ReviveTo {
        room: setup.dest,
        item,
    });
    setup.app.add_observer(on_revive);
    let before = setup
        .app
        .world()
        .get::<Character>(setup.actor)
        .unwrap()
        .clone();
    let blocker = setup.dir.join("characters");
    let _ = std::fs::remove_dir_all(&blocker);
    std::fs::write(&blocker, b"nope").unwrap();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert!(setup.app.world().get_entity(item).is_ok());
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
    assert_eq!(corpses_in(setup.app.world_mut(), setup.dest), 0);
    let after = setup.app.world().get::<Character>(setup.actor).unwrap();
    assert_eq!(after.last_room, before.last_room);
    assert_eq!(after.game_state, before.game_state);
    assert_eq!(save_retry_notices(&setup.app, setup.actor), 1);
    assert!(setup.app.world().get::<DeathRetryAt>(setup.actor).is_some());
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(save_retry_notices(&setup.app, setup.actor), 1);
    assert!(setup.app.world().get_entity(item).is_ok());
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
}

#[test]
fn regenerate_persist_failure_stays_in_void() {
    let mut setup = setup();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    let before = setup
        .app
        .world()
        .get::<Character>(setup.actor)
        .unwrap()
        .clone();
    let blocker = setup.dir.join("characters");
    let _ = std::fs::remove_dir_all(&blocker);
    std::fs::write(&blocker, b"nope").unwrap();
    assert!(regenerate(setup.app.world_mut(), setup.actor, false).is_err());
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.void
    );
    let after = setup.app.world().get::<Character>(setup.actor).unwrap();
    assert_eq!(after.last_room, before.last_room);
    assert_eq!(after.game_state, before.game_state);
}

#[test]
fn regenerate_returns_to_respawn_room() {
    let mut setup = setup();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    regenerate(setup.app.world_mut(), setup.actor, false).unwrap();
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.dest
    );
    let stored = saved(&setup.dir, "Mortal");
    assert_eq!(stored.last_room, Some(loc("test", "dest")));
    assert!(infos(&setup.app, setup.actor)
        .iter()
        .any(|t| t.contains("revived")));
}

#[test]
fn whisper_resumes_after_reboot_seed() {
    let mut setup = setup();
    setup
        .app
        .world_mut()
        .get_mut::<InRoom>(setup.actor)
        .unwrap()
        .room = setup.void;
    tick_whispers(setup.app.world_mut());
    assert!(!infos(&setup.app, setup.actor)
        .iter()
        .any(|t| t.contains("whisper")));
    setup
        .app
        .world_mut()
        .get_resource_mut::<Time>()
        .unwrap()
        .advance_by(Duration::from_secs(16));
    tick_whispers(setup.app.world_mut());
    assert!(infos(&setup.app, setup.actor)
        .iter()
        .any(|t| t.contains("whisper")));
}

#[test]
fn missing_death_room_aborts_before_persist() {
    let mut setup = setup();
    setup
        .app
        .world_mut()
        .resource_mut::<DeathPolicy>()
        .death_room = Some(loc("test", "missing"));
    let before = setup
        .app
        .world()
        .get::<Character>(setup.actor)
        .unwrap()
        .clone();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
    assert_eq!(corpses_in(setup.app.world_mut(), setup.origin), 0);
    let after = setup.app.world().get::<Character>(setup.actor).unwrap();
    assert_eq!(after.last_room, before.last_room);
    assert!(!setup.dir.join("characters").join("Mortal.json").exists());
    let notice = "You have died. Type 'regenerate' to return in a new body.";
    assert_eq!(
        infos(&setup.app, setup.actor)
            .iter()
            .filter(|t| t.as_str() == notice)
            .count(),
        1
    );
    regenerate(setup.app.world_mut(), setup.actor, true).unwrap();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        infos(&setup.app, setup.actor)
            .iter()
            .filter(|t| t.as_str() == notice)
            .count(),
        2
    );
}

#[test]
fn return_from_void_persist_failure_stays_in_void() {
    let mut setup = setup();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    setup
        .app
        .world_mut()
        .entity_mut(setup.actor)
        .insert(MissingDeathRoomNoticed);
    let before = setup
        .app
        .world()
        .get::<Character>(setup.actor)
        .unwrap()
        .clone();
    let blocker = setup.dir.join("characters");
    let _ = std::fs::remove_dir_all(&blocker);
    std::fs::write(&blocker, b"nope").unwrap();
    assert!(return_from_void(setup.app.world_mut(), setup.actor).is_err());
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.void
    );
    let after = setup.app.world().get::<Character>(setup.actor).unwrap();
    assert_eq!(after.last_room, before.last_room);
    assert!(setup
        .app
        .world()
        .get::<MissingDeathRoomNoticed>(setup.actor)
        .is_some());
}

#[test]
fn return_from_void_missing_respawn_stays_in_void() {
    let mut setup = setup();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    setup
        .app
        .world_mut()
        .entity_mut(setup.actor)
        .insert(MissingDeathRoomNoticed);
    setup
        .app
        .world_mut()
        .resource_mut::<DeathPolicy>()
        .respawn_room = Some(loc("test", "missing"));
    let before = setup
        .app
        .world()
        .get::<Character>(setup.actor)
        .unwrap()
        .clone();
    assert!(return_from_void(setup.app.world_mut(), setup.actor).is_err());
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.void
    );
    let after = setup.app.world().get::<Character>(setup.actor).unwrap();
    assert_eq!(after.last_room, before.last_room);
    assert!(setup
        .app
        .world()
        .get::<MissingDeathRoomNoticed>(setup.actor)
        .is_some());
}

#[derive(Resource, Default)]
struct DiedCorpse(Option<Entity>);

fn on_died(died: On<PlayerDied>, mut rec: ResMut<DiedCorpse>) {
    rec.0 = died.corpse;
}

#[test]
fn hidden_corpse_omits_character_name() {
    let mut setup = setup();
    setup
        .app
        .world_mut()
        .get_mut::<Character>(setup.actor)
        .unwrap()
        .roles
        .push(Role::Tester);
    setup.app.init_resource::<DiedCorpse>();
    setup.app.add_observer(on_died);
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    let corpse = setup
        .app
        .world()
        .resource::<DiedCorpse>()
        .0
        .expect("PlayerDied.corpse");
    let world = setup.app.world();
    let name = &world.get::<GrimName>(corpse).unwrap().0;
    let desc = world.get::<Description>(corpse).unwrap().0.join(" ");
    let room = &world.get::<RoomDescription>(corpse).unwrap().0;
    let keys = &world.get::<Keywords>(corpse).unwrap().0;
    for text in [name.as_str(), desc.as_str(), room.as_str()] {
        assert!(!text.to_lowercase().contains("mortal"), "{text}");
        assert!(text.to_lowercase().contains("someone"), "{text}");
    }
    assert!(!keys.iter().any(|k| k.eq_ignore_ascii_case("mortal")));
    assert!(world.get::<PlayerCorpse>(corpse).is_some());
}

#[test]
fn linkdead_void_return_persists_last_room() {
    let mut setup = setup();
    {
        let world = setup.app.world_mut();
        world.entity_mut(setup.actor).remove::<Player>();
        world.get_mut::<InRoom>(setup.actor).unwrap().room = setup.void;
        world.get_mut::<Character>(setup.actor).unwrap().last_room = Some(loc("test", "void"));
    }
    let planned = plan_void_return(setup.app.world_mut(), setup.actor).unwrap();
    assert_eq!(planned.as_ref().map(|(dest, _)| *dest), Some(setup.dest));
    return_from_void(setup.app.world_mut(), setup.actor).unwrap();
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.dest
    );
    assert_eq!(
        setup
            .app
            .world()
            .get::<Character>(setup.actor)
            .unwrap()
            .last_room,
        Some(loc("test", "dest"))
    );
    let stored = saved(&setup.dir, "Mortal");
    assert_eq!(stored.last_room, Some(loc("test", "dest")));
    assert_eq!(look_rooms(&setup.app, setup.actor), 0);
}

#[test]
fn persist_failure_backs_off_and_notifies_once() {
    let mut setup = setup();
    let blocker = setup.dir.join("characters");
    let _ = std::fs::remove_dir_all(&blocker);
    std::fs::write(&blocker, b"nope").unwrap();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
    assert_eq!(save_retry_notices(&setup.app, setup.actor), 1);
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
    assert_eq!(save_retry_notices(&setup.app, setup.actor), 1);
    let _ = std::fs::remove_file(&blocker);
    std::fs::create_dir_all(&blocker).unwrap();
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.origin
    );
    assert!(!setup.dir.join("characters").join("Mortal.json").exists());
    setup
        .app
        .world_mut()
        .get_resource_mut::<Time>()
        .unwrap()
        .advance_by(Duration::from_secs_f64(5.0));
    trigger_death(setup.app.world_mut(), setup.actor, "corpse");
    assert_eq!(
        setup.app.world().get::<InRoom>(setup.actor).unwrap().room,
        setup.void
    );
    let stored = saved(&setup.dir, "Mortal");
    assert_eq!(stored.last_room, Some(loc("test", "void")));
    assert_eq!(save_retry_notices(&setup.app, setup.actor), 1);
    assert!(setup.app.world().get::<DeathRetryAt>(setup.actor).is_none());
    assert!(setup
        .app
        .world()
        .get::<MissingDeathRoomNoticed>(setup.actor)
        .is_none());
}
