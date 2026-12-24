mod harness;
use harness::{Mud, Session};
use std::time::Duration;

fn login(mud: &mut Mud, email: &str, name: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
    mud.edit_character(name, |c| c.roles.push(grim::Role::Admin));
    s
}

fn with_soulboy(mud: &mut Mud, email: &str, name: &str) -> Session {
    let s = login(mud, email, name);
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    s
}

fn mortal_with_soulboy(mud: &mut Mud, email: &str, name: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    s
}

fn wait_for(mud: &mut Mud, s: Session, first: &str, needle: &str) -> String {
    let mut text = first.to_string();
    if text.contains(needle) {
        return text;
    }
    for _ in 0..50 {
        let out = mud.recv(s);
        text.push_str(out.text());
        if text.contains(needle) {
            return text;
        }
    }
    panic!("did not see {needle:?} in:\n{text}");
}

#[test]
fn soulboy_nav_requires_device_and_finds_places() {
    let mut mud = Mud::with_savage_soul();
    let bare = login(&mut mud, "bare@example.com", "Bare");
    mud.send(bare, "soulboy find foundry")
        .assert_contains("You need a Soulboy");
    mud.send(bare, "soulboy walk foundry")
        .assert_contains("You need a Soulboy");

    let s = with_soulboy(&mut mud, "nav@example.com", "Nav");
    mud.send(s, "goto foundry-works:foundry-gate")
        .assert_contains("Foundry Gate");
    mud.send(s, "soulboy find Foundry Concourse")
        .assert_contains("Foundry Concourse")
        .assert_contains("steps:");
    mud.send(s, "soulboy find foun conc")
        .assert_contains("Foundry Concourse");
    mud.send(s, "soulboy find faundry concorse")
        .assert_contains("Soulboy matched")
        .assert_contains("Foundry Concourse");
    mud.send(s, "soulboy find suply crb")
        .assert_contains("Foundry Supply Crib");
    mud.send(s, "soulboy find foreman rigs")
        .assert_contains("Foreman Rigs");
}

#[test]
fn soulboy_walks_opens_doors_and_refuses_water() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "walk@example.com", "Walk");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let started = mud.send(s, "soulboy walk foundry concourse");
    started.assert_contains("Walking");
    wait_for(&mut mud, s, started.text(), "arrived at Foundry Concourse");
    mud.send(s, "look").assert_contains("Foundry Concourse");

    mud.send(s, "goto foundry-works:foundry-gate")
        .assert_contains("Foundry Gate");
    let started = mud.send(s, "soulboy walk Foundry Supply Crib");
    started.assert_contains("Walking");
    wait_for(
        &mut mud,
        s,
        started.text(),
        "arrived at Foundry Supply Crib",
    );

    mud.send(s, "goto savsoul:morlocklakedock")
        .assert_contains("Tully Lake Docks");
    mud.send(s, "soulboy find South Tully Lake")
        .assert_contains("will not route into water or impassable terrain");
    mud.send(s, "soulboy walk South Tully Lake")
        .assert_contains("will not route into water or impassable terrain");
    let started = mud.send(s, "soulboy walk Tully Lake South Dock");
    started.assert_contains("Walking");
    wait_for(
        &mut mud,
        s,
        started.text(),
        "arrived at Tully Lake South Dock",
    );
    mud.send(s, "look")
        .assert_contains("Tully Lake South Dock")
        .assert_excludes("South Tully Lake");
}

#[test]
fn soulboy_walk_cancels_on_stop_move_combat_and_drop() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(100));
    let s = with_soulboy(&mut mud, "stop@example.com", "Stop");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    mud.send(s, "stop")
        .assert_contains("Soulboy stops auto-walk")
        .assert_excludes("You stop attacking");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");

    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy stops auto-walk");

    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let moved = mud.send(s, "north");
    wait_for(&mut mud, s, moved.text(), "Soulboy stops auto-walk");

    mud.send(s, "goto savsoul:zombiemarsh03")
        .assert_contains("a rat");
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let fought = mud.send(s, "kill rat");
    wait_for(&mut mud, s, fought.text(), "you are in combat");
    let _ = mud.send(s, "stop");

    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let dropped = mud.send(s, "drop soulboy");
    wait_for(&mut mud, s, dropped.text(), "Soulboy stops auto-walk");
}

fn relogin(mud: &mut Mud, email: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "secretpw", "1", ""] {
        let _ = mud.send(s, line);
    }
    s
}

#[test]
fn soulboy_typo_walk_retarget_and_same_direction_cancel() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "typo@example.com", "Typo");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let started = mud.send(s, "soulboy walk faundry concorse");
    started
        .assert_contains("Soulboy matched")
        .assert_contains("Walking");
    wait_for(&mut mud, s, started.text(), "arrived at Foundry Concourse");
    mud.send(s, "look").assert_contains("Foundry Concourse");

    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let _ = mud.recv(s);
    let retarget = mud.send(s, "soulboy walk Foundry Concourse");
    retarget
        .assert_contains("Walking")
        .assert_excludes("Soulboy stops auto-walk");
    wait_for(&mut mud, s, retarget.text(), "arrived at Foundry Concourse");
    mud.send(s, "look").assert_contains("Foundry Concourse");

    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    let moved = mud.send(s, "west");
    wait_for(&mut mud, s, moved.text(), "Soulboy stops auto-walk");
}

#[test]
fn soulboy_retarget_to_current_room_stops_walk() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "here@example.com", "Here");
    mud.set_tick_step(Duration::from_millis(70));
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    mud.send(s, "soulboy walk East Southfield")
        .assert_contains("you are already at East Southfield");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");
    mud.send(s, "look").assert_contains("East Southfield");
}

#[test]
fn activate_soulboy_utf8_input_does_not_panic() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "utf8@example.com", "Utf");
    mud.send(s, "activate soulboyéx")
        .assert_contains("Use activate soulboy.");
    mud.send(s, "activate soulboy find Foundry Concourse")
        .assert_contains("Foundry Concourse");
}

#[test]
fn soulboy_walk_refuses_and_cancels_while_seated() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "sit@example.com", "Sit");
    mud.set_tick_step(Duration::from_millis(100));
    mud.send(s, "goto savsoul:start")
        .assert_contains("Royal Oak Med Room");
    mud.send(s, "sit on table")
        .assert_contains("restores your wounds");
    mud.send(s, "soulboy walk Medical Center Hub")
        .assert_contains("Stand up before auto-walking.");
    mud.send(s, "lie on table")
        .assert_contains("restores your wounds");
    mud.send(s, "soulboy walk Medical Center Hub")
        .assert_contains("Stand up before auto-walking.");
    mud.send(s, "stand").assert_contains("You stand up");
    mud.send(s, "soulboy walk Medical Center Hub")
        .assert_contains("Walking");
    mud.edit_character("Sit", |c| {
        c.game_state
            .insert("posture".into(), serde_json::json!("sitting"));
        c.game_state.insert(
            "posture_display".into(),
            serde_json::json!("sitting on the medical table"),
        );
    });
    let mut text = String::new();
    for _ in 0..40 {
        text.push_str(mud.recv(s).text());
        if text.contains("Soulboy stops auto-walk: stand up first.") {
            break;
        }
    }
    assert!(
        text.contains("Soulboy stops auto-walk: stand up first."),
        "did not cancel seated walk:\n{text}"
    );
}

#[test]
fn soulboy_cancel_denies_queued_auto_move() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "hold@example.com", "Hold");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.set_tick_step(Duration::from_millis(1));
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    let mut dir = None;
    for _ in 0..800 {
        if let Some(found) = mud.queued_move_dir() {
            dir = Some(found);
            break;
        }
        mud.tick_once();
    }
    let dir = dir.expect("automatic Move queued");
    mud.set_tick_step(Duration::from_millis(200));
    mud.send(s, "stop")
        .assert_contains("Soulboy stops auto-walk");
    mud.send(s, "look").assert_contains("East Southfield");
    mud.send(s, dir).assert_excludes("East Southfield");
}

fn queue_auto_move(mud: &mut Mud, s: Session) -> &'static str {
    mud.set_tick_step(Duration::from_millis(1));
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    for _ in 0..800 {
        if let Some(found) = mud.queued_move_dir() {
            return found;
        }
        mud.tick_once();
    }
    panic!("automatic Move queued");
}

#[test]
fn soulboy_stop_after_queued_move_is_clean() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "cleanstop@example.com", "Cleanstop");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let _ = queue_auto_move(&mut mud, s);
    mud.set_tick_step(Duration::from_millis(200));
    mud.send(s, "stop")
        .assert_contains("Soulboy stops auto-walk.")
        .assert_excludes("is blocked")
        .assert_excludes("You stop attacking");
    mud.send(s, "look")
        .assert_contains("East Southfield")
        .assert_excludes("is blocked");
}

#[test]
fn soulboy_retarget_same_direction_after_queued_move() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "samedir@example.com", "Samedir");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let _ = queue_auto_move(&mut mud, s);
    mud.set_tick_step(Duration::from_millis(200));
    let retarget = mud.send(s, "soulboy walk Foundry Supply Crib");
    retarget
        .assert_contains("Walking")
        .assert_excludes("is blocked");
    let arrived = wait_for(
        &mut mud,
        s,
        retarget.text(),
        "arrived at Foundry Supply Crib",
    );
    assert!(
        !arrived.contains("is blocked"),
        "retarget saw a blocked step:\n{arrived}"
    );
    mud.send(s, "look")
        .assert_contains("Foundry Supply Crib")
        .assert_excludes("is blocked");
}

#[test]
fn soulboy_stop_in_combat_and_quit_or_disconnect_drop_walk() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "halt@example.com", "Halt");
    mud.set_tick_step(Duration::from_millis(100));
    mud.send(s, "goto savsoul:zombiemarsh03")
        .assert_contains("a rat");
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let fought = mud.send(s, "kill rat");
    let mut combat = fought.text().to_string();
    if !combat.contains("you are in combat") && !combat.contains("You attack") {
        combat.push_str(mud.recv(s).text());
    }
    let stopped = mud.send(s, "stop");
    let mut text = combat + stopped.text();
    if !text.contains("You stop attacking") {
        text.push_str(&wait_for(&mut mud, s, &text, "You stop attacking"));
    }
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");
    mud.send(s, "look").assert_excludes("You attack");

    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    let s = relogin(&mut mud, "halt@example.com");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");

    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    mud.disconnect(s);
    let s = relogin(&mut mud, "halt@example.com");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");
}

#[test]
fn soulboy_editor_text_does_not_pause_or_cancel_walk() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "edit@example.com", "Edit");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let started = mud.send(s, "soulboy walk Foundry Concourse");
    started.assert_contains("Walking");
    let opened = mud.send(s, "desc edit");
    opened.assert_contains("Editing description.");
    let typed = mud.send(s, "kill rat");
    typed.assert_excludes("you are in combat");
    typed.assert_excludes("Soulboy stops auto-walk");
    let exited = mud.send(s, "@exit");
    exited.assert_contains("Edit cancelled, description unchanged.");
    let mut text = started.text().to_string();
    text.push_str(opened.text());
    text.push_str(typed.text());
    text.push_str(exited.text());
    wait_for(&mut mud, s, &text, "arrived at Foundry Concourse");
    mud.send(s, "look").assert_contains("Foundry Concourse");
}

#[test]
fn soulboy_rejected_attack_resumes_walk() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "miss@example.com", "Miss");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let started = mud.send(s, "soulboy walk Foundry Concourse");
    started.assert_contains("Walking");
    let missed = mud.send(s, "kill nobody");
    missed.assert_excludes("you are in combat");
    let mut text = started.text().to_string();
    text.push_str(missed.text());
    wait_for(&mut mud, s, &text, "arrived at Foundry Concourse");
    mud.send(s, "look").assert_contains("Foundry Concourse");
}

#[test]
fn soulboy_prefix_abbreviations_pause_without_ghost_step() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "abbr@example.com", "Abbr");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.set_tick_step(Duration::from_millis(1));
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    mud.set_tick_step(Duration::from_millis(200));
    mud.send(s, "activate soulboy stop")
        .assert_contains("Soulboy stops auto-walk");
    mud.send(s, "look").assert_contains("East Southfield");

    mud.set_tick_step(Duration::from_millis(1));
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    mud.set_tick_step(Duration::from_millis(200));
    let moved = mud.send(s, "nor");
    wait_for(&mut mud, s, moved.text(), "Soulboy stops auto-walk");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");

    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.set_tick_step(Duration::from_millis(1));
    mud.send(s, "soulboy walk Foundry Concourse")
        .assert_contains("Walking");
    mud.set_tick_step(Duration::from_millis(200));
    let recalled = mud.send(s, "rec");
    wait_for(&mut mud, s, recalled.text(), "Soulboy stops auto-walk");
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy is not auto-walking");
}

fn grant_soulboy(mud: &mut Mud, s: Session, name: &str, keep_admin: bool) {
    mud.edit_character(name, |c| {
        if !c.roles.contains(&grim::Role::Admin) {
            c.roles.push(grim::Role::Admin);
        }
    });
    mud.send(
        s,
        "createitem custom Soulboy | A wrist-mounted personal data pad.",
    )
    .assert_contains("Soulboy");
    if !keep_admin {
        mud.edit_character(name, |c| c.roles.retain(|r| *r != grim::Role::Admin));
    }
}

#[test]
fn soulboy_hides_secret_rooms_from_non_admin_search() {
    let mut mud = Mud::with_savage_soul_fixtures();
    let (mortal, _) = mud.connect();
    for line in [
        "cellar@example.com",
        "y",
        "secretpw",
        "c",
        "Cellar",
        "1",
        "human",
        "",
    ] {
        let _ = mud.send(mortal, line);
    }
    grant_soulboy(&mut mud, mortal, "Cellar", false);
    mud.send(mortal, "look").assert_contains("The Rusted Anvil");
    mud.send(mortal, "soulboy find Dusty Cellar")
        .assert_contains("Soulboy found no match for 'Dusty Cellar'");
    mud.send(mortal, "open down")
        .assert_contains("You open the cellar door");
    mud.send(mortal, "soulboy find Dusty Cellar")
        .assert_contains("Dusty Cellar");

    let admin = login(&mut mud, "admincellar@example.com", "Admincellar");
    grant_soulboy(&mut mud, admin, "Admincellar", true);
    mud.send(admin, "goto haven:tavern")
        .assert_contains("The Rusted Anvil");
    mud.send(admin, "soulboy find Dusty Cellar")
        .assert_contains("Dusty Cellar");
}

#[test]
fn soulboy_find_rusted_anvil_misses_in_live_world() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "anvil@example.com", "Anvil");
    mud.send(s, "soulboy find The Rusted Anvil")
        .assert_contains("Soulboy found no match for 'The Rusted Anvil'");
}

fn count_opens(text: &str) -> (usize, usize) {
    let opens = text.matches("You open the").count();
    let directed = text
        .lines()
        .filter(|line| line.contains("You open the") && line.contains("to the"))
        .count();
    (opens, directed)
}

#[test]
fn soulboy_autowalk_opens_door_once() {
    let mut mud = Mud::with_savage_soul_fixtures();
    mud.set_tick_step(Duration::from_millis(200));
    let s = login(&mut mud, "door@example.com", "Door");
    grant_soulboy(&mut mud, s, "Door", true);
    mud.send(s, "goto haven:tavern")
        .assert_contains("The Rusted Anvil");
    let started = mud.send(s, "soulboy walk The Privy");
    started.assert_contains("Walking");
    let arrived = wait_for(&mut mud, s, started.text(), "arrived at The Privy");
    let (opens, directed) = count_opens(&arrived);
    assert!(opens >= 1, "expected a door open in:\n{arrived}");
    assert_eq!(opens, directed, "duplicate door open text:\n{arrived}");
}

#[test]
fn mortal_soulboy_find_keeps_water_and_foundry() {
    let mut mud = Mud::with_savage_soul();
    let s = mortal_with_soulboy(&mut mud, "mortalfind@example.com", "Mortalfind");
    mud.send(s, "soulboy find Foundry Concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "soulboy find South Tully Lake")
        .assert_contains("will not route into water or impassable terrain");
}

#[test]
fn soulboy_unknown_input_after_pause_still_finishes() {
    let mut mud = Mud::with_savage_soul();
    mud.set_tick_step(Duration::from_millis(200));
    let s = with_soulboy(&mut mud, "unknown@example.com", "Unknown");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let started = mud.send(s, "soulboy walk Foundry Concourse");
    started.assert_contains("Walking");
    let missed = mud.send(s, "kill nobody");
    missed.assert_excludes("you are in combat");
    let unknown = mud.send(s, "xyzzy");
    let mut text = started.text().to_string();
    text.push_str(missed.text());
    text.push_str(unknown.text());
    wait_for(&mut mud, s, &text, "arrived at Foundry Concourse");
    mud.send(s, "look").assert_contains("Foundry Concourse");
}
