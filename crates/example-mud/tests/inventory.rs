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

fn named_item(name: &str, keys: &[&str]) -> StoredObject {
    StoredObject {
        condition: Some(ItemCondition {
            quality: 100,
            decay: None::<ItemDecay>,
        }),
        name: name.into(),
        description: vec![format!("A {name}.")],
        keywords: keys.iter().map(|k| (*k).to_string()).collect(),
        room_description: format!("A {name} is here."),
    }
}

fn stash(mud: &mut Mud, s: Session, email: &str, name: &str, items: Vec<StoredObject>) -> Session {
    let _ = mud.send(s, "quit");
    mud.disconnect(s);
    mud.edit_saved_character(name, |c| c.inventory.extend(items));
    relog(mud, email)
}

fn with_soulboy(mud: &mut Mud, email: &str, name: &str) -> Session {
    let s = login(mud, email, name);
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    s
}

fn section<'a>(text: &'a str, cat: &str) -> &'a str {
    let start = text
        .find(&format!("{cat}:"))
        .unwrap_or_else(|| panic!("missing {cat} in:\n{text}"));
    let rest = &text[start..];
    let end = [
        "Key Items:",
        "Weapons:",
        "Armor:",
        "Tools:",
        "Consumables:",
        "Corpses:",
        "Crafting Materials:",
        "Other:",
        "Total:",
    ]
    .iter()
    .filter(|h| **h != format!("{cat}:"))
    .filter_map(|h| rest[1..].find(h).map(|i| i + 1))
    .min()
    .unwrap_or(rest.len());
    &rest[..end]
}

fn assert_in(text: &str, cat: &str, needle: &str) {
    let body = section(text, cat);
    assert!(
        body.contains(needle),
        "expected {needle:?} in {cat}, got:\n{body}"
    );
}

fn assert_not_in(text: &str, cat: &str, needle: &str) {
    if !text.contains(&format!("{cat}:")) {
        return;
    }
    let body = section(text, cat);
    assert!(
        !body.contains(needle),
        "did not expect {needle:?} in {cat}, got:\n{body}"
    );
}

#[test]
fn empty_pack_says_carrying_nothing() {
    let mut mud = Mud::with_savage_soul();
    let s = login(&mut mud, "empty@example.com", "Empty");
    mud.send(s, "inventory")
        .assert_contains("You are carrying nothing.");
}

#[test]
fn inventory_stacks_and_categorizes_carried_items() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "pack@example.com", "Packer");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "accept").assert_contains("battered work slip");
    let mut items = Vec::new();
    for _ in 0..7 {
        items.push(catalog_item("scrap-iron", "scrap iron"));
    }
    for _ in 0..3 {
        items.push(catalog_item("rough-timber", "rough timber"));
    }
    for _ in 0..2 {
        items.push(catalog_item("power-cell", "power cell"));
        items.push(catalog_item("copper-coil", "copper coil"));
        items.push(catalog_item("reinforced-frame", "reinforced frame"));
    }
    items.extend([
        catalog_item("arc-welder", "arc welder"),
        catalog_item("salvage-prybar", "salvage prybar"),
        catalog_item("scrap-hatchet", "scrap hatchet"),
        catalog_item("iron-pickaxe", "iron pickaxe"),
        catalog_item("soldering-iron", "soldering iron"),
        catalog_item("rat-meat", "chunk of raw rat meat"),
        catalog_item("coal-chunk", "coal chunk"),
        catalog_item("circuit-board", "circuit board"),
        catalog_item("iron-ingot", "iron ingot"),
        named_item("Combat Knife", &["knife", "combat knife", "weapon"]),
        named_item("Light Armor", &["armor", "light armor"]),
        named_item("rat corpse", &["corpse", "rat corpse"]),
    ]);
    let s = stash(&mut mud, s, "pack@example.com", "Packer", items);
    mud.edit_character("Packer", |c| {
        let soul = c.game_state.get_mut("savage_soul").unwrap();
        soul["weapon"] = serde_json::json!("Combat Knife");
        soul["armor"] = serde_json::json!("Light Armor");
    });
    let s = {
        let _ = mud.send(s, "quit");
        mud.disconnect(s);
        relog(&mut mud, "pack@example.com")
    };
    let out = mud.send(s, "inventory");
    let text = out.text();
    out.assert_contains("{MYou are carrying:{x")
        .assert_contains("You are carrying:")
        .assert_contains("{YTools:{x")
        .assert_contains("{CCrafting Materials:{x")
        .assert_contains("{MTotal:{x");
    assert_in(text, "Key Items", "Soulboy");
    assert_in(text, "Key Items", "battered work slip");
    assert_in(text, "Tools", "arc welder");
    assert_in(text, "Tools", "salvage prybar");
    assert_in(text, "Tools", "scrap hatchet");
    assert_in(text, "Tools", "iron pickaxe");
    assert_in(text, "Tools", "soldering iron");
    assert_not_in(text, "Weapons", "scrap hatchet");
    assert_not_in(text, "Weapons", "iron pickaxe");
    for needle in [
        "scrap iron {Wx7{x",
        "rough timber {Wx3{x",
        "power cell {Wx2{x",
        "copper coil {Wx2{x",
        "coal chunk",
        "circuit board",
        "iron ingot",
        "reinforced frame {Wx2{x",
    ] {
        assert_in(text, "Crafting Materials", needle);
        assert_not_in(text, "Weapons", needle);
    }
    assert_in(text, "Weapons", "Combat Knife {G(wielded){x");
    assert_in(text, "Armor", "Light Armor {G(worn){x");
}

#[test]
fn wielded_foundry_tool_lists_under_weapons() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "prybar@example.com", "Prybar");
    let s = stash(
        &mut mud,
        s,
        "prybar@example.com",
        "Prybar",
        vec![catalog_item("salvage-prybar", "salvage prybar")],
    );
    mud.edit_character("Prybar", |c| {
        let soul = c.game_state.get_mut("savage_soul").unwrap();
        soul["weapon"] = serde_json::json!("salvage prybar");
    });
    let s = {
        let _ = mud.send(s, "quit");
        mud.disconnect(s);
        relog(&mut mud, "prybar@example.com")
    };
    let text = mud.send(s, "inventory").text().to_string();
    assert_in(&text, "Weapons", "salvage prybar {G(wielded){x");
    assert_not_in(&text, "Tools", "salvage prybar");
}

#[test]
fn inventory_aliases_and_soulboy_pack_match() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "aliasinv@example.com", "Aliasinv");
    let expected = mud.send(s, "inventory").text().to_string();
    for cmd in ["i", "inv", "inventory", "soulboy pack", "sb pack"] {
        assert_eq!(mud.send(s, cmd).text(), expected, "{cmd}");
    }
}
