mod harness;
use grim::components::{ItemCondition, ItemDecay};
use grim::StoredObject;
use harness::{Mud, Session};

fn login(mud: &mut Mud, email: &str, name: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
    mud.edit_character(name, |c| c.roles.push(grim::Role::Admin));
    s
}

fn relog(mud: &mut Mud, email: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "secretpw", "1", ""] {
        let _ = mud.send(s, line);
    }
    s
}

fn catalog_item(id: &str, name: &str) -> StoredObject {
    StoredObject {
        condition: Some(ItemCondition {
            quality: 100,
            decay: None,
        }),
        name: name.into(),
        description: vec![format!("A {name}.")],
        keywords: {
            let mut keys = vec![name.into(), format!("craft:{id}")];
            keys.extend(name.split_whitespace().map(str::to_string));
            keys
        },
        room_description: format!("A {name} is here."),
    }
}

fn stash(
    mud: &mut Mud,
    s: Session,
    email: &str,
    name: &str,
    items: &[(&str, &str, usize)],
) -> Session {
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character(name, |c| {
        for (id, item_name, count) in items {
            for _ in 0..*count {
                c.inventory.push(catalog_item(id, item_name));
            }
        }
    });
    relog(mud, email)
}

fn count(mud: &Mud, name: &str, id: &str) -> usize {
    mud.saved_character(name)
        .inventory
        .iter()
        .filter(|i| i.keywords.iter().any(|k| k == &format!("craft:{id}")))
        .count()
}

fn wait_node(mud: &mut Mud, s: Session) {
    let _ = mud.send(s, "look");
    let _ = mud.send(s, "look");
}

fn deliver_here(mud: &mut Mud, s: Session, needle: &str) {
    let _ = mud.send(s, "goto foundry-works:foundry-concourse");
    mud.send(s, "deliver").assert_contains(needle);
}

fn deliver_tier(mud: &mut Mud, s: Session, name: &str) {
    deliver_here(mud, s, &format!("{{MMilestone complete{{x: {{W{name}{{x"));
}

#[test]
fn foundry_walks_west_from_southfield() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "walker@example.com", "Walker");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "west").assert_contains("Foundry Gate");
    mud.send(s, "read board")
        .assert_contains("HELP WANTED")
        .assert_contains("Foreman Rigs")
        .assert_contains("Foundry Concourse");
    let arrived = mud.send(s, "west");
    arrived
        .assert_contains("Foundry Concourse")
        .assert_contains("Foreman Rigs wipes grease")
        .assert_contains("could use some help");
    let greet = arrived.text();
    let pos_room = greet.find("Foundry Concourse").expect("room");
    let pos_emote = greet.find("Foreman Rigs wipes grease").expect("emote");
    let pos_say = greet.find("You look steady enough").expect("greeting say");
    assert!(pos_room < pos_emote && pos_emote < pos_say, "{greet}");
    mud.send(s, "look").assert_contains("Foreman Rigs");
    mud.send(s, "look console")
        .assert_contains("HUB milestone console");
    mud.send(s, "look bench").assert_contains("work bench");
    mud.send(s, "south").assert_contains("Foundry Supply Crib");
    mud.send(s, "list")
        .assert_contains("Quartermaster Wren")
        .assert_contains("salvage prybar")
        .assert_contains("iron plate");
}

#[test]
fn foundry_rooms_expose_nodes_and_stations() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "nodes@example.com", "Nodes");
    mud.send(s, "goto foundry-works:foundry-assembly")
        .assert_contains("Assembly Floor");
    mud.send(s, "look smelter").assert_contains("arc smelter");
    mud.send(s, "look saw").assert_contains("foundry bandsaw");
    mud.send(s, "look press").assert_contains("pressing table");
    mud.send(s, "west").assert_contains("Heavy Fabrication Bay");
    mud.send(s, "look assembler")
        .assert_contains("heavy assembler");
    mud.send(s, "look forge").assert_contains("plasma forge");
    mud.send(s, "south").assert_contains("Deep Quarry Trench");
    mud.send(s, "look outcrop")
        .assert_contains("titanium ore outcrop");
    mud.send(s, "east").assert_contains("Capacitor Ruin");
    mud.send(s, "look bank")
        .assert_contains("live capacitor bank");
    mud.send(s, "east").assert_contains("Reactor Conduit Vault");
    mud.send(s, "look conduit")
        .assert_contains("overcharged conduit");
    mud.send(s, "west").assert_contains("Capacitor Ruin");
    mud.send(s, "south").assert_contains("Slag Pit Nest");
    mud.send(s, "look vent")
        .assert_contains("crystalline sulfur vent");
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "look hull").assert_contains("rusted hull pile");
    mud.send(s, "north")
        .assert_contains("Shattered Timber Yard");
    mud.send(s, "look stack")
        .assert_contains("seasoned beam stack");
    mud.send(s, "goto foundry-works:foundry-scrap-heap")
        .assert_contains("Collapsed Scrap Heap");
    mud.send(s, "look seam")
        .assert_contains("coal and slag seam");
    mud.send(s, "goto foundry-works:foundry-copper-cut")
        .assert_contains("Exposed Copper Cut");
    mud.send(s, "look vein")
        .assert_contains("green copper vein");
}

#[test]
fn gather_yield_tools_cooldown_and_reboot() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "gather@example.com", "Gather");
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "gather hull")
        .assert_contains("You gather 1 scrap iron")
        .assert_contains("You gather bare-handed.");
    assert_eq!(count(&mud, "Gather", "scrap-iron"), 1);
    mud.send(s, "gather hull").assert_contains("cooling down");
    wait_node(&mut mud, s);
    s = stash(
        &mut mud,
        s,
        "gather@example.com",
        "Gather",
        &[("salvage-prybar", "salvage prybar", 1)],
    );
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "gather hull")
        .assert_contains("You gather 2 scrap iron")
        .assert_contains("You use salvage prybar.")
        .assert_excludes("bare-handed");
    assert_eq!(count(&mud, "Gather", "scrap-iron"), 3);
    wait_node(&mut mud, s);
    s = stash(
        &mut mud,
        s,
        "gather@example.com",
        "Gather",
        &[("auto-extractor-rig", "auto-extractor rig", 1)],
    );
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "gather hull")
        .assert_contains("You gather 3 scrap iron")
        .assert_contains("You use salvage prybar.")
        .assert_contains("Your auto-extractor rig adds 1 yield.");
    assert_eq!(count(&mud, "Gather", "scrap-iron"), 6);
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.reboot();
    let s = relog(&mut mud, "gather@example.com");
    assert_eq!(count(&mud, "Gather", "scrap-iron"), 6);
    mud.send(s, "inventory").assert_contains("scrap iron");
}

#[test]
fn deep_nodes_name_floor_required_tools() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "floor@example.com", "Floor");
    let cases = [
        (
            "foundry-works:foundry-deep-quarry",
            "Deep Quarry Trench",
            "iron-pickaxe",
            "iron pickaxe",
            "drop pickaxe",
            "gather outcrop",
        ),
        (
            "foundry-works:foundry-capacitor-ruin",
            "Capacitor Ruin",
            "soldering-iron",
            "soldering iron",
            "drop soldering iron",
            "gather bank",
        ),
        (
            "foundry-works:foundry-reactor-vault",
            "Reactor Conduit Vault",
            "power-drill",
            "power drill",
            "drop power drill",
            "gather conduit",
        ),
        (
            "foundry-works:foundry-slag-pit",
            "Slag Pit Nest",
            "iron-pickaxe",
            "iron pickaxe",
            "drop pickaxe",
            "gather vent",
        ),
    ];
    for (room, place, id, name, drop, gather) in cases {
        s = stash(&mut mud, s, "floor@example.com", "Floor", &[(id, name, 1)]);
        mud.send(s, &format!("goto {room}")).assert_contains(place);
        mud.send(s, drop)
            .assert_contains(&format!("You drop {name}"));
        mud.send(s, gather)
            .assert_contains(&format!("You use {name}."))
            .assert_excludes("bare-handed");
    }
}

#[test]
fn batch_craft_and_tier_gate() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "smithy@example.com", "Smithy");
    s = stash(
        &mut mud,
        s,
        "smithy@example.com",
        "Smithy",
        &[("iron-ingot", "iron ingot", 2)],
    );
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "craft 2 iron plate")
        .assert_contains("You craft iron plate x2")
        .assert_contains("4 iron plate");
    assert_eq!(count(&mud, "Smithy", "iron-plate"), 4);
    mud.send(s, "goto foundry-works:foundry-assembly")
        .assert_contains("Assembly Floor");
    mud.send(s, "craft steel billet")
        .assert_contains("requires Foundry Tier 1");
}

#[test]
fn deliver_foundry_milestones_and_contract() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "master@example.com", "Master");
    let before = mud.saved_character("Master");
    let xp = before.game_state["savage_soul"]["total_xp"]
        .as_i64()
        .unwrap();
    let credits = before.credits;
    s = stash(
        &mut mud,
        s,
        "master@example.com",
        "Master",
        &[
            ("smelter-core", "smelter core", 2),
            ("gear-assembly", "gear assembly", 2),
            ("iron-plate", "iron plate", 4),
        ],
    );
    deliver_tier(&mut mud, s, "Powered Bench");
    mud.send(s, "workshop").assert_contains("Foundry Tier 1");
    let after1 = mud.saved_character("Master");
    assert_eq!(
        after1.game_state["savage_soul"]["total_xp"]
            .as_i64()
            .unwrap(),
        xp + 250
    );
    assert_eq!(after1.credits, credits + 300);
    assert_eq!(after1.game_state["foundry"]["tier"], 1);
    assert_eq!(after1.game_state["quest_points"], 5);
    mud.send(s, "south").assert_contains("Foundry Supply Crib");
    assert_eq!(
        mud.saved_character("Master").game_state["savage_soul"]["total_xp"]
            .as_i64()
            .unwrap(),
        xp + 250
    );
    s = stash(
        &mut mud,
        s,
        "master@example.com",
        "Master",
        &[
            ("iron-ingot", "iron ingot", 2),
            ("coal-chunk", "coal chunk", 1),
        ],
    );
    mud.send(s, "goto foundry-works:foundry-assembly")
        .assert_contains("Assembly Floor");
    mud.send(s, "craft steel billet")
        .assert_contains("You craft steel billet");
    s = stash(
        &mut mud,
        s,
        "master@example.com",
        "Master",
        &[
            ("reinforced-frame", "reinforced frame", 2),
            ("motor-assembly", "motor assembly", 2),
            ("circuit-board", "circuit board", 3),
        ],
    );
    deliver_tier(&mut mud, s, "Automated Assembly");
    s = stash(
        &mut mud,
        s,
        "master@example.com",
        "Master",
        &[
            ("control-unit", "control unit", 2),
            ("hydraulic-press-module", "hydraulic press module", 2),
            ("alloy-plate", "alloy plate", 4),
            ("flux-crystal", "flux crystal", 2),
        ],
    );
    deliver_tier(&mut mud, s, "Heavy Fabrication");
    let done = mud.saved_character("Master");
    assert_eq!(done.game_state["foundry"]["tier"], 3);
    assert_eq!(done.game_state["quest_points"], 20);
    assert!(done.game_state["quests"]
        .as_array()
        .unwrap()
        .iter()
        .any(|q| q.as_str() == Some("Master of the Southfield Foundry")));
    s = stash(
        &mut mud,
        s,
        "master@example.com",
        "Master",
        &[
            ("reinforced-frame", "reinforced frame", 1),
            ("alloy-plate", "alloy plate", 2),
            ("control-unit", "control unit", 1),
        ],
    );
    deliver_here(&mut mud, s, "Foundry Supply Shipment");
    assert_eq!(
        mud.saved_character("Master").game_state["foundry"]["contracts_completed"],
        1
    );
}

#[test]
fn kill_reduce_and_wear_foundry_gear() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "scrapper@example.com", "Scrapper");
    s = stash(
        &mut mud,
        s,
        "scrapper@example.com",
        "Scrapper",
        &[
            ("salvage-prybar", "salvage prybar", 1),
            ("scrapper-vest", "scrapper vest", 1),
        ],
    );
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character("Scrapper", |c| {
        let soul = c.game_state.get_mut("savage_soul").unwrap();
        soul["mass"] = serde_json::json!(12);
        soul["attribute_levels"]["melee_attack"] = serde_json::json!(8);
    });
    s = relog(&mut mud, "scrapper@example.com");
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "defend none").assert_contains("Defense");
    mud.send(s, "wield prybar")
        .assert_contains("You wield salvage prybar");
    let mut transcript = mud.send(s, "kill skitterer").text().to_string();
    for _ in 0..200 {
        transcript.push_str(mud.send(s, "look").text());
        if transcript.contains("killed") {
            break;
        }
    }
    assert!(
        transcript.contains("killed") || transcript.contains("corpse of the scrap skitterer"),
        "{transcript}"
    );
    mud.send(s, "get corpse")
        .assert_contains("You pick up corpse of the scrap skitterer");
    mud.send(s, "reduce corpse")
        .assert_contains("You reduce")
        .assert_contains("scrap iron");
    assert_eq!(count(&mud, "Scrapper", "scrap-iron"), 1);
    mud.send(s, "wield prybar")
        .assert_contains("You wield salvage prybar");
    mud.send(s, "wear vest")
        .assert_contains("You wear scrapper vest");
}

fn expired_item(id: &str, name: &str) -> StoredObject {
    let mut item = catalog_item(id, name);
    item.condition = Some(ItemCondition {
        quality: 100,
        decay: Some(ItemDecay {
            started_at: 1,
            expires_at: 1,
        }),
    });
    item
}

fn relog_edit(
    mud: &mut Mud,
    s: Session,
    email: &str,
    name: &str,
    edit: impl FnOnce(&mut grim::StoredCharacter),
) -> Session {
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character(name, edit);
    relog(mud, email)
}

fn start_combat(mud: &mut Mud, s: Session) {
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "defend none").assert_contains("Defense");
    let _ = mud.send(s, "kill skitterer");
}

fn fortify_duel(mud: &mut Mud, player: &str, npc: &str) {
    for name in [player, npc] {
        mud.edit_soul(name, |s| {
            s.armor_bonus = 100;
            s.sharp_armor_bonus = 100;
            s.armor_coverage = 100;
        });
    }
}

#[test]
fn gather_cooldown_persists_across_relog() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "cool@example.com", "Cooler");
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.set_tick_step(std::time::Duration::from_millis(100));
    mud.send(s, "gather hull")
        .assert_contains("You gather 1 scrap iron");
    let before = count(&mud, "Cooler", "scrap-iron");
    let id = mud.saved_character("Cooler").id;
    let s = relog_edit(&mut mud, s, "cool@example.com", "Cooler", |_| {});
    assert_eq!(mud.saved_character("Cooler").id, id);
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "gather hull")
        .assert_contains("That node is still cooling down.");
    assert_eq!(count(&mud, "Cooler", "scrap-iron"), before);
}

#[test]
fn gather_deliver_craft_refuse_combat_and_incapacitation() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "guard@example.com", "Guard");
    s = stash(
        &mut mud,
        s,
        "guard@example.com",
        "Guard",
        &[
            ("iron-ingot", "iron ingot", 1),
            ("smelter-core", "smelter core", 2),
            ("gear-assembly", "gear assembly", 2),
            ("iron-plate", "iron plate", 4),
        ],
    );
    mud.set_tick_step(std::time::Duration::from_millis(100));
    fortify_duel(&mut mud, "Guard", "scrap skitterer");
    start_combat(&mut mud, s);
    mud.send(s, "gather hull")
        .assert_contains("Finish combat before you gather.");
    let _ = mud.send(s, "stop");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    fortify_duel(&mut mud, "Guard", "Foreman Rigs");
    let _ = mud.send(s, "kill rigs");
    mud.send(s, "deliver")
        .assert_contains("Finish combat before you deliver.");
    mud.send(s, "craft iron plate")
        .assert_contains("Finish combat before crafting or reducing items.");
    let _ = mud.send(s, "stop");
    s = relog_edit(&mut mud, s, "guard@example.com", "Guard", |c| {
        c.game_state.get_mut("savage_soul").unwrap()["stunned"] = serde_json::json!(true);
    });
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "gather hull")
        .assert_contains("You cannot gather in your current condition.");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "deliver")
        .assert_contains("You cannot deliver in your current condition.");
    mud.send(s, "craft iron plate")
        .assert_contains("You cannot craft in your current condition.");
    assert_eq!(count(&mud, "Guard", "iron-ingot"), 1);
    assert_eq!(count(&mud, "Guard", "iron-plate"), 4);
}

#[test]
fn expired_tools_and_ingredients_are_rejected() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "rot@example.com", "Rot");
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character("Rot", |c| {
        c.inventory
            .push(expired_item("iron-pickaxe", "iron pickaxe"));
        for _ in 0..2 {
            c.inventory
                .push(expired_item("smelter-core", "smelter core"));
        }
        for _ in 0..2 {
            c.inventory
                .push(expired_item("gear-assembly", "gear assembly"));
        }
        for _ in 0..4 {
            c.inventory.push(expired_item("iron-plate", "iron plate"));
        }
        c.inventory.push(expired_item("iron-ingot", "iron ingot"));
    });
    s = relog(&mut mud, "rot@example.com");
    mud.send(s, "goto foundry-works:foundry-deep-quarry")
        .assert_contains("Deep Quarry Trench");
    mud.send(s, "gather outcrop")
        .assert_contains("You need one of these tools");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "deliver").assert_contains("You need");
    mud.send(s, "craft iron plate").assert_contains("You need");
    assert_eq!(mud.saved_character("Rot").game_state.get("foundry"), None);
    assert_eq!(count(&mud, "Rot", "iron-plate"), 0);
}

#[test]
fn equipped_weapon_and_armor_are_not_consumed() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "worn@example.com", "Worn");
    s = stash(
        &mut mud,
        s,
        "worn@example.com",
        "Worn",
        &[
            ("iron-ingot", "iron ingot", 2),
            ("smelter-core", "smelter core", 2),
            ("gear-assembly", "gear assembly", 2),
            ("iron-plate", "iron plate", 4),
            ("salvage-prybar", "salvage prybar", 1),
            ("scrapper-vest", "scrapper vest", 1),
        ],
    );
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character("Worn", |c| {
        let soul = c.game_state.get_mut("savage_soul").unwrap();
        soul["mass"] = serde_json::json!(12);
        soul["weapon"] = serde_json::json!("iron ingot");
        soul["armor"] = serde_json::json!("iron plate");
    });
    s = relog(&mut mud, "worn@example.com");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "craft iron plate")
        .assert_contains("You need 1 iron ingot");
    assert_eq!(count(&mud, "Worn", "iron-ingot"), 2);
    mud.send(s, "deliver")
        .assert_contains("You need 4 iron plate");
    assert_eq!(count(&mud, "Worn", "iron-plate"), 4);
    s = relog_edit(&mut mud, s, "worn@example.com", "Worn", |c| {
        let soul = c.game_state.get_mut("savage_soul").unwrap();
        soul["weapon"] = serde_json::json!("salvage prybar");
        soul["armor"] = serde_json::json!("scrapper vest");
    });
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "craft iron plate")
        .assert_contains("You craft iron plate");
    assert_eq!(count(&mud, "Worn", "salvage-prybar"), 1);
    assert_eq!(count(&mud, "Worn", "scrapper-vest"), 1);
}

#[test]
fn overflow_rejects_delivery_without_mutating_state() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "cap@example.com", "Cap");
    s = stash(
        &mut mud,
        s,
        "cap@example.com",
        "Cap",
        &[
            ("smelter-core", "smelter core", 2),
            ("gear-assembly", "gear assembly", 2),
            ("iron-plate", "iron plate", 4),
        ],
    );
    s = relog_edit(&mut mud, s, "cap@example.com", "Cap", |c| {
        c.game_state
            .insert("quest_points".into(), serde_json::json!(u64::MAX));
    });
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "deliver")
        .assert_contains("Quest point overflow.");
    let after = mud.saved_character("Cap");
    assert_eq!(after.game_state["quest_points"], u64::MAX);
    assert!(!after.game_state.contains_key("foundry"));
    assert_eq!(count(&mud, "Cap", "iron-plate"), 4);
    s = stash(
        &mut mud,
        s,
        "cap@example.com",
        "Cap",
        &[
            ("reinforced-frame", "reinforced frame", 1),
            ("alloy-plate", "alloy plate", 2),
            ("control-unit", "control unit", 1),
        ],
    );
    s = relog_edit(&mut mud, s, "cap@example.com", "Cap", |c| {
        c.game_state.insert(
            "foundry".into(),
            serde_json::json!({"tier": 3, "contracts_completed": u32::MAX}),
        );
        c.game_state
            .insert("quest_points".into(), serde_json::json!(0));
    });
    deliver_here(&mut mud, s, "Contract count overflow.");
    let done = mud.saved_character("Cap");
    assert_eq!(done.game_state["foundry"]["contracts_completed"], u32::MAX);
    assert_eq!(count(&mud, "Cap", "reinforced-frame"), 1);
    assert_eq!(count(&mud, "Cap", "alloy-plate"), 2);
}

#[test]
fn foundry_rigs_talk_and_quests_persist() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "guide@example.com", "Guide");
    mud.send(s, "quests")
        .assert_contains("Available Lead: Foreman Rigs in Foundry Concourse")
        .assert_excludes("Stage 1 of 3: Powered Bench")
        .assert_excludes("[0/4]");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse")
        .assert_contains("could use some help");
    mud.send(s, "look").assert_excludes("could use some help");
    mud.send(s, "talk to rigs")
        .assert_contains("battered work slip")
        .assert_contains("Foreman Rigs says")
        .assert_contains("Powered Bench")
        .assert_contains("Supply Crib")
        .assert_excludes("Locations:")
        .assert_excludes("{MRewards{x:")
        .assert_excludes("Rewards:");
    assert_eq!(
        mud.saved_character("Guide").game_state["foundry"]["quest_accepted"],
        true
    );
    mud.send(s, "inventory")
        .assert_contains("battered work slip");
    mud.send(s, "read work slip")
        .assert_contains("Battered Work Slip: Rebuild the Southfield Foundry")
        .assert_contains("Stage 1 of 3: Powered Bench")
        .assert_contains("[0/4]")
        .assert_contains("Locations:")
        .assert_contains("{MRewards{x:");
    mud.send(s, "look").assert_excludes("could use some help");
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    s = relog(&mut mud, "guide@example.com");
    mud.send(s, "inventory")
        .assert_contains("battered work slip");
    s = stash(
        &mut mud,
        s,
        "guide@example.com",
        "Guide",
        &[
            ("salvage-prybar", "salvage prybar", 1),
            ("iron-plate", "iron plate", 1),
        ],
    );
    mud.send(s, "quests")
        .assert_contains("Active Quest: Rebuild the Southfield Foundry")
        .assert_contains("Stage 1 of 3: Powered Bench")
        .assert_contains("[x]")
        .assert_contains("[1/4]")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse")
        .assert_excludes("could use some help");
}

#[test]
fn accept_keeps_live_xp_and_quest_flag_after_move_or_quit() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "xpkeep@example.com", "Xpkeep");
    let before = mud.saved_character("Xpkeep").game_state["savage_soul"]["total_xp"]
        .as_i64()
        .unwrap();
    mud.send(s, "awardxp Xpkeep 75")
        .assert_contains("XP awarded");
    mud.edit_character("Xpkeep", |c| {
        c.game_state.get_mut("savage_soul").unwrap()["total_xp"] = serde_json::json!(before);
        c.game_state.get_mut("savage_soul").unwrap()["stunned"] = serde_json::json!(true);
    });
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.")
        .assert_contains("Foreman Rigs says")
        .assert_excludes("Locations:")
        .assert_excludes("{MRewards{x:")
        .assert_excludes("Rewards:");
    mud.send(s, "inventory")
        .assert_contains("battered work slip");
    mud.send(s, "east").assert_contains("Foundry Gate");
    mud.send(s, "east").assert_contains("East Southfield");
    let moved = mud.saved_character("Xpkeep");
    assert_eq!(moved.game_state["foundry"]["quest_accepted"], true);
    assert_eq!(
        moved.game_state["savage_soul"]["total_xp"]
            .as_i64()
            .unwrap(),
        before + 75
    );
    assert_eq!(moved.game_state["savage_soul"]["stunned"], false);
    let _ = mud.send(s, "quit");
    let quit = mud.saved_character("Xpkeep");
    assert_eq!(quit.game_state["foundry"]["quest_accepted"], true);
    assert_eq!(
        quit.game_state["savage_soul"]["total_xp"].as_i64().unwrap(),
        before + 75
    );
}

#[test]
fn read_board_is_ordinary_look() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "looker@example.com", "Looker");
    mud.send(s, "goto foundry-works:foundry-gate")
        .assert_contains("Foundry Gate");
    mud.send(s, "look board")
        .assert_contains("HELP WANTED")
        .assert_contains("Foreman Rigs");
    mud.send(s, "read board")
        .assert_contains("HELP WANTED")
        .assert_excludes("Stage 1 of 3: Powered Bench");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    let look = mud.send(s, "look board");
    let text = look.text();
    assert!(!text.contains("Rebuild the Southfield Foundry"), "{text}");
    let read = mud.send(s, "read board");
    let text = read.text();
    assert!(!text.contains("Rebuild the Southfield Foundry"), "{text}");
    mud.send(s, "goto savsoul:morlocklakedock")
        .assert_contains("Tully Lake Docks");
    mud.send(s, "look board")
        .assert_contains("The new boards on the dock do not seem to be nailed in place");
    mud.send(s, "read board")
        .assert_contains("The new boards on the dock do not seem to be nailed in place");
    mud.send(s, "goto lpc-praxis:building")
        .assert_contains("A filthy rat");
    mud.send(s, "look board")
        .assert_contains("It is rotting from exposure to the weather.");
    mud.send(s, "read board")
        .assert_contains("It is rotting from exposure to the weather.");
}

#[test]
fn ask_rigs_and_accept_in_concourse() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "rigs@example.com", "Rigs");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "ask rigs help")
        .assert_contains("battered work slip")
        .assert_contains("Foreman Rigs says")
        .assert_contains("Powered Bench")
        .assert_contains("Supply Crib")
        .assert_excludes("Locations:")
        .assert_excludes("{MRewards{x:")
        .assert_excludes("Rewards:");
    mud.send(s, "ask rigs")
        .assert_contains("Foreman Rigs says")
        .assert_contains("work slip")
        .assert_excludes("Locations:")
        .assert_excludes("[0/4]");
    mud.send(s, "read slip")
        .assert_contains("Stage 1 of 3: Powered Bench")
        .assert_contains("[0/4]");
    mud.send(s, "accept")
        .assert_contains("Active Quest: Rebuild the Southfield Foundry");
}

#[test]
fn ask_rigs_mid_stage_strips_summary_color() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "plain@example.com", "Plain");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept").assert_contains("battered work slip");
    mud.send(s, "ask rigs")
        .assert_contains("Foreman Rigs says")
        .assert_contains(
            "Gather yard salvage, craft Powered Bench parts, and deliver them at the HUB console.",
        )
        .assert_excludes("{W")
        .assert_excludes("{b");
    mud.send(s, "read work slip").assert_contains(
        "{WGather yard salvage, craft Powered Bench parts, and deliver them{x at the HUB console.",
    );
}

#[test]
fn talk_to_rigs_notices_ready_pack() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "pack@example.com", "Pack");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "talk to rigs")
        .assert_contains("battered work slip");
    s = stash(
        &mut mud,
        s,
        "pack@example.com",
        "Pack",
        &[
            ("smelter-core", "smelter core", 2),
            ("gear-assembly", "gear assembly", 2),
            ("iron-plate", "iron plate", 4),
        ],
    );
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "talk to rigs")
        .assert_contains("Looks like you have everything for Stage 1 of 3: Powered Bench")
        .assert_contains("use deliver");
}

#[test]
fn deliver_advances_quests_and_completes_foundry() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "stages@example.com", "Stages");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    s = stash(
        &mut mud,
        s,
        "stages@example.com",
        "Stages",
        &[
            ("smelter-core", "smelter core", 2),
            ("gear-assembly", "gear assembly", 2),
            ("iron-plate", "iron plate", 4),
        ],
    );
    deliver_here(&mut mud, s, "Stage 2 of 3: Automated Assembly");
    assert_eq!(
        mud.saved_character("Stages").game_state["foundry"]["quest_accepted"],
        true
    );
    mud.send(s, "quests")
        .assert_contains("Stage 2 of 3: Automated Assembly")
        .assert_contains("reinforced frame")
        .assert_contains("Assembly Floor");
    s = stash(
        &mut mud,
        s,
        "stages@example.com",
        "Stages",
        &[
            ("reinforced-frame", "reinforced frame", 2),
            ("motor-assembly", "motor assembly", 2),
            ("circuit-board", "circuit board", 3),
        ],
    );
    deliver_here(&mut mud, s, "Stage 3 of 3: Heavy Fabrication");
    s = stash(
        &mut mud,
        s,
        "stages@example.com",
        "Stages",
        &[
            ("control-unit", "control unit", 2),
            ("hydraulic-press-module", "hydraulic press module", 2),
            ("alloy-plate", "alloy plate", 4),
            ("flux-crystal", "flux crystal", 2),
        ],
    );
    let _ = mud.send(s, "goto foundry-works:foundry-concourse");
    mud.send(s, "deliver")
        .assert_contains("{MQuest complete{x:")
        .assert_contains("Master of the Southfield Foundry")
        .assert_excludes("{{MQuest complete");
    mud.send(s, "quests")
        .assert_contains("Master of the Southfield Foundry")
        .assert_contains("Repeatable Contract: Foundry Supply Shipment")
        .assert_contains("Plasma Forge");
}

#[test]
fn accept_refuses_combat_incapacity_and_wrong_room() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "deny@example.com", "Deny");
    mud.send(s, "goto foundry-works:foundry-salvage-yard")
        .assert_contains("Outer Salvage Yard");
    mud.send(s, "accept").assert_contains(
        "Foreman Rigs handles new hands in the Foundry Concourse (west of East Southfield, through Foundry Gate). Head there and talk to him.",
    );
    mud.send(s, "goto foundry-works:foundry-gate")
        .assert_contains("Foundry Gate");
    mud.send(s, "accept").assert_contains(
        "Foreman Rigs handles new hands in the Foundry Concourse (west of East Southfield, through Foundry Gate). Head there and talk to him.",
    );
    mud.set_tick_step(std::time::Duration::from_millis(100));
    fortify_duel(&mut mud, "Deny", "scrap skitterer");
    start_combat(&mut mud, s);
    mud.send(s, "accept")
        .assert_contains("Finish combat before you accept.");
    let _ = mud.send(s, "stop");
    let s = relog_edit(&mut mud, s, "deny@example.com", "Deny", |c| {
        c.game_state.get_mut("savage_soul").unwrap()["stunned"] = serde_json::json!(true);
    });
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("You cannot accept in your current condition.");
    mud.send(s, "talk to rigs")
        .assert_contains("You cannot accept in your current condition.");
}

#[test]
fn activate_soulboy_mentions_foundry_stage() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "boy@example.com", "Boy");
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    mud.send(s, "activate soulboy")
        .assert_contains("Active Foundry quest: Stage 1 of 3: Powered Bench")
        .assert_contains("Use quests for goals and locations.");
}

#[test]
fn progressed_tier_one_without_accept_shows_stage_two() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "tier1@example.com", "Tierone");
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    let s = relog_edit(&mut mud, s, "tier1@example.com", "Tierone", |c| {
        c.game_state.insert(
            "foundry".into(),
            serde_json::json!({"tier": 1, "contracts_completed": 0}),
        );
    });
    mud.send(s, "activate soulboy")
        .assert_contains("Active Foundry quest: Stage 2 of 3: Automated Assembly")
        .assert_contains("Use quests for goals and locations.");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse")
        .assert_excludes("could use some help");
    let accepted = mud.send(s, "accept");
    accepted
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.")
        .assert_excludes("Stage 1 of 3: Powered Bench");
    mud.send(s, "read work slip")
        .assert_contains("Stage 2 of 3: Automated Assembly")
        .assert_excludes("Stage 1 of 3: Powered Bench");
    assert_eq!(
        mud.saved_character("Tierone").game_state["foundry"]["quest_accepted"],
        true
    );
    assert_eq!(
        mud.saved_character("Tierone").game_state["foundry"]["tier"],
        1
    );
}

const RIGS_GREET: &str = "could use some help";
const RIGS_NOD: &str = "Foreman Rigs nods as the console chimes.";
const NEXT_STAGE: &str =
    "{WNext stage{x: Stage 2 of 3: Automated Assembly. Use quests or talk to rigs for goals and locations.";

fn stage_one_pack() -> [(&'static str, &'static str, usize); 3] {
    [
        ("smelter-core", "smelter core", 2),
        ("gear-assembly", "gear assembly", 2),
        ("iron-plate", "iron plate", 4),
    ]
}

#[test]
fn deliver_omits_rigs_nod_when_foreman_is_down() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "nod@example.com", "Nodder");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    s = stash(&mut mud, s, "nod@example.com", "Nodder", &stage_one_pack());
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.edit_soul("Foreman Rigs", |soul| soul.stunned = true);
    mud.send(s, "deliver")
        .assert_contains("{MMilestone complete{x: {WPowered Bench{x")
        .assert_contains(NEXT_STAGE)
        .assert_excludes(RIGS_NOD);
}

#[test]
fn concourse_greeting_waits_for_temporary_skips() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "wait@example.com", "Waiter");
    mud.edit_soul("Foreman Rigs", |soul| soul.stunned = true);
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse")
        .assert_excludes(RIGS_GREET);
    mud.edit_soul("Foreman Rigs", |soul| soul.stunned = false);
    mud.recv(s).assert_contains(RIGS_GREET);
    mud.send(s, "look").assert_excludes(RIGS_GREET);

    let s = login(&mut mud, "stun@example.com", "Stunner");
    mud.edit_soul("Stunner", |soul| soul.stunned = true);
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse")
        .assert_excludes(RIGS_GREET);
    mud.send(s, "recover")
        .assert_contains("recover from stun")
        .assert_contains(RIGS_GREET);
    mud.send(s, "look").assert_excludes(RIGS_GREET);

    let s = login(&mut mud, "fight@example.com", "Fighter");
    mud.edit_soul("Foreman Rigs", |soul| soul.stunned = true);
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse")
        .assert_excludes(RIGS_GREET);
    mud.move_named_to_room_of("Quartermaster Wren", "Fighter");
    mud.send(s, "defend none").assert_contains("Defense");
    mud.send(s, "kill wren").assert_excludes(RIGS_GREET);
    mud.edit_soul("Foreman Rigs", |soul| soul.stunned = false);
    mud.recv(s).assert_excludes(RIGS_GREET);
    let stopped = mud.send(s, "stop");
    stopped.assert_contains("You stop attacking");
    mud.edit_soul("Fighter", |soul| {
        soul.stunned = false;
        soul.unconscious = false;
        soul.comatose = false;
    });
    let greeted = format!("{}{}", stopped.text(), mud.recv(s).text());
    assert!(greeted.contains(RIGS_GREET), "{greeted}");
    mud.send(s, "look").assert_excludes(RIGS_GREET);
}

#[test]
fn say_and_tell_reach_foreman_rigs() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "talker@example.com", "Talker");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "say no thanks")
        .assert_contains("You say")
        .assert_excludes("battered work slip");
    mud.send(s, "say not interested")
        .assert_excludes("battered work slip");
    mud.send(s, "quests")
        .assert_contains("Available Lead: Foreman Rigs")
        .assert_excludes("Active Quest");
    let spoken = mud.send(s, "say what work?");
    spoken
        .assert_contains("You say")
        .assert_contains("what work?")
        .assert_contains("battered work slip")
        .assert_contains("Foreman Rigs says")
        .assert_contains("Good. Start by getting the Powered Bench back online")
        .assert_excludes("Locations:")
        .assert_excludes("{MRewards{x:")
        .assert_excludes("Rewards:");
    let text = spoken.text();
    let pos_say = text.find("You say").expect("say echo");
    let pos_emote = text
        .find("Foreman Rigs nods and hands you a battered work slip.")
        .expect("rigs emote");
    let pos_rigs = text
        .find("Good. Start by getting the Powered Bench back online")
        .expect("rigs say");
    assert!(pos_say < pos_emote && pos_emote < pos_rigs, "{text}");
    assert!(
        text.contains("\n\n") || text[pos_say..pos_emote].contains('\n'),
        "{text}"
    );
    mud.send(s, "quests")
        .assert_contains("Active Quest")
        .assert_contains("Stage 1");
    mud.send(s, "say nice weather")
        .assert_contains("You say")
        .assert_contains("nice weather")
        .assert_excludes("Foreman Rigs says");
    mud.send(s, "say rigs what next?")
        .assert_contains("Foreman Rigs says")
        .assert_contains("work slip")
        .assert_excludes("Locations:");
    mud.send(s, "look work slip")
        .assert_contains("Stage 1 of 3: Powered Bench");

    let q = login(&mut mud, "quote@example.com", "Quoter");
    mud.send(q, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(q, "'what work?")
        .assert_contains("You say")
        .assert_contains("what work?")
        .assert_contains("battered work slip");
    mud.send(q, "quests")
        .assert_contains("Active Quest")
        .assert_contains("Stage 1");

    let t = login(&mut mud, "teller@example.com", "Teller");
    mud.send(t, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(t, "tell rigs what work?")
        .assert_contains("battered work slip");
    mud.send(t, "tell foreman what work?")
        .assert_contains("Foreman Rigs says")
        .assert_contains("work slip");
    mud.send(t, "tell foreman rigs what work?")
        .assert_contains("Foreman Rigs says")
        .assert_contains("work slip");

    let a = login(&mut mud, "alice-tell@example.com", "Alice");
    let b = login(&mut mud, "bob-tell@example.com", "Bob");
    mud.send(a, "tell Bob hi")
        .assert_contains("You tell Bob 'hi'");
    mud.recv(b).assert_contains("Alice tells you 'hi'");
    mud.send(a, "tell ghost hi")
        .assert_contains("No one named 'ghost' is here to tell.");
}

#[test]
fn tell_and_whisper_cover_npcs_and_visibility() {
    let mut mud = Mud::with_savage_soul();
    let d = login(&mut mud, "dontknow@example.com", "Dontknow");
    mud.send(d, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(d, "say I do not know what work you mean")
        .assert_contains("battered work slip");
    mud.send(d, "quests")
        .assert_contains("Active Quest")
        .assert_contains("Stage 1");

    let w = login(&mut mud, "whisper@example.com", "Whisper");
    mud.send(w, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(w, "whisper rigs what work?")
        .assert_contains("battered work slip");

    let u = login(&mut mud, "tullytell@example.com", "Asker");
    mud.send(u, "goto savsoul:smallwhiteshack")
        .assert_contains("Small Shack Interior");
    let mut tully = mud
        .send(u, "tell tully how do I level up?")
        .text()
        .to_string();
    for _ in 0..8 {
        if tully.contains("Tully says") {
            break;
        }
        tully.push_str(mud.recv(u).text());
    }
    assert!(tully.contains("Tully says"), "{tully}");
    assert!(tully.contains("no automatic class-level"), "{tully}");

    let hidden = login(&mut mud, "rigston@example.com", "Rigston");
    mud.send(hidden, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(hidden, "wizinvis")
        .assert_contains("invisibility on");
    let hand = login(&mut mud, "hand@example.com", "Hand");
    mud.send(hand, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.edit_character("Hand", |c| c.roles.clear());
    mud.send(hand, "tell rigs what work?")
        .assert_contains("battered work slip")
        .assert_excludes("You tell Rigston");
    let _ = mud.send(hidden, "quit");
    mud.disconnect(hidden);

    let stun = login(&mut mud, "stuntalk@example.com", "Stuntalk");
    mud.send(stun, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.edit_soul("Stuntalk", |soul| soul.stunned = true);
    mud.send(stun, "say what work?")
        .assert_contains("You cannot accept in your current condition.");
    mud.send(stun, "tell rigs what work?")
        .assert_contains("You cannot accept in your current condition.");
    mud.send(stun, "quests").assert_excludes("Active Quest");
}

#[test]
fn help_quests_opens_the_quests_guide() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "helpq@example.com", "Helpq");
    mud.send(s, "help quests")
        .assert_contains("Quests")
        .assert_contains("Rebuild the Southfield Foundry")
        .assert_contains("accept")
        .assert_contains("talk to rigs")
        .assert_contains("read work slip")
        .assert_contains("Savior of Royal Oak");
}

#[test]
fn work_slip_reads_live_progress_and_replaces_when_dropped() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "slip@example.com", "Slip");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    mud.send(s, "read battered work slip")
        .assert_contains("Battered Work Slip: Rebuild the Southfield Foundry")
        .assert_contains("[0/4]");
    s = stash(
        &mut mud,
        s,
        "slip@example.com",
        "Slip",
        &[("iron-plate", "iron plate", 1)],
    );
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "read work slip").assert_contains("[1/4]");
    mud.send(s, "drop slip")
        .assert_contains("battered work slip");
    mud.send(s, "inventory")
        .assert_excludes("battered work slip");
    mud.send(s, "ask rigs").assert_contains(
        "Foreman Rigs pulls a fresh work slip from his clipboard and hands it to you.",
    );
    mud.send(s, "inventory")
        .assert_contains("battered work slip");
    mud.send(s, "ask rigs").assert_excludes("fresh work slip");
    let slips = mud
        .saved_character("Slip")
        .inventory
        .iter()
        .filter(|i| i.name == "battered work slip")
        .count();
    assert_eq!(slips, 1);
}

fn dagger_note() -> StoredObject {
    StoredObject {
        condition: None,
        name: "dagger note".into(),
        description: vec!["Beware the Archwraith.".into()],
        keywords: vec![
            "note".into(),
            "paper".into(),
            "slip".into(),
            "dagger note".into(),
        ],
        room_description: "A small note lies here.".into(),
    }
}

#[test]
fn dagger_note_and_work_slip_read_independently() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "both@example.com", "Both");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character("Both", |c| c.inventory.push(dagger_note()));
    let s = relog(&mut mud, "both@example.com");
    mud.send(s, "read note")
        .assert_contains("Beware the Archwraith")
        .assert_excludes("Battered Work Slip");
    mud.send(s, "read dagger note")
        .assert_contains("Beware the Archwraith");
    mud.send(s, "read paper")
        .assert_contains("Beware the Archwraith")
        .assert_excludes("Battered Work Slip");
    mud.send(s, "read work slip")
        .assert_contains("Battered Work Slip: Rebuild the Southfield Foundry");
    mud.send(s, "read slip")
        .assert_contains("Battered Work Slip: Rebuild the Southfield Foundry")
        .assert_excludes("Beware the Archwraith");
}

#[test]
fn dropped_work_slip_can_be_read_then_replaced_without_floor_copy() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "floor@example.com", "Floor");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    mud.send(s, "drop slip")
        .assert_contains("battered work slip");
    mud.send(s, "look work slip")
        .assert_contains("grease-stained foundry work slip");
    mud.send(s, "read work slip")
        .assert_contains("grease-stained foundry work slip");
    mud.send(s, "ask rigs").assert_contains(
        "Foreman Rigs pulls a fresh work slip from his clipboard and hands it to you.",
    );
    mud.send(s, "inventory")
        .assert_contains("battered work slip");
    mud.send(s, "get slip").assert_excludes("You pick up");
    let slips = mud
        .saved_character("Floor")
        .inventory
        .iter()
        .filter(|i| i.name == "battered work slip")
        .count();
    assert_eq!(slips, 1);
}

#[test]
fn older_accepted_save_gets_slip_on_accept() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "old@example.com", "Older");
    let s = relog_edit(&mut mud, s, "old@example.com", "Older", |c| {
        c.game_state.insert(
            "foundry".into(),
            serde_json::json!({"tier": 0, "contracts_completed": 0, "quest_accepted": true}),
        );
        c.inventory.retain(|i| i.name != "battered work slip");
    });
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "inventory")
        .assert_excludes("battered work slip");
    mud.send(s, "accept").assert_contains(
        "Foreman Rigs pulls a fresh work slip from his clipboard and hands it to you.",
    );
    mud.send(s, "inventory")
        .assert_contains("battered work slip");
}

#[test]
fn second_player_hears_foreman_rigs_say() {
    let mut mud = Mud::with_savage_soul();
    let a = login(&mut mud, "heara@example.com", "Heara");
    let b = login(&mut mud, "hearb@example.com", "Hearb");
    mud.send(a, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(b, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    let _ = mud.recv(a);
    let _ = mud.recv(b);
    mud.send(a, "say what work?")
        .assert_contains("Foreman Rigs says");
    mud.recv(b)
        .assert_contains("Foreman Rigs says")
        .assert_contains("Good. Start by getting the Powered Bench back online");
}

#[test]
fn replacement_slip_leaves_another_players_floor_slip() {
    let mut mud = Mud::with_savage_soul();
    let a = login(&mut mud, "ownera@example.com", "Ownera");
    let b = login(&mut mud, "ownerb@example.com", "Ownerb");
    mud.send(a, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(b, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(a, "accept")
        .assert_contains("Foreman Rigs nods and hands you a battered work slip.");
    mud.send(a, "drop slip")
        .assert_contains("battered work slip");
    let b = relog_edit(&mut mud, b, "ownerb@example.com", "Ownerb", |c| {
        c.game_state.insert(
            "foundry".into(),
            serde_json::json!({"tier": 0, "contracts_completed": 0, "quest_accepted": true}),
        );
        c.inventory.retain(|i| i.name != "battered work slip");
    });
    mud.send(b, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(b, "inventory")
        .assert_excludes("battered work slip");
    mud.send(b, "ask rigs").assert_contains(
        "Foreman Rigs pulls a fresh work slip from his clipboard and hands it to you.",
    );
    mud.send(b, "inventory")
        .assert_contains("battered work slip");
    mud.send(a, "get slip")
        .assert_contains("You pick up")
        .assert_contains("battered work slip");
}

#[test]
fn equip_hold_and_pack_tools_from_wren() {
    let mut mud = Mud::with_savage_soul();
    let mut s = login(&mut mud, "equip@example.com", "Equipper");
    mud.send(s, "goto foundry-works:foundry-store")
        .assert_contains("Foundry Supply Crib");
    mud.send(s, "buy pickaxe").assert_contains("You buy");
    mud.send(s, "wield pickaxe")
        .assert_contains("You wield iron pickaxe");
    mud.send(s, "remove weapon")
        .assert_contains("Equipment removed");
    mud.send(s, "hold pickaxe")
        .assert_contains("You wield iron pickaxe");
    mud.send(s, "remove weapon")
        .assert_contains("Equipment removed");
    mud.send(s, "equip pickaxe")
        .assert_contains("You wield iron pickaxe");
    mud.send(s, "equip")
        .assert_contains("Wielding: iron pickaxe");
    mud.send(s, "eq").assert_contains("Wielding: iron pickaxe");
    s = stash(
        &mut mud,
        s,
        "equip@example.com",
        "Equipper",
        &[("scrapper-vest", "scrapper vest", 1)],
    );
    mud.send(s, "equip vest")
        .assert_contains("You wear scrapper vest");
    mud.send(s, "goto foundry-works:foundry-store")
        .assert_contains("Foundry Supply Crib");
    mud.send(s, "buy soldering iron").assert_contains("You buy");
    for cmd in [
        "wield soldering iron",
        "hold soldering iron",
        "equip soldering iron",
    ] {
        mud.send(s, cmd)
            .assert_contains("works automatically from your pack and does not need to be equipped.")
            .assert_excludes("equipment definition");
    }
    mud.send(s, "buy iron plate").assert_contains("You buy");
    mud.send(s, "equip iron plate")
        .assert_contains("You cannot equip iron plate.");
    let mismatch =
        "Use wield, hold, or equip for a weapon, wear or equip for armor, and wear, hold, or equip for a token.";
    mud.send(s, "hold vest")
        .assert_contains(mismatch)
        .assert_contains("wear")
        .assert_contains("equip");
    mud.send(s, "wear pickaxe").assert_contains(mismatch);
    mud.send(s, "createitem Phoenix Resurrection Token")
        .assert_contains("Created 1x Phoenix Resurrection Token");
    mud.send(s, "hold token")
        .assert_contains("You wear Phoenix Resurrection Token");
    mud.send(s, "remove token")
        .assert_contains("Equipment removed");
    mud.send(s, "equip token")
        .assert_contains("You wear Phoenix Resurrection Token");
    mud.edit_soul("Equipper", |soul| soul.size = 1);
    mud.send(s, "hold pickaxe")
        .assert_contains("iron pickaxe requires Size 2 or greater.");
    mud.send(s, "equip pickaxe")
        .assert_contains("iron pickaxe requires Size 2 or greater.");
    mud.edit_soul("Equipper", |soul| soul.size = 5);
    mud.set_tick_step(std::time::Duration::from_millis(100));
    fortify_duel(&mut mud, "Equipper", "scrap skitterer");
    start_combat(&mut mud, s);
    mud.send(s, "equip pickaxe")
        .assert_contains("Finish combat before changing your build or equipment.");
    mud.send(s, "hold pickaxe")
        .assert_contains("Finish combat before changing your build or equipment.");
    let _ = mud.send(s, "stop");
}

#[test]
fn milestones_status_uses_single_brace_color_codes() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "marks@example.com", "Marks");
    let out = mud.send(s, "milestones");
    out.assert_contains("{yHUB Milestone Console{x")
        .assert_contains("{bFoundry Concourse{x")
        .assert_excludes("{{y")
        .assert_excludes("{{b")
        .assert_excludes("{{x");
}
