mod harness;
use harness::Mud;

#[test]
fn soul_creation_training_equipment_and_restart_preserve_state() {
    let mut mud = Mud::with_savage_soul();
    let (s, _) = mud.connect();
    for input in [
        "soul@example.com",
        "y",
        "secretpw",
        "c",
        "Savage",
        "1",
        "human",
        "",
    ] {
        let _ = mud.send(s, input);
    }
    mud.send(s, "look").assert_contains("Royal Oak Med Room");
    mud.send(s, "score")
        .assert_contains("600 total, 600 unspent")
        .assert_contains("Credits: 1000");
    mud.send(s, "train body").assert_contains("body is now 6");
    mud.send(s, "train faith").assert_contains("Faith cannot");
    mud.send(s, "learn unarmed fighter")
        .assert_contains("Learned");
    assert_eq!(
        mud.saved_character("Savage").game_state["savage_soul"]["attribute_levels"]["body"],
        1
    );
    for input in ["east", "east", "north", "north", "west"] {
        let _ = mud.send(s, input);
    }
    mud.send(s, "buy pocket knife")
        .assert_contains("900 credits remaining");
    mud.send(s, "wield pocket knife")
        .assert_contains("You wield Pocket Knife");
    mud.send(s, "buy light armor")
        .assert_contains("400 credits remaining");
    mud.send(s, "wear light armor")
        .assert_contains("You wear Light Armor");
    mud.send(s, "equipment")
        .assert_contains("Pocket Knife")
        .assert_contains("Light Armor");
    mud.send(s, "score").assert_contains("Armor DR 7");
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.reboot();
    let (s, _) = mud.connect();
    for input in ["soul@example.com", "secretpw", "1", ""] {
        let _ = mud.send(s, input);
    }
    mud.send(s, "score")
        .assert_contains("600 total, 500 unspent")
        .assert_contains("Credits: 400")
        .assert_contains("Pocket Knife");
    mud.send(s, "remove armor")
        .assert_contains("Equipment removed");
    mud.send(s, "score").assert_contains("Armor DR 6");
}

#[test]
fn leadership_combat_and_wizard_recovery_use_persistent_conditions() {
    let mut mud = Mud::with_savage_soul();
    let (s, _) = mud.connect();
    for input in [
        "combat@example.com",
        "y",
        "secretpw",
        "c",
        "Duelist",
        "1",
        "human",
        "",
    ] {
        let _ = mud.send(s, input);
    }
    mud.edit_character("Duelist", |c| c.roles.push(grim::Role::Admin));
    for input in ["east", "east", "north", "north", "west"] {
        let _ = mud.send(s, input);
    }
    mud.send(s, "combatlog detailed").assert_contains("Saved");
    mud.send(s, "attack sam")
        .assert_contains("Combat begins")
        .assert_contains("Initiative:")
        .assert_contains(" vs ");
    mud.send(s, "stop").assert_contains("You stop attacking");
    mud.send(s, "soulheal self")
        .assert_contains("Conditions restored and saved");
    assert_eq!(
        mud.saved_character("Duelist").game_state["savage_soul"]["injury"],
        "uninjured"
    );
    mud.send(s, "awardxp self 100")
        .assert_contains("XP awarded and saved");
    mud.send(s, "score").assert_contains("700 total");
}

fn enter(mud: &mut Mud, email: &str, name: &str) -> harness::Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
    s
}

#[test]
fn non_wizard_cannot_award_credits_or_create_items() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "mortal@example.com", "Mortal");
    let before = mud.saved_character("Mortal");
    mud.send(s, "awardcredits self 500")
        .assert_contains("That command requires wizard privileges.");
    mud.send(s, "createitem Combat Knife")
        .assert_contains("That command requires wizard privileges.");
    let after = mud.saved_character("Mortal");
    assert_eq!(after.credits, before.credits);
    assert_eq!(after.inventory.len(), before.inventory.len());
    mud.send(s, "credits")
        .assert_contains(&format!("{}", before.credits));
}

#[test]
fn wizard_awardcredits_and_createitem_persist() {
    let mut mud = Mud::with_savage_soul();
    let wiz = enter(&mut mud, "wiz@example.com", "Wizard");
    let other = enter(&mut mud, "ally@example.com", "Ally");
    mud.edit_character("Wizard", |c| c.roles.push(grim::Role::Admin));
    mud.send(wiz, "awardcredits self 500")
        .assert_contains("Credits awarded and saved")
        .assert_contains("1500 credits");
    mud.send(wiz, "credits").assert_contains("1500");
    assert_eq!(mud.saved_character("Wizard").credits, 1500);
    mud.send(wiz, "awardcredits Ally 250")
        .assert_contains("Ally now has 1250 credits");
    mud.recv(other)
        .assert_contains("A wizard awards you 250 credits")
        .assert_contains("1250 credits");
    assert_eq!(mud.saved_character("Ally").credits, 1250);
    mud.send(wiz, "createitem Combat Knife")
        .assert_contains("Created 1x Combat Knife for Wizard and saved.");
    mud.send(wiz, "wield Combat Knife")
        .assert_contains("You wield Combat Knife");
    assert!(mud
        .saved_character("Wizard")
        .inventory
        .iter()
        .any(|o| o.name == "Combat Knife"));
    mud.send(wiz, "createitem 3 iron-ingot")
        .assert_contains("Created 3x iron ingot for Wizard and saved.");
    let ingots: Vec<_> = mud
        .saved_character("Wizard")
        .inventory
        .into_iter()
        .filter(|o| o.name == "iron ingot")
        .collect();
    assert_eq!(ingots.len(), 3);
    assert!(ingots
        .iter()
        .all(|o| o.keywords.iter().any(|k| k == "craft:iron-ingot")));
    mud.send(wiz, "createitem Phoenix Resurrection Token")
        .assert_contains("Created 1x Phoenix Resurrection Token for Wizard and saved.");
    mud.send(wiz, "wear Phoenix Resurrection Token")
        .assert_contains("You wear Phoenix Resurrection Token");
    mud.send(wiz, "createitem to Ally Pocket Knife")
        .assert_contains("Created 1x Pocket Knife for Ally and saved.");
    mud.recv(other)
        .assert_contains("A wizard creates 1x Pocket Knife in your pack.");
    assert!(mud
        .saved_character("Ally")
        .inventory
        .iter()
        .any(|o| o.name == "Pocket Knife"));
    mud.send(wiz, "createitem custom Golden Key | A heavy brass key.")
        .assert_contains("Created 1x Golden Key for Wizard and saved.");
    let key = mud
        .saved_character("Wizard")
        .inventory
        .into_iter()
        .find(|o| o.name == "Golden Key")
        .expect("golden key");
    assert_eq!(key.description, vec!["A heavy brass key."]);
    mud.send(wiz, "createitem list token")
        .assert_contains("Phoenix Resurrection Token");
}

#[test]
fn wizard_created_combat_knife_sells_to_trader_sam() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "seller@example.com", "Seller");
    mud.edit_character("Seller", |c| c.roles.push(grim::Role::Admin));
    for input in ["east", "east", "north", "north", "west"] {
        let _ = mud.send(s, input);
    }
    mud.send(s, "createitem Combat Knife")
        .assert_contains("Created 1x Combat Knife for Seller and saved.");
    let knife = mud
        .saved_character("Seller")
        .inventory
        .into_iter()
        .find(|o| o.name == "Combat Knife")
        .expect("created knife");
    assert_eq!(
        knife.description,
        vec!["An Average-quality combat knife. It weighs 0.5 kg.".to_string()]
    );
    assert_eq!(
        knife.keywords,
        vec![
            "knife".to_string(),
            "combat".to_string(),
            "combat knife".to_string(),
            "weapon".to_string()
        ]
    );
    mud.send(s, "sell Combat Knife")
        .assert_contains("You sell 1 item(s) for 100 credits.");
}

#[test]
fn createitem_heavy_load_persists_action_restriction() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "loadwiz@example.com", "Loader");
    mud.edit_character("Loader", |c| c.roles.push(grim::Role::Admin));
    mud.send(s, "createitem 2 Heavy Armor")
        .assert_contains("Created 2x Heavy Armor for Loader and saved.");
    let saved = mud.saved_character("Loader");
    assert_eq!(
        saved.game_state["action_restriction"],
        serde_json::json!("You cannot act while incapacitated or helpless from your load.")
    );
    assert_eq!(
        saved.game_state["action_restriction_allow_drop"],
        serde_json::json!(true)
    );
}

fn walk(mud: &mut Mud, session: harness::Session, path: &[&str]) {
    for step in path {
        let _ = mud.send(session, step);
    }
}

fn to_rats(mud: &mut Mud, session: harness::Session) {
    walk(
        mud,
        session,
        &[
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
        ],
    );
}

fn to_trader(mud: &mut Mud, session: harness::Session) {
    walk(mud, session, &["east", "east", "north", "north", "west"]);
}

fn fortify_duel(mud: &mut Mud, player: &str, npc: &str) {
    mud.set_tick_step(std::time::Duration::from_millis(100));
    for name in [player, npc] {
        mud.edit_soul(name, |s| {
            s.armor_bonus = 100;
            s.sharp_armor_bonus = 100;
            s.armor_coverage = 100;
        });
    }
}

#[test]
fn non_wizard_cannot_zap_or_peace() {
    let mut mud = Mud::with_savage_soul();
    let s = enter(&mut mud, "nozap@example.com", "Nozap");
    to_rats(&mut mud, s);
    mud.send(s, "look").assert_contains("rat");
    mud.send(s, "zap rat")
        .assert_contains("That command requires wizard privileges.");
    mud.send(s, "look")
        .assert_contains("rat")
        .assert_excludes("corpse of the rat");
    fortify_duel(&mut mud, "Nozap", "rat");
    mud.send(s, "attack rat").assert_contains("Combat begins");
    mud.send(s, "peace")
        .assert_contains("That command requires wizard privileges.");
    assert!(mud
        .saved_character("Nozap")
        .game_state
        .contains_key("combat_opponent"));
    mud.send(s, "stop").assert_contains("You stop attacking");
}

#[test]
fn wizard_zap_kills_mob_stops_duel_and_refuses_bad_targets() {
    let mut mud = Mud::with_savage_soul();
    let wiz = enter(&mut mud, "zapwiz@example.com", "Zapwiz");
    let prey = enter(&mut mud, "prey@example.com", "Prey");
    mud.edit_character("Zapwiz", |c| c.roles.push(grim::Role::Admin));
    to_rats(&mut mud, wiz);
    to_rats(&mut mud, prey);
    mud.send(wiz, "zap").assert_contains("Use zap <mob>.");
    mud.send(wiz, "zap nobody")
        .assert_contains("That creature is not here.");
    mud.send(wiz, "zap Prey")
        .assert_contains("That creature is not here.");
    fortify_duel(&mut mud, "Prey", "rat");
    mud.send(prey, "attack rat")
        .assert_contains("Combat begins");
    mud.send(prey, "train body")
        .assert_contains("Finish combat before changing your build or equipment.");
    let xp_before = mud.saved_character("Prey").game_state["savage_soul"]["total_xp"].clone();
    mud.send(wiz, "zap rat")
        .assert_contains("You zap rat, killing it instantly.");
    mud.recv(prey)
        .assert_contains("rat is struck down.")
        .assert_contains("XP +0.")
        .assert_contains("Zapwiz zaps rat, killing it instantly.");
    mud.send(wiz, "look")
        .assert_contains("The corpse of the rat lies here.");
    mud.send(prey, "train").assert_contains("Unspent XP:");
    assert_eq!(
        mud.saved_character("Prey").game_state["savage_soul"]["total_xp"],
        xp_before
    );
    let mut later = String::new();
    for _ in 0..8 {
        later.push_str(mud.send(prey, "look").text());
    }
    assert!(!later.contains("Rat killed"), "{later}");
}

#[test]
fn hidden_wizard_zap_and_peace_do_not_leak_name() {
    let mut mud = Mud::with_savage_soul();
    let wiz = enter(&mut mud, "hidewiz@example.com", "Hidewiz");
    let observer = enter(&mut mud, "seer@example.com", "Seer");
    mud.edit_character("Hidewiz", |c| c.roles.push(grim::Role::Admin));
    to_rats(&mut mud, wiz);
    to_rats(&mut mud, observer);
    mud.send(wiz, "wizinvis on")
        .assert_contains("invisibility on");
    let _ = mud.recv(observer);
    fortify_duel(&mut mud, "Seer", "rat");
    mud.send(observer, "attack rat")
        .assert_contains("Combat begins");
    mud.send(wiz, "peace")
        .assert_contains("Peace settles over the room.");
    mud.recv(observer)
        .assert_contains("A calm wave settles over the room. All fighting stops.")
        .assert_excludes("Hidewiz");
    mud.send(wiz, "zap rat")
        .assert_contains("You zap rat, killing it instantly.");
    mud.recv(observer)
        .assert_contains("A bolt of force strikes rat, killing it instantly.")
        .assert_excludes("Hidewiz");
}

#[test]
fn wizard_peace_stops_room_fights_and_leaves_other_rooms() {
    let mut mud = Mud::with_savage_soul();
    let wiz = enter(&mut mud, "peacewiz@example.com", "Peacewiz");
    let hunter = enter(&mut mud, "peacehunt@example.com", "Peacehunt");
    let trader = enter(&mut mud, "peacetrade@example.com", "Peacetrade");
    mud.edit_character("Peacewiz", |c| c.roles.push(grim::Role::Admin));
    to_trader(&mut mud, wiz);
    mud.send(wiz, "peace")
        .assert_contains("There is no fighting here.");
    mud.send(wiz, "peace now")
        .assert_contains("Use peace with no arguments.");
    to_trader(&mut mud, hunter);
    to_rats(&mut mud, trader);
    fortify_duel(&mut mud, "Peacehunt", "Trader Sam");
    fortify_duel(&mut mud, "Peacetrade", "rat");
    mud.send(hunter, "attack sam")
        .assert_contains("Combat begins");
    mud.send(trader, "attack rat")
        .assert_contains("Combat begins");
    mud.send(wiz, "peace")
        .assert_contains("Peace settles over the room. Stopped 1 duel.");
    mud.send(trader, "train body")
        .assert_contains("Finish combat before changing your build or equipment.");
    mud.recv(hunter)
        .assert_contains("Peacewiz restores peace to the room. All fighting stops.");
    mud.send(hunter, "train").assert_contains("Unspent XP:");
    let mut later = String::new();
    for _ in 0..8 {
        later.push_str(mud.send(hunter, "look").text());
    }
    assert!(!later.contains("Sam killed"), "{later}");
    mud.send(wiz, "peace")
        .assert_contains("There is no fighting here.");
}

#[test]
fn wizard_zap_refuses_contained_medical_table_creature() {
    let mut mud = Mud::with_savage_soul();
    let wiz = enter(&mut mud, "tablezap@example.com", "Tablezap");
    mud.edit_character("Tablezap", |c| c.roles.push(grim::Role::Admin));
    to_rats(&mut mud, wiz);
    mud.send(wiz, "zap rat")
        .assert_contains("You zap rat, killing it instantly.");
    mud.send(wiz, "get corpse")
        .assert_contains("You pick up corpse of the rat");
    walk(
        &mut mud,
        wiz,
        &[
            "west",
            "west",
            "south",
            "west",
            "west",
            "west",
            "west",
            "southwest",
            "west",
            "west",
        ],
    );
    mud.send(wiz, "look").assert_contains("Royal Oak Med Room");
    mud.set_tick_step(std::time::Duration::from_millis(100));
    mud.send(wiz, "put corpse on table")
        .assert_contains("regenerates the rat")
        .assert_contains("containment field");
    mud.send(wiz, "zap rat")
        .assert_contains("The table's containment field prevents you from zapping it.");
    mud.send(wiz, "look")
        .assert_contains("alive on the medical table")
        .assert_contains("containment field")
        .assert_excludes("corpse of the rat");
}
