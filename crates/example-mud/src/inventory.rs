//! Stacked, categorized inventory for pack and inventory commands.
use bevy::prelude::*;
use grim::events::InfoMessage;
use grim::StoredObject;
use std::collections::{BTreeMap, BTreeSet};

const CATS: [&str; 8] = [
    "Key Items",
    "Weapons",
    "Armor",
    "Tools",
    "Consumables",
    "Corpses",
    "Crafting Materials",
    "Other",
];
const FOOD: &[&str] = &[
    "food",
    "food:meat",
    "drink",
    "water",
    "bottle",
    "canteen",
    "flask",
    "cup",
    "medkit",
    "bandage",
];

struct Ctx<'a> {
    gear: &'a [crate::savage_soul::Equipment],
    craft: Option<&'a crate::crafting::Catalog>,
    foundry: Option<&'a crate::foundry::Catalog>,
    weapon: &'a str,
    armor: &'a str,
    token: &'a str,
}

struct Sets {
    foundry_tools: BTreeSet<String>,
    craft_tools: BTreeSet<String>,
    craft: BTreeSet<String>,
    meals: BTreeSet<String>,
}

fn cat_color(cat: &str) -> &'static str {
    match cat {
        "Key Items" => "{M",
        "Weapons" => "{R",
        "Armor" => "{B",
        "Tools" => "{Y",
        "Consumables" => "{G",
        "Corpses" => "{r",
        "Crafting Materials" => "{C",
        _ => "{w",
    }
}

fn has_key(item: &StoredObject, key: &str) -> bool {
    item.keywords.iter().any(|k| k.eq_ignore_ascii_case(key))
}

fn gear_kind(ctx: &Ctx, item: &StoredObject, kind: &str) -> bool {
    ctx.gear
        .iter()
        .any(|g| g.kind == kind && g.name.eq_ignore_ascii_case(&item.name))
}

fn craft_ids(ctx: &Ctx) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    if let Some(c) = ctx.craft {
        ids.extend(c.items.keys().cloned());
        for r in c.recipes.iter().chain(c.reductions.iter()) {
            ids.extend(r.ingredients.keys().cloned());
            ids.extend(r.products.keys().cloned());
        }
    }
    if let Some(f) = ctx.foundry {
        for n in f.nodes.values() {
            ids.insert(n.item.clone());
            if let Some(b) = &n.bonus_item {
                ids.insert(b.clone());
            }
        }
    }
    ids
}

fn craft_tool_ids(ctx: &Ctx) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    if let Some(c) = ctx.craft {
        for r in c.recipes.iter().chain(c.reductions.iter()) {
            ids.extend(r.tools.iter().cloned());
        }
    }
    ids
}

fn foundry_tool_ids(ctx: &Ctx) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    if let Some(f) = ctx.foundry {
        ids.insert(f.passive_bonus_tool.clone());
        for n in f.nodes.values() {
            ids.extend(n.required_tools.iter().cloned());
            ids.extend(n.tool_bonuses.iter().map(|b| b.tool.clone()));
        }
    }
    ids
}

fn matches_ids(ctx: &Ctx, item: &StoredObject, ids: &BTreeSet<String>) -> bool {
    let Some(catalog) = ctx.craft else {
        return item
            .keywords
            .iter()
            .any(|k| k.strip_prefix("craft:").is_some_and(|id| ids.contains(id)));
    };
    ids.iter()
        .any(|id| crate::crafting::matches_item(catalog, item, id))
}

fn is_weapon(ctx: &Ctx, item: &StoredObject) -> bool {
    gear_kind(ctx, item, "weapon")
        || (!ctx.weapon.is_empty() && item.name.eq_ignore_ascii_case(ctx.weapon))
        || has_key(item, "weapon")
}

fn is_armor(ctx: &Ctx, item: &StoredObject) -> bool {
    gear_kind(ctx, item, "armor")
        || (!ctx.armor.is_empty() && item.name.eq_ignore_ascii_case(ctx.armor))
        || has_key(item, "armor")
}

fn is_foundry_tool(ctx: &Ctx, item: &StoredObject, sets: &Sets) -> bool {
    matches_ids(ctx, item, &sets.foundry_tools)
}

fn is_craft_tool(ctx: &Ctx, item: &StoredObject, sets: &Sets) -> bool {
    matches_ids(ctx, item, &sets.craft_tools)
}

fn is_tool(ctx: &Ctx, item: &StoredObject, sets: &Sets) -> bool {
    is_foundry_tool(ctx, item, sets) || is_craft_tool(ctx, item, sets)
}

fn is_key(ctx: &Ctx, item: &StoredObject, sets: &Sets) -> bool {
    if item.name.eq_ignore_ascii_case("soulboy")
        || item.name.eq_ignore_ascii_case("battered work slip")
        || item.name.eq_ignore_ascii_case("dagger note")
        || has_key(item, "foundry:work_slip")
        || item
            .keywords
            .iter()
            .any(|k| k.starts_with("foundry:work_slip"))
    {
        return true;
    }
    if gear_kind(ctx, item, "token") {
        return true;
    }
    (has_key(item, "key") || has_key(item, "ROGateKey"))
        && !is_weapon(ctx, item)
        && !is_armor(ctx, item)
        && !is_tool(ctx, item, sets)
}

fn category(ctx: &Ctx, item: &StoredObject, sets: &Sets) -> &'static str {
    if is_key(ctx, item, sets) {
        return "Key Items";
    }
    if is_foundry_tool(ctx, item, sets) {
        return "Tools";
    }
    if is_weapon(ctx, item) {
        return "Weapons";
    }
    if is_armor(ctx, item) {
        return "Armor";
    }
    if is_craft_tool(ctx, item, sets) {
        return "Tools";
    }
    if matches_ids(ctx, item, &sets.meals) || FOOD.iter().any(|k| has_key(item, k)) {
        return "Consumables";
    }
    let lower = item.name.to_ascii_lowercase();
    if has_key(item, "corpse")
        || lower.starts_with("corpse of ")
        || lower.starts_with("remains of ")
    {
        return "Corpses";
    }
    if matches_ids(ctx, item, &sets.craft) {
        return "Crafting Materials";
    }
    "Other"
}

fn format_pack(items: &[StoredObject], ctx: &Ctx) -> String {
    if items.is_empty() {
        return "You are carrying nothing.".into();
    }
    let sets = Sets {
        foundry_tools: foundry_tool_ids(ctx),
        craft_tools: craft_tool_ids(ctx),
        craft: craft_ids(ctx),
        meals: ctx
            .craft
            .map(|c| c.meals.keys().cloned().collect())
            .unwrap_or_default(),
    };
    let mut wielded = false;
    let mut worn = false;
    let mut tokened = false;
    let mut buckets: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    for item in items {
        let mut label = item.name.clone();
        let wielded_this =
            !wielded && !ctx.weapon.is_empty() && item.name.eq_ignore_ascii_case(ctx.weapon);
        let worn_this = !worn && !ctx.armor.is_empty() && item.name.eq_ignore_ascii_case(ctx.armor);
        let token_this =
            !tokened && !ctx.token.is_empty() && item.name.eq_ignore_ascii_case(ctx.token);
        if wielded_this {
            label = format!("{} {{G(wielded){{x", item.name);
            wielded = true;
        } else if worn_this {
            label = format!("{} {{G(worn){{x", item.name);
            worn = true;
        } else if token_this {
            label = format!("{} {{G(worn){{x", item.name);
            tokened = true;
        }
        let cat = if is_key(ctx, item, &sets) {
            "Key Items"
        } else if wielded_this {
            "Weapons"
        } else if worn_this {
            "Armor"
        } else {
            category(ctx, item, &sets)
        };
        *buckets.entry(cat).or_default().entry(label).or_default() += 1;
    }
    let mut lines = vec!["{MYou are carrying:{x".into()];
    for cat in CATS {
        let Some(rows) = buckets.get(cat) else {
            continue;
        };
        lines.push(format!("  {}{cat}:{{x", cat_color(cat)));
        for (label, count) in rows {
            if *count == 1 {
                lines.push(format!("    {label}"));
            } else {
                lines.push(format!("    {label} {{Wx{count}{{x"));
            }
        }
    }
    let total = items.len();
    lines.push(if total == 1 {
        "{MTotal:{x {W1{x item".into()
    } else {
        format!("{{MTotal:{{x {{W{total}{{x items")
    });
    lines.join("\n")
}

pub(crate) fn show(world: &mut World, actor: Entity) {
    let pack = crate::shop::held(world, actor);
    let items: Vec<_> = pack.into_iter().map(|(_, o)| o).collect();
    let gear = world
        .get_resource::<crate::savage_soul::EquipmentCatalog>()
        .map(|c| c.0.clone())
        .unwrap_or_default();
    let craft = crate::crafting::load(world).ok();
    let foundry = crate::foundry::load(world).ok();
    let soul = world
        .get::<crate::savage_rules::SoulData>(actor)
        .cloned()
        .unwrap_or_default();
    let text = format_pack(
        &items,
        &Ctx {
            gear: &gear,
            craft: craft.as_ref(),
            foundry: foundry.as_ref(),
            weapon: &soul.weapon,
            armor: &soul.armor,
            token: &soul.token,
        },
    );
    world.write_message(InfoMessage {
        target: actor,
        text,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(name: &str, keys: &[&str]) -> StoredObject {
        StoredObject {
            condition: None,
            name: name.into(),
            description: Vec::new(),
            keywords: keys.iter().map(|k| (*k).to_string()).collect(),
            room_description: String::new(),
        }
    }

    fn ctx<'a>(weapon: &'a str, armor: &'a str) -> Ctx<'a> {
        Ctx {
            gear: &[],
            craft: None,
            foundry: None,
            weapon,
            armor,
            token: "",
        }
    }

    #[test]
    fn empty_pack_says_carrying_nothing() {
        assert_eq!(format_pack(&[], &ctx("", "")), "You are carrying nothing.");
    }

    #[test]
    fn stacks_identical_rows() {
        let items = vec![
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("power cell", &["craft:power-cell"]),
            obj("power cell", &["craft:power-cell"]),
        ];
        let text = format_pack(&items, &ctx("", ""));
        assert!(text.contains("{MYou are carrying:{x"));
        assert!(text.contains("scrap iron {Wx7{x"));
        assert!(text.contains("power cell {Wx2{x"));
        assert!(text.contains("{MTotal:{x {W9{x items"));
    }

    #[test]
    fn covers_all_categories() {
        let items = vec![
            obj("Soulboy", &[]),
            obj("Combat Knife", &["weapon"]),
            obj("Light Armor", &["armor"]),
            obj("arc welder", &["craft:arc-welder"]),
            obj("rat meat", &["food:meat"]),
            obj("rat corpse", &["corpse"]),
            obj("scrap iron", &["craft:scrap-iron"]),
            obj("brass lantern", &[]),
        ];
        let mut c = ctx("", "");
        let gear = [
            crate::savage_soul::Equipment {
                name: "Combat Knife".into(),
                keywords: vec!["weapon".into()],
                price: 0,
                sell_price: 0,
                weight_kg: 0.0,
                kind: "weapon".into(),
                damage_modifier: 0,
                attack_bonus: 0,
                sharp: false,
                armor_bonus: 0,
                sharp_armor_bonus: 0,
                armor_coverage: 0,
                min_size: 0,
            },
            crate::savage_soul::Equipment {
                name: "Light Armor".into(),
                keywords: vec!["armor".into()],
                price: 0,
                sell_price: 0,
                weight_kg: 0.0,
                kind: "armor".into(),
                damage_modifier: 0,
                attack_bonus: 0,
                sharp: false,
                armor_bonus: 0,
                sharp_armor_bonus: 0,
                armor_coverage: 0,
                min_size: 0,
            },
        ];
        c.gear = &gear;
        let mut world = World::new();
        world.insert_resource(crate::seed::AreaBlueprintDir(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/areas"),
        ));
        let craft = crate::crafting::load(&world).unwrap();
        let foundry = crate::foundry::load(&world).unwrap();
        c.craft = Some(&craft);
        c.foundry = Some(&foundry);
        let text = format_pack(&items, &c);
        assert!(text.contains("{MYou are carrying:{x"), "{text}");
        assert!(text.contains("{YTools:{x"), "{text}");
        assert!(text.contains("{CCrafting Materials:{x"), "{text}");
        for cat in CATS {
            assert!(text.contains(&format!("{cat}:")), "{text}");
        }
    }

    #[test]
    fn marks_first_wielded_and_worn_duplicates() {
        let items = vec![
            obj("Combat Knife", &["weapon"]),
            obj("Combat Knife", &["weapon"]),
            obj("Light Armor", &["armor"]),
            obj("Light Armor", &["armor"]),
        ];
        let text = format_pack(&items, &ctx("Combat Knife", "Light Armor"));
        assert!(text.contains("Combat Knife {G(wielded){x"));
        assert!(text.contains("Combat Knife"));
        assert!(text.contains("Light Armor {G(worn){x"));
        assert!(!text.contains("Combat Knife {G(wielded){x {W"));
        assert!(!text.contains("Light Armor {G(worn){x {W"));
    }
}
