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

#[test]
fn foundry_walks_west_from_southfield() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "walker@example.com", "Walker");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.send(s, "west").assert_contains("Foundry Gate");
    mud.send(s, "read board")
        .assert_contains("gather")
        .assert_contains("Craft")
        .assert_contains("Reduce")
        .assert_contains("workshop")
        .assert_contains("Deliver");
    mud.send(s, "west").assert_contains("Foundry Concourse");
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
        .assert_contains("You gather 1 scrap iron");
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
        .assert_contains("You gather 2 scrap iron");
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
        .assert_contains("You gather 3 scrap iron");
    assert_eq!(count(&mud, "Gather", "scrap-iron"), 6);
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.reboot();
    let s = relog(&mut mud, "gather@example.com");
    assert_eq!(count(&mud, "Gather", "scrap-iron"), 6);
    mud.send(s, "inventory").assert_contains("scrap iron");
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
    deliver_here(&mut mud, s, "Milestone complete: Powered Bench");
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
    deliver_here(&mut mud, s, "Milestone complete: Automated Assembly");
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
    deliver_here(&mut mud, s, "Milestone complete: Heavy Fabrication");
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
    start_combat(&mut mud, s);
    mud.send(s, "gather hull")
        .assert_contains("Finish combat before you gather.");
    let _ = mud.send(s, "stop");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "defend none").assert_contains("Defense");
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
