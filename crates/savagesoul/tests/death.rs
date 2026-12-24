mod harness;
use harness::Mud;
use savagesoul::savage_rules::InjuryCondition;
use std::time::Duration;

fn enter(mud: &mut Mud, email: &str, name: &str) -> harness::Session {
    let (s, _) = mud.connect();
    for input in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, input);
    }
    s
}

fn kill(mud: &mut Mud, name: &str) {
    mud.edit_soul(name, |s| s.injury = InjuryCondition::Dead);
}

#[test]
fn death_without_token_voids_then_regenerate_restores() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "dead@example.com", "Mortal");
    mud.edit_character("Mortal", |c| {
        c.game_state
            .insert("combat_opponent".into(), serde_json::json!("rat"));
        c.game_state
            .insert("posture_display".into(), serde_json::json!("sitting"));
    });
    kill(&mut mud, "Mortal");
    let _ = mud.recv(s);
    mud.send(s, "look")
        .assert_contains("Off the Mortal Coil")
        .assert_contains("YOU ARE DEAD!");
    let saved = mud.saved_character("Mortal");
    assert!(!saved.game_state.contains_key("combat_opponent"));
    assert!(!saved.game_state.contains_key("posture_display"));
    mud.send(s, "east").assert_contains("cannot act");
    mud.send(s, "regenerate")
        .assert_contains("Royal Oak Med Room");
    mud.send(s, "look")
        .assert_contains("The corpse of Mortal lies here.");
    mud.send(s, "score")
        .assert_contains("Uninjured")
        .assert_contains("Mana ");
    mud.send(s, "east").assert_contains("Medical Center Hub");
}

#[test]
fn sue_sells_wearable_phoenix_token() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "shop@example.com", "Buyer");
    mud.edit_character("Buyer", |c| c.credits = 20000);
    mud.send(s, "east").assert_contains("Medical Center Hub");
    mud.send(s, "list")
        .assert_contains("Phoenix Resurrection Token")
        .assert_contains("15000");
    mud.send(s, "buy token").assert_contains("15000 credits");
    mud.send(s, "wear token")
        .assert_contains("You wear Phoenix Resurrection Token");
    mud.send(s, "equipment")
        .assert_contains("Token: Phoenix Resurrection Token");
    mud.send(s, "inventory")
        .assert_contains("Phoenix Resurrection Token {G(worn){x");
    mud.send(s, "remove token")
        .assert_contains("Equipment removed");
    mud.send(s, "equipment").assert_contains("Token: none");
}

#[test]
fn unequipped_token_does_not_auto_resurrect() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "pack@example.com", "Packer");
    mud.edit_character("Packer", |c| c.credits = 20000);
    let _ = mud.send(s, "east");
    let _ = mud.send(s, "buy token");
    kill(&mut mud, "Packer");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    let saved = mud.saved_character("Packer");
    assert!(saved
        .inventory
        .iter()
        .any(|o| o.name == "Phoenix Resurrection Token"));
    assert_eq!(saved.game_state["savage_soul"]["injury"], "dead");
}

#[test]
fn equipped_token_saves_once_and_keeps_spare() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "phoenix@example.com", "Risen");
    mud.edit_character("Risen", |c| c.credits = 40000);
    let _ = mud.send(s, "east");
    let _ = mud.send(s, "buy token");
    let _ = mud.send(s, "buy token");
    mud.send(s, "wear token")
        .assert_contains("You wear Phoenix Resurrection Token");
    kill(&mut mud, "Risen");
    let out = mud.recv(s);
    assert!(
        out.contains("Phoenix Resurrection Token flares")
            || mud.send(s, "look").contains("Royal Oak Med Room")
    );
    mud.send(s, "look")
        .assert_contains("Royal Oak Med Room")
        .assert_contains("The corpse of Risen lies here.");
    mud.send(s, "score").assert_contains("Uninjured");
    mud.send(s, "equipment").assert_contains("Token: none");
    let saved = mud.saved_character("Risen");
    assert_eq!(saved.game_state["savage_soul"]["injury"], "uninjured");
    assert_eq!(saved.game_state["savage_soul"]["token"], "");
    assert_eq!(
        saved
            .inventory
            .iter()
            .filter(|o| o.name == "Phoenix Resurrection Token")
            .count(),
        1
    );
}

#[test]
fn soulheal_returns_player_from_death_void() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "wiz@example.com", "Healed");
    mud.edit_character("Healed", |c| c.roles.push(grim::Role::Admin));
    kill(&mut mud, "Healed");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    mud.send(s, "soulheal self")
        .assert_contains("Conditions restored and saved");
    mud.send(s, "look").assert_contains("Royal Oak Med Room");
    mud.send(s, "score").assert_contains("Uninjured");
    let saved = mud.saved_character("Healed");
    assert_eq!(saved.game_state["savage_soul"]["injury"], "uninjured");
    assert_eq!(
        saved.last_room,
        Some(grim::RoomLocation {
            area: "savsoul".into(),
            room: "start".into(),
        })
    );
}

#[test]
fn soulheal_persist_failure_keeps_death_void() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "wizfail@example.com", "Stuck");
    mud.edit_character("Stuck", |c| c.roles.push(grim::Role::Admin));
    kill(&mut mud, "Stuck");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    let before = mud.saved_character("Stuck");
    assert_eq!(before.game_state["savage_soul"]["injury"], "dead");
    mud.block_character_saves();
    mud.send(s, "soulheal self")
        .assert_contains("Could not save character");
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    mud.send(s, "score").assert_contains("Dead");
    let after = mud.saved_character("Stuck");
    assert_eq!(after.game_state, before.game_state);
    assert_eq!(after.last_room, before.last_room);
}

#[test]
fn death_away_from_med_room_leaves_or_teleports_corpse() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "hubdead@example.com", "Fallen");
    mud.send(s, "east").assert_contains("Medical Center Hub");
    kill(&mut mud, "Fallen");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    mud.send(s, "regenerate")
        .assert_contains("Royal Oak Med Room");
    mud.send(s, "look")
        .assert_excludes("The corpse of Fallen lies here.");
    mud.send(s, "east").assert_contains("Medical Center Hub");
    mud.send(s, "look")
        .assert_contains("The corpse of Fallen lies here.");

    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "hubrise@example.com", "Saved");
    mud.edit_character("Saved", |c| c.credits = 20000);
    mud.send(s, "east").assert_contains("Medical Center Hub");
    let _ = mud.send(s, "buy token");
    mud.send(s, "wear token")
        .assert_contains("You wear Phoenix Resurrection Token");
    kill(&mut mud, "Saved");
    let _ = mud.recv(s);
    mud.send(s, "look")
        .assert_contains("Royal Oak Med Room")
        .assert_contains("The corpse of Saved lies here.");
    mud.send(s, "east").assert_contains("Medical Center Hub");
    mud.send(s, "look")
        .assert_excludes("The corpse of Saved lies here.");
}

#[test]
fn medical_table_rejects_player_corpse() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "table@example.com", "Donor");
    kill(&mut mud, "Donor");
    let _ = mud.recv(s);
    mud.send(s, "regenerate")
        .assert_contains("Royal Oak Med Room");
    mud.send(s, "get corpse").assert_contains("You pick up");
    mud.send(s, "put corpse on table")
        .assert_contains("A player's remains cannot be regenerated on the medical table.");
}

#[test]
fn relogin_in_death_void_whispers_without_duplicate_corpse() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "void@example.com", "Linger");
    kill(&mut mud, "Linger");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    let (s, _) = mud.connect();
    let mut seen = String::new();
    for input in ["void@example.com", "secretpw", "1", ""] {
        seen.push_str(mud.send(s, input).text());
    }
    seen.push_str(mud.send(s, "look").text());
    assert!(seen.contains("Off the Mortal Coil"), "{seen}");
    mud.set_tick_step(Duration::from_secs(16));
    seen.push_str(mud.recv(s).text());
    assert!(
        seen.contains("You may choose to regenerate into a new body here."),
        "{seen}"
    );
    mud.set_tick_step(Duration::from_secs(1));
    mud.send(s, "regenerate")
        .assert_contains("Royal Oak Med Room");
    let look = mud.send(s, "look");
    look.assert_contains("The corpse of Linger lies here.");
    assert_eq!(
        look.text()
            .matches("The corpse of Linger lies here.")
            .count(),
        1
    );
}

fn walk_to_rat(mud: &mut Mud, s: harness::Session) {
    for line in [
        "east",
        "east",
        "northeast",
        "east",
        "east",
        "east",
        "east",
        "north",
        "east",
        "east",
    ] {
        let _ = mud.send(s, line);
    }
}

fn doom_player_vs_rat(mud: &mut Mud, name: &str) {
    mud.edit_soul(name, |soul| {
        soul.defense_mode = "none".into();
        // Uninjured. Rat wins initiative and one-shots.
        soul.attribute_modifiers.insert("leadership".into(), -100);
        soul.attribute_modifiers.insert("defense".into(), -5);
        soul.attribute_modifiers.insert("body".into(), -3);
    });
    mud.edit_soul("rat", |soul| {
        soul.defense_mode = "none".into();
        soul.attribute_modifiers.insert("leadership".into(), 100);
        soul.attribute_modifiers.insert("melee_attack".into(), 60);
        soul.attribute_modifiers.insert("body".into(), 60);
    });
}

fn fight_until(mud: &mut Mud, s: harness::Session, needle: &str) -> String {
    let mut transcript = mud.send(s, "kill rat").text().to_string();
    for _ in 0..80 {
        if transcript.contains(needle) {
            break;
        }
        transcript.push_str(mud.send(s, "look").text());
    }
    transcript
}

#[test]
fn live_combat_death_voids_without_panic() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "fight@example.com", "Victim");
    walk_to_rat(&mut mud, s);
    doom_player_vs_rat(&mut mud, "Victim");
    let transcript = fight_until(&mut mud, s, "Off the Mortal Coil");
    assert!(
        transcript.contains("Combat begins"),
        "combat never started: {transcript}"
    );
    mud.send(s, "look")
        .assert_contains("Off the Mortal Coil")
        .assert_contains("YOU ARE DEAD!");
    mud.send(s, "regenerate")
        .assert_contains("Royal Oak Med Room");
    mud.send(s, "look")
        .assert_excludes("The corpse of Victim lies here.");
    walk_to_rat(&mut mud, s);
    let look = mud.send(s, "look");
    assert!(
        look.contains("The corpse of Victim lies here.")
            || look.contains("The remains of Victim lies here.")
            || look.contains("The remains of Victim lie here."),
        "{}",
        look.text()
    );
}

#[test]
fn live_combat_death_with_token_saves_without_panic() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "fightok@example.com", "Guarded");
    mud.edit_character("Guarded", |c| c.credits = 20000);
    mud.send(s, "east").assert_contains("Medical Center Hub");
    let _ = mud.send(s, "buy token");
    mud.send(s, "wear token")
        .assert_contains("You wear Phoenix Resurrection Token");
    mud.send(s, "west").assert_contains("Royal Oak Med Room");
    walk_to_rat(&mut mud, s);
    doom_player_vs_rat(&mut mud, "Guarded");
    let transcript = fight_until(&mut mud, s, "Royal Oak Med Room");
    assert!(
        transcript.contains("Combat begins"),
        "combat never started: {transcript}"
    );
    let look = mud.send(s, "look");
    look.assert_contains("Royal Oak Med Room");
    assert!(
        look.contains("The corpse of Guarded lies here.")
            || look.contains("The remains of Guarded lies here.")
            || look.contains("The remains of Guarded lie here."),
        "{}",
        look.text()
    );
    mud.send(s, "score").assert_contains("Uninjured");
    mud.send(s, "equipment").assert_contains("Token: none");
}

#[test]
fn revive_helpless_allows_drop_dead_does_not() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "load@example.com", "Laden");
    mud.edit_character("Laden", |c| {
        c.credits = 20000;
        c.roles.push(grim::Role::Admin);
    });
    mud.send(s, "east").assert_contains("Medical Center Hub");
    let _ = mud.send(s, "buy token");
    mud.send(s, "wear token")
        .assert_contains("You wear Phoenix Resurrection Token");
    mud.send(s, "createitem 2 Heavy Armor")
        .assert_contains("Created 2x Heavy Armor");
    kill(&mut mud, "Laden");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Royal Oak Med Room");
    let revived = mud.saved_character("Laden");
    assert_eq!(
        revived.game_state["action_restriction_allow_drop"],
        serde_json::json!(true)
    );
    mud.send(s, "drop armor")
        .assert_contains("You drop Heavy Armor");

    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "still@example.com", "Fallen");
    kill(&mut mud, "Fallen");
    let _ = mud.recv(s);
    mud.send(s, "look").assert_contains("Off the Mortal Coil");
    let dead = mud.saved_character("Fallen");
    assert_eq!(
        dead.game_state["action_restriction_allow_drop"],
        serde_json::json!(false)
    );
}
