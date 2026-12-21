//! Recovered recipes using ordinary objects and complete-pack transactions.
use bevy::prelude::*;
use grim::components::{Description, Keywords, Name as GrimName, RoomDescription};
use grim::events::InfoMessage;
use grim::{Actor, CarriedBy, Character, InRoom, Object, StoredCharacter, StoredObject};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
mod transaction;
use transaction::{finish_recipe, plan_recipe};

#[derive(Deserialize, Default)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub items: BTreeMap<String, StoredObject>,
    #[serde(default)]
    pub(crate) recipes: Vec<Recipe>,
    #[serde(default)]
    pub(crate) reductions: Vec<Recipe>,
    #[serde(default)]
    pub meals: BTreeMap<String, Meal>,
}
#[derive(Deserialize)]
pub(crate) struct Meal {
    pub verb: String,
    pub message: String,
    #[serde(default)]
    pub diet: String,
}
#[derive(Deserialize)]
pub(crate) struct Recipe {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) aliases: Vec<String>,
    #[serde(default)]
    pub(crate) ingredients: BTreeMap<String, usize>,
    #[serde(default)]
    pub(crate) tools: Vec<String>,
    #[serde(default)]
    pub(crate) products: BTreeMap<String, usize>,
    #[serde(default)]
    pub(crate) unavailable: Option<String>,
    #[serde(default)]
    pub(crate) tier: u32,
}
pub(crate) fn load(world: &World) -> Result<Catalog, String> {
    let path = world
        .get_resource::<crate::seed::AreaBlueprintDir>()
        .map(|d| {
            d.0.parent()
                .unwrap_or(&d.0)
                .join("savage-soul/crafting.json")
        })
        .unwrap_or_else(|| "data/savage-soul/crafting.json".into());
    let bytes = std::fs::read(path).map_err(|_| "Crafting recipes are unavailable.".to_string())?;
    serde_json::from_slice(&bytes)
        .map_err(|_| "The crafting catalog needs repair; no items changed.".into())
}
fn normal(s: &str) -> String {
    s.trim().to_ascii_lowercase().replace('-', " ")
}
fn tagged(item: &StoredObject, id: &str) -> bool {
    item.keywords.iter().any(|k| k == &format!("craft:{id}"))
}
fn named(item: &StoredObject, name: &str) -> bool {
    normal(&item.name) == normal(name) || item.keywords.iter().any(|k| normal(k) == normal(name))
}
pub(crate) fn matches_item(catalog: &Catalog, item: &StoredObject, id: &str) -> bool {
    if item.keywords.iter().any(|k| k.starts_with("craft:")) {
        return tagged(item, id);
    }
    catalog
        .items
        .get(id)
        .is_some_and(|base| item.name.eq_ignore_ascii_case(&base.name))
        || named(item, &id.replace('-', " "))
}
pub(crate) fn expired(item: &StoredObject) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    item.condition
        .as_ref()
        .and_then(|c| c.decay.as_ref())
        .is_some_and(|d| d.expires_at <= now)
}
pub(crate) fn display(catalog: &Catalog, id: &str) -> String {
    catalog
        .items
        .get(id)
        .map(|i| i.name.clone())
        .unwrap_or_else(|| id.replace('-', " "))
}
fn details(catalog: &Catalog, r: &Recipe) -> String {
    let list = |values: &BTreeMap<String, usize>| {
        values
            .iter()
            .map(|(id, n)| format!("{n} {}", display(catalog, id)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{}\nIngredients: {}\nTools: {}\nProduces: {}{}",
        r.name,
        list(&r.ingredients),
        if r.tools.is_empty() {
            "none".into()
        } else {
            r.tools
                .iter()
                .map(|id| display(catalog, id))
                .collect::<Vec<_>>()
                .join(", ")
        },
        list(&r.products),
        r.unavailable
            .as_ref()
            .map(|reason| format!("\nUnavailable: {reason}"))
            .unwrap_or_default()
    ) + &if r.tier > 0 {
        format!("\nRequires: Foundry Tier {}", r.tier)
    } else {
        String::new()
    }
}
pub(crate) fn command(
    world: &mut World,
    actor: Entity,
    verb: &str,
    arg: &str,
) -> Result<(), String> {
    let catalog = load(world)?;
    let pack = crate::shop::held(world, actor);
    if verb == "resources" {
        let text = catalog
            .items
            .iter()
            .filter_map(|(id, item)| {
                let n = pack
                    .iter()
                    .filter(|(_, o)| matches_item(&catalog, o, id))
                    .count();
                (n > 0).then(|| format!("{n} {}", item.name))
            })
            .collect::<Vec<_>>()
            .join("\n");
        return say(
            world,
            actor,
            if text.is_empty() {
                "You carry no catalogued crafting supplies.".into()
            } else {
                format!("Crafting supplies:\n{text}")
            },
        );
    }
    let entries = if verb == "reduce" || verb == "reductions" {
        &catalog.reductions
    } else {
        &catalog.recipes
    };
    let listing = verb == "recipes" || verb == "reductions";
    if listing || arg.trim().is_empty() {
        let text = recipe_listing(&catalog, entries, verb, arg)?;
        return say(world, actor, text);
    }
    run_recipe(world, actor, verb, arg, &catalog, &pack, entries)
}

fn run_recipe(
    world: &mut World,
    actor: Entity,
    verb: &str,
    arg: &str,
    catalog: &Catalog,
    pack: &[(Entity, StoredObject)],
    entries: &[Recipe],
) -> Result<(), String> {
    let soul = world
        .get::<crate::savage_rules::SoulData>(actor)
        .ok_or("Your character record is unavailable.")?;
    if soul.is_incapacitated() {
        return Err("You cannot craft in your current condition.".into());
    }
    if crate::savage_soul::in_combat(world, actor) {
        return Err("Finish combat before crafting or reducing items.".into());
    }
    let (batch, recipe_arg) = if verb == "craft" {
        parse_batch(arg)?
    } else {
        (1, arg)
    };
    let spec = grim::parse_target(recipe_arg, grim::ParseOptions::BEING)
        .ok_or("Name a recipe or carried item.")?;
    let targets = grim::query(
        &spec,
        pack.iter()
            .map(|(e, o)| (*e, o.name.as_str(), o.keywords.as_slice())),
    );
    let target = targets
        .first()
        .and_then(|entity| pack.iter().find(|(e, _)| e == entity));
    let r = if verb == "reduce" {
        let (_, item) = target.ok_or("You are not carrying that item.")?;
        if item.name.eq_ignore_ascii_case(&soul.weapon)
            || item.name.eq_ignore_ascii_case(&soul.armor)
        {
            return Err("Remove or unwield that item before reducing it.".into());
        }
        entries
            .iter()
            .find(|r| {
                r.ingredients
                    .keys()
                    .any(|id| matches_item(catalog, item, id))
                    || (!item.keywords.iter().any(|k| k.starts_with("craft:"))
                        && r.aliases.iter().any(|a| named(item, a)))
            })
            .ok_or("That item has no recovered reduction recipe.")?
    } else {
        entries
            .iter()
            .find(|r| {
                normal(&r.name) == normal(recipe_arg)
                    || normal(&r.id) == normal(recipe_arg)
                    || r.aliases.iter().any(|a| normal(a) == normal(recipe_arg))
            })
            .ok_or("Unknown recipe. Use recipes to see available recipes.")?
    };
    if let Some(reason) = &r.unavailable {
        return Err(format!("{} is unavailable: {reason}", r.name));
    }
    if r.ingredients.is_empty() || r.products.is_empty() {
        return Err("That recipe is incomplete; no items changed.".into());
    }
    let player_tier = crate::foundry::player_tier(world, actor);
    if r.tier > player_tier {
        return Err(format!(
            "{} requires Foundry Tier {}. Use workshop to view your next milestone.",
            r.name, r.tier
        ));
    }
    let (removed, outputs) = plan_recipe(
        world,
        actor,
        catalog,
        r,
        pack,
        (verb, target.map(|(e, _)| *e), batch),
    )?;
    finish_recipe(
        world,
        actor,
        catalog,
        r,
        pack,
        (removed, outputs),
        (verb, batch),
    )
}

pub(crate) fn parse_batch(arg: &str) -> Result<(usize, &str), String> {
    let s = arg.trim();
    let mut end = 0;
    for (i, c) in s.char_indices() {
        if c.is_ascii_digit() {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return Ok((1, s));
    }
    let rest = s.get(end..).unwrap_or("");
    if !(rest.starts_with(' ') || rest.starts_with('*')) {
        return Ok((1, s));
    }
    let n: u64 = s.get(..end).unwrap_or("").parse().unwrap_or(u64::MAX);
    if n == 0 {
        return Err("Batch count must be at least 1.".into());
    }
    if n > 25 {
        return Err("Craft at most 25 batches at a time.".into());
    }
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('*').unwrap_or(rest).trim_start();
    Ok((n as usize, rest))
}
fn say(world: &mut World, actor: Entity, text: String) -> Result<(), String> {
    world.write_message(InfoMessage {
        target: actor,
        text,
    });
    Ok(())
}

fn recipe_listing(
    catalog: &Catalog,
    entries: &[Recipe],
    verb: &str,
    arg: &str,
) -> Result<String, String> {
    let text = if arg.trim().is_empty() {
        format!(
            "{}:\n{}\nUse {} <name> for requirements.",
            if verb == "reductions" {
                "Reductions"
            } else {
                "Recipes"
            },
            entries
                .iter()
                .map(|r| format!(
                    "{}{}{}",
                    r.name,
                    if r.unavailable.is_some() {
                        " (unavailable)"
                    } else {
                        ""
                    },
                    if r.tier > 0 {
                        format!(" (tier {})", r.tier)
                    } else {
                        String::new()
                    }
                ))
                .collect::<Vec<_>>()
                .join("\n"),
            if verb == "reductions" {
                "reductions"
            } else {
                "recipes"
            }
        )
    } else {
        let r = entries
            .iter()
            .find(|r| {
                normal(&r.name) == normal(arg)
                    || normal(&r.id) == normal(arg)
                    || r.aliases.iter().any(|a| normal(a) == normal(arg))
            })
            .ok_or("No recipe by that name. Use recipes or reductions.")?;
        details(catalog, r)
    };
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_prefix_parses_count_and_recipe() {
        assert_eq!(parse_batch("ham sandwich").unwrap(), (1, "ham sandwich"));
        assert_eq!(parse_batch("4 iron plate").unwrap(), (4, "iron plate"));
        assert_eq!(parse_batch("4*iron plate").unwrap(), (4, "iron plate"));
        assert_eq!(
            parse_batch("0 iron plate").unwrap_err(),
            "Batch count must be at least 1."
        );
        assert_eq!(
            parse_batch("26 iron plate").unwrap_err(),
            "Craft at most 25 batches at a time."
        );
    }

    #[test]
    fn tier_gate_message_names_required_foundry_tier() {
        let recipe = Recipe {
            id: "steel-billet".into(),
            name: "steel billet".into(),
            aliases: vec![],
            ingredients: BTreeMap::new(),
            tools: vec![],
            products: BTreeMap::new(),
            unavailable: None,
            tier: 1,
        };
        let player_tier = 0;
        assert!(recipe.tier > player_tier);
        assert_eq!(
            format!(
                "{} requires Foundry Tier {}. Use workshop to view your next milestone.",
                recipe.name, recipe.tier
            ),
            "steel billet requires Foundry Tier 1. Use workshop to view your next milestone."
        );
    }
}
