mod harness;
use example_mud::savage_rules::InjuryCondition;
use harness::Mud;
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
    kill(&mut mud, "Mortal");
    let _ = mud.recv(s);
    mud.send(s, "look")
        .assert_contains("Off the Mortal Coil")
        .assert_contains("YOU ARE DEAD!");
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
