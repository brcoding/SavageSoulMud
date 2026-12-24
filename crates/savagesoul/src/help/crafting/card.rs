//! Crafting help card text and search haystacks.
use super::{Entry, Index, Live, Place};
use std::collections::{BTreeMap, BTreeSet};

fn kind(
    id: &str,
    live: &Live,
    catalog: &crate::crafting::Catalog,
    foundry: &crate::foundry::Catalog,
) -> &'static str {
    let sourced = live.buys.get(id).is_some_and(|v| !v.is_empty())
        || foundry
            .nodes
            .values()
            .any(|n| n.item == id || n.bonus_item.as_deref() == Some(id))
        || catalog.recipes.iter().any(|r| r.products.contains_key(id))
        || catalog
            .reductions
            .iter()
            .any(|r| r.products.contains_key(id));
    if live.stations.contains_key(id) && !sourced {
        return "Crafting Station";
    }
    let tool = catalog
        .recipes
        .iter()
        .chain(catalog.reductions.iter())
        .any(|r| r.tools.iter().any(|t| t == id))
        || foundry.nodes.values().any(|n| {
            n.required_tools.iter().any(|t| t == id) || n.tool_bonuses.iter().any(|b| b.tool == id)
        })
        || foundry.passive_bonus_tool == id;
    if tool {
        "Crafting Tool"
    } else {
        "Crafting Item"
    }
}

fn names(catalog: &crate::crafting::Catalog, ids: &[String]) -> String {
    ids.iter()
        .map(|id| crate::crafting::display(catalog, id))
        .collect::<Vec<_>>()
        .join(", ")
}

fn parts(catalog: &crate::crafting::Catalog, values: &BTreeMap<String, usize>) -> String {
    values
        .iter()
        .map(|(id, n)| format!("{n} {}", crate::crafting::display(catalog, id)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn rooms_of(live: &Live, node: &str) -> Vec<Place> {
    live.nodes.get(node).cloned().unwrap_or_default()
}

fn sources(
    id: &str,
    live: &Live,
    catalog: &crate::crafting::Catalog,
    foundry: &crate::foundry::Catalog,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(buys) = live.buys.get(id) {
        let mut rows = buys.clone();
        rows.sort();
        rows.dedup();
        for (merchant, room, price) in rows {
            lines.push(format!("  Buy: {merchant} in {room} ({price} credits)"));
        }
    }
    for (node_id, node) in &foundry.nodes {
        if node.item == id {
            let tools = if node.required_tools.is_empty() {
                "no tool required".into()
            } else {
                format!("needs {}", names(catalog, &node.required_tools))
            };
            for (room, _) in rooms_of(live, node_id) {
                lines.push(format!("  Gather: {} in {room} ({tools})", node.name));
            }
        }
        if node.bonus_item.as_deref() == Some(id) {
            for (room, _) in rooms_of(live, node_id) {
                lines.push(format!(
                    "  Bonus drop: {} in {room} ({}% chance)",
                    node.name, node.bonus_chance_pct
                ));
            }
        }
    }
    let recipes: Vec<_> = catalog
        .recipes
        .iter()
        .filter(|r| r.products.contains_key(id))
        .collect();
    let usable: Vec<_> = recipes
        .iter()
        .copied()
        .filter(|r| r.unavailable.is_none())
        .collect();
    let show = if usable.is_empty() { &recipes } else { &usable };
    for recipe in show {
        let tier = if recipe.tier > 0 {
            format!(" (Tier {})", recipe.tier)
        } else {
            String::new()
        };
        let tools = if recipe.tools.is_empty() {
            String::new()
        } else {
            format!(" (tools: {})", names(catalog, &recipe.tools))
        };
        let blocked = recipe
            .unavailable
            .as_ref()
            .map(|r| format!(" (unavailable: {r})"))
            .unwrap_or_default();
        lines.push(format!(
            "  Craft{tier}: {}{tools}{blocked}",
            parts(catalog, &recipe.ingredients)
        ));
    }
    for recipe in catalog
        .reductions
        .iter()
        .filter(|r| r.products.contains_key(id))
    {
        let tier = if recipe.tier > 0 {
            format!(" (Tier {})", recipe.tier)
        } else {
            String::new()
        };
        let tools = if recipe.tools.is_empty() {
            String::new()
        } else {
            format!(" (tools: {})", names(catalog, &recipe.tools))
        };
        let source = recipe
            .ingredients
            .keys()
            .next()
            .map(|s| crate::crafting::display(catalog, s))
            .unwrap_or_else(|| recipe.name.clone());
        lines.push(format!("  Reduce{tier}: {source}{tools}"));
    }
    lines
}

fn gather_use(id: &str, live: &Live, foundry: &crate::foundry::Catalog) -> Vec<String> {
    let mut lines = Vec::new();
    for (node_id, node) in &foundry.nodes {
        let required = node.required_tools.iter().any(|t| t == id);
        let bonus = node.tool_bonuses.iter().find(|b| b.tool == id);
        if !required && bonus.is_none() {
            continue;
        }
        let mut bits = Vec::new();
        if required {
            bits.push("required tool".into());
        }
        if let Some(b) = bonus {
            bits.push(format!("+{} yield", b.bonus));
        }
        for (room, _) in rooms_of(live, node_id) {
            lines.push(format!("  {} in {room}: {}", node.name, bits.join(", ")));
        }
    }
    if foundry.passive_bonus_tool == id {
        lines.push(
            "  Passive bonus: +1 yield at every Foundry gathering node while carried.".into(),
        );
    }
    lines
}

fn used_in(id: &str, catalog: &crate::crafting::Catalog) -> (Vec<String>, Vec<String>) {
    let mut tools = BTreeSet::new();
    let mut ings = BTreeSet::new();
    for recipe in &catalog.recipes {
        if recipe.tools.iter().any(|t| t == id) {
            tools.insert(recipe.name.clone());
        }
        if recipe.ingredients.contains_key(id) {
            ings.insert(recipe.name.clone());
        }
    }
    for recipe in &catalog.reductions {
        if recipe.tools.iter().any(|t| t == id) {
            tools.insert(format!("{} (reduce)", recipe.name));
        }
    }
    (tools.into_iter().collect(), ings.into_iter().collect())
}

pub(super) fn render_card(
    entry: &Entry,
    live: &Live,
    catalog: &crate::crafting::Catalog,
    foundry: &crate::foundry::Catalog,
) -> String {
    let mut lines = vec![format!(
        "{} ({})",
        entry.name,
        kind(&entry.id, live, catalog, foundry)
    )];
    let desc = entry
        .description
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !desc.is_empty() {
        lines.push(desc);
    }
    if let Some((_, _, rooms)) = live.stations.get(&entry.id) {
        let loc = rooms
            .iter()
            .map(|(room, area)| format!("{room} ({area})"))
            .collect::<Vec<_>>()
            .join(", ");
        if !loc.is_empty() {
            lines.push(format!("Located in: {loc}"));
        }
    }
    let how = sources(&entry.id, live, catalog, foundry);
    if !how.is_empty() {
        lines.push("How to get it:".into());
        lines.extend(how);
    }
    let gather = gather_use(&entry.id, live, foundry);
    if !gather.is_empty() {
        lines.push("Gathering use:".into());
        lines.extend(gather);
    }
    let (tools, ings) = used_in(&entry.id, catalog);
    if !tools.is_empty() {
        lines.push(format!("Used as a tool in: {}", tools.join(", ")));
    }
    if !ings.is_empty() {
        lines.push(format!("Used as an ingredient in: {}", ings.join(", ")));
    }
    lines.push("Tip: use 'soulboy find <room>' or 'sb find <room>' for directions.".into());
    lines.join("\n")
}

fn haystack(
    entry: &Entry,
    live: &Live,
    catalog: &crate::crafting::Catalog,
    foundry: &crate::foundry::Catalog,
) -> String {
    let mut bits = vec![
        entry.id.clone(),
        entry.name.clone(),
        entry.description.join(" "),
    ];
    if let Some(buys) = live.buys.get(&entry.id) {
        bits.extend(buys.iter().map(|(m, r, _)| format!("{m} {r}")));
    }
    for (node_id, node) in &foundry.nodes {
        if node.item == entry.id
            || node.bonus_item.as_deref() == Some(entry.id.as_str())
            || node.required_tools.iter().any(|t| t == &entry.id)
            || node.tool_bonuses.iter().any(|b| b.tool == entry.id)
        {
            bits.push(node.name.clone());
            bits.extend(
                rooms_of(live, node_id)
                    .into_iter()
                    .map(|(r, a)| format!("{r} {a}")),
            );
        }
    }
    if let Some((_, _, rooms)) = live.stations.get(&entry.id) {
        bits.extend(rooms.iter().map(|(r, a)| format!("{r} {a}")));
    }
    for recipe in catalog.recipes.iter().chain(catalog.reductions.iter()) {
        if recipe.products.contains_key(&entry.id)
            || recipe.ingredients.contains_key(&entry.id)
            || recipe.tools.iter().any(|t| t == &entry.id)
        {
            bits.push(recipe.name.clone());
        }
    }
    bits.join(" ").to_ascii_lowercase()
}

pub(super) fn search_items(index: &Index, words: &[&str]) -> Vec<String> {
    let catalog = &index.catalog;
    let foundry = &index.foundry;
    let live = &index.live;
    let mut hits = Vec::new();
    for entry in &index.entries {
        let text = haystack(entry, live, catalog, foundry);
        if words.iter().all(|w| text.contains(&w.to_ascii_lowercase())) {
            let summary = entry
                .description
                .first()
                .cloned()
                .unwrap_or_else(|| kind(&entry.id, live, catalog, foundry).into());
            hits.push((entry.name.clone(), format!("  {} - {summary}", entry.name)));
        }
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0));
    hits.into_iter().map(|(_, line)| line).collect()
}
