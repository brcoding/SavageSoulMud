//! Grouped, colorized recipe and reduction listings.
use super::{display, normal, Catalog, Recipe};
use std::collections::BTreeMap;

fn row(r: &Recipe) -> String {
    if r.unavailable.is_some() {
        format!("    {} {{r(unavailable){{x", r.name)
    } else {
        format!("    {}", r.name)
    }
}

fn badge(player_tier: u32, tier: u32) -> &'static str {
    if player_tier >= tier {
        " {G[unlocked]{x"
    } else {
        " {r[locked]{x"
    }
}

fn tier_color(tier: u32) -> &'static str {
    match tier {
        0 => "{Y",
        1 => "{C",
        2 => "{B",
        3 => "{M",
        _ => "{w",
    }
}

fn push_section(lines: &mut Vec<String>, header: String, mut names: Vec<String>) {
    if names.is_empty() {
        return;
    }
    names.sort();
    lines.push(String::new());
    lines.push(header);
    lines.extend(names);
}

fn recipe_groups(entries: &[Recipe], player_tier: u32) -> Vec<String> {
    let mut general = Vec::new();
    let mut by_tier: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut max_tier = 3;
    for r in entries {
        if r.source != "foundry" && r.tier == 0 {
            general.push(row(r));
        } else {
            max_tier = max_tier.max(r.tier);
            by_tier.entry(r.tier).or_default().push(row(r));
        }
    }
    let mut lines = vec!["{MRecipes:{x".into()];
    push_section(&mut lines, "  {GGeneral and Metalshop:{x".into(), general);
    for tier in 0..=max_tier {
        let header = if tier == 0 {
            format!("  {}Foundry Tier {tier}:{{x", tier_color(tier))
        } else {
            format!(
                "  {}Foundry Tier {tier}:{{x{}",
                tier_color(tier),
                badge(player_tier, tier)
            )
        };
        push_section(
            &mut lines,
            header,
            by_tier.remove(&tier).unwrap_or_default(),
        );
    }
    lines
}

fn reduction_groups(catalog: &Catalog, entries: &[Recipe]) -> Vec<String> {
    let mut salvage = Vec::new();
    let mut butchery = Vec::new();
    let mut dismantling = Vec::new();
    for r in entries {
        if r.source == "foundry" {
            salvage.push(row(r));
        } else if r.products.keys().any(|id| catalog.meals.contains_key(id)) {
            butchery.push(row(r));
        } else {
            dismantling.push(row(r));
        }
    }
    let mut lines = vec!["{MReductions:{x".into()];
    push_section(&mut lines, "  {YFoundry Salvage:{x".into(), salvage);
    push_section(&mut lines, "  {GButchery:{x".into(), butchery);
    push_section(&mut lines, "  {CDismantling:{x".into(), dismantling);
    lines
}

fn details(catalog: &Catalog, r: &Recipe) -> String {
    let list = |values: &BTreeMap<String, usize>| {
        values
            .iter()
            .map(|(id, n)| format!("{n} {}", display(catalog, id)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let tools = if r.tools.is_empty() {
        "none".into()
    } else {
        r.tools
            .iter()
            .map(|id| display(catalog, id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut lines = vec![
        format!("{{M{}{{x", r.name),
        format!("{{YIngredients:{{x {}", list(&r.ingredients)),
        format!("{{CTools: {tools}{{x"),
        format!("{{GProduces:{{x {}", list(&r.products)),
    ];
    if let Some(reason) = &r.unavailable {
        lines.push(format!("{{rUnavailable:{{x {reason}"));
    }
    if r.tier > 0 {
        lines.push(format!("{{MRequires:{{x Foundry Tier {}", r.tier));
    }
    lines.join("\n")
}

pub(crate) fn recipe_listing(
    catalog: &Catalog,
    entries: &[Recipe],
    verb: &str,
    arg: &str,
    player_tier: u32,
) -> Result<String, String> {
    if arg.trim().is_empty() {
        let reductions = matches!(verb, "reduce" | "reductions");
        let mut lines = if reductions {
            reduction_groups(catalog, entries)
        } else {
            recipe_groups(entries, player_tier)
        };
        let cmd = if reductions { "reductions" } else { "recipes" };
        lines.push(format!(
            "\nUse {{W{cmd} <name>{{x for requirements, or {{Whelp <item>{{x for full item info."
        ));
        Ok(lines.join("\n"))
    } else {
        let r = entries
            .iter()
            .find(|r| {
                normal(&r.name) == normal(arg)
                    || normal(&r.id) == normal(arg)
                    || r.aliases.iter().any(|a| normal(a) == normal(arg))
            })
            .ok_or("No recipe by that name. Use recipes or reductions.")?;
        Ok(details(catalog, r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::*;

    fn catalog() -> Catalog {
        let mut world = World::new();
        world.insert_resource(crate::seed::AreaBlueprintDir(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/areas"),
        ));
        crate::crafting::load(&world).unwrap()
    }

    fn section<'a>(text: &'a str, header: &str) -> &'a str {
        let start = text
            .find(header)
            .unwrap_or_else(|| panic!("missing {header} in:\n{text}"));
        let rest = &text[start..];
        let end = [
            "General and Metalshop:",
            "Foundry Tier 0:",
            "Foundry Tier 1:",
            "Foundry Tier 2:",
            "Foundry Tier 3:",
            "Foundry Salvage:",
            "Butchery:",
            "Dismantling:",
            "Use ",
        ]
        .iter()
        .filter(|h| **h != header)
        .filter_map(|h| rest[1..].find(h).map(|i| i + 1))
        .min()
        .unwrap_or(rest.len());
        &rest[..end]
    }

    fn assert_in(text: &str, header: &str, needle: &str) {
        let body = section(text, header);
        assert!(
            body.contains(needle),
            "expected {needle:?} in {header}, got:\n{body}"
        );
    }

    fn assert_not_in(text: &str, header: &str, needle: &str) {
        let body = section(text, header);
        assert!(
            !body.contains(needle),
            "did not expect {needle:?} in {header}, got:\n{body}"
        );
    }

    #[test]
    fn recipes_group_by_source_and_tier() {
        let catalog = catalog();
        let locked = recipe_listing(&catalog, &catalog.recipes, "recipes", "", 0).unwrap();
        assert!(locked.contains("Recipes:"), "{locked}");
        assert_in(&locked, "General and Metalshop:", "chisel");
        assert_in(&locked, "General and Metalshop:", "ham sandwich");
        assert_in(&locked, "Foundry Tier 0:", "iron ingot");
        assert_in(&locked, "Foundry Tier 1:", "steel billet");
        assert_in(&locked, "Foundry Tier 2:", "titanium ingot");
        assert_in(&locked, "Foundry Tier 3:", "artificer exo-blade");
        assert_not_in(&locked, "General and Metalshop:", "iron ingot");
        assert_not_in(&locked, "Foundry Tier 0:", "steel billet");
        assert!(
            locked.contains("Foundry Tier 1:{x {r[locked]{x"),
            "{locked}"
        );
        assert!(
            locked.contains("Foundry Tier 2:{x {r[locked]{x"),
            "{locked}"
        );
        assert!(
            locked.contains("Foundry Tier 3:{x {r[locked]{x"),
            "{locked}"
        );
        let open = recipe_listing(&catalog, &catalog.recipes, "recipes", "", 2).unwrap();
        assert!(open.contains("Foundry Tier 1:{x {G[unlocked]{x"), "{open}");
        assert!(open.contains("Foundry Tier 2:{x {G[unlocked]{x"), "{open}");
        assert!(open.contains("Foundry Tier 3:{x {r[locked]{x"), "{open}");
    }

    #[test]
    fn reductions_group_by_salvage_butchery_and_dismantling() {
        let catalog = catalog();
        let text = recipe_listing(&catalog, &catalog.reductions, "reductions", "", 0).unwrap();
        assert!(text.contains("Reductions:"), "{text}");
        assert_in(&text, "Foundry Salvage:", "scrap skitterer corpse");
        assert_in(&text, "Butchery:", "rat corpse");
        assert_in(&text, "Dismantling:", "gh3 round");
        assert_in(&text, "Dismantling:", "pliers");
        assert_not_in(&text, "Butchery:", "gh3 round");
        assert_not_in(&text, "Foundry Salvage:", "rat corpse");
        assert_not_in(&text, "Dismantling:", "scrap skitterer corpse");
        let bare = recipe_listing(&catalog, &catalog.reductions, "reduce", "", 0).unwrap();
        assert!(bare.contains("Reductions:"), "{bare}");
        assert!(bare.contains("Foundry Salvage:"), "{bare}");
        assert!(bare.contains("Butchery:"), "{bare}");
        assert!(bare.contains("Dismantling:"), "{bare}");
    }

    #[test]
    fn details_keep_ingredients_and_tools_labels() {
        let catalog = catalog();
        let text =
            recipe_listing(&catalog, &catalog.recipes, "recipes", "ham sandwich", 0).unwrap();
        assert!(text.contains("Ingredients:"), "{text}");
        assert!(text.contains("Tools: knife"), "{text}");
        assert!(text.contains("{Mham sandwich{x"), "{text}");
    }
}
