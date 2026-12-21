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

fn mortal(mud: &mut Mud, email: &str, name: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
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
            decay: None::<ItemDecay>,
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

fn stash_iron_plate(mud: &mut Mud, s: Session, email: &str, name: &str) -> Session {
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character(name, |c| {
        c.inventory.push(catalog_item("iron-plate", "iron plate"));
    });
    relog(mud, email)
}

#[test]
fn help_power_cell_lists_sources_and_uses() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "cell@example.com", "Cell");
    mud.send(s, "help power cell")
        .assert_contains("live capacitor bank")
        .assert_contains("Capacitor Ruin")
        .assert_contains("soldering iron")
        .assert_contains("arc sentinel corpse")
        .assert_contains("arc welder");
}

#[test]
fn help_arc_welder_lists_craft_and_tool_use() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "welder@example.com", "Welder");
    mud.send(s, "help arc welder")
        .assert_contains("Craft (Tier 1)")
        .assert_contains("power cell")
        .assert_contains("pressing table")
        .assert_contains("soldering iron")
        .assert_contains("rusted hull pile")
        .assert_contains("live capacitor bank")
        .assert_contains("Used as a tool in:");
}

#[test]
fn help_soldering_iron_lists_shop_and_gather_use() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "iron@example.com", "Iron");
    mud.send(s, "help soldering iron")
        .assert_contains("Quartermaster Wren")
        .assert_contains("Foundry Supply Crib")
        .assert_contains("60 credits")
        .assert_contains("live capacitor bank");
}

#[test]
fn help_work_bench_lists_location_and_tool_use() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "bench@example.com", "Bench");
    mud.send(s, "help work bench")
        .assert_contains("Foundry Concourse")
        .assert_contains("Used as a tool in:");
}

#[test]
fn help_auto_extractor_rig_shows_passive_bonus() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "rig@example.com", "Rig");
    mud.send(s, "help auto-extractor rig")
        .assert_contains("Passive bonus");
}

#[test]
fn help_search_finds_crafting_items() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "search@example.com", "Search");
    mud.send(s, "help search capacitor")
        .assert_contains("power cell");
    mud.send(s, "help search arc welder")
        .assert_contains("arc welder");
}

#[test]
fn static_help_topics_still_win() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "static@example.com", "Static");
    mud.send(s, "help crafting")
        .assert_contains("Crafting and reductions");
    mud.send(s, "help foundry")
        .assert_contains("Southfield Foundry Works");
    mud.send(s, "help soulboy")
        .assert_contains("Soulboy personal hub");
}

#[test]
fn dropped_iron_plate_does_not_become_a_station() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "drop@example.com", "Drop");
    let s = stash_iron_plate(&mut mud, s, "drop@example.com", "Drop");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    let _ = mud.send(s, "drop iron plate");
    mud.send(s, "help iron plate")
        .assert_contains("iron plate")
        .assert_excludes("Located in:")
        .assert_excludes("East Southfield");
}

#[test]
fn ambiguous_crafting_keywords_ask_for_a_specific_topic() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "ambig@example.com", "Ambig");
    for query in ["help copper", "help hammer", "help knife"] {
        mud.send(s, query)
            .assert_contains("Choose a more specific topic:");
    }
}

#[test]
fn mortal_help_covers_items_static_topics_and_empty_search() {
    let mut mud = Mud::with_savage_soul();
    let s = mortal(&mut mud, "mortalhelp@example.com", "Mortalhelp");
    mud.send(s, "help power cell")
        .assert_contains("live capacitor bank")
        .assert_contains("Capacitor Ruin");
    mud.send(s, "help drink").assert_contains("Drinking water");
    mud.send(s, "help search")
        .assert_contains("Use: help search <words>");
}
