//! Catalog merge, lookup, and createitem parsing.

use super::super::super::*;
use grim::StoredObject;
use std::collections::HashSet;

pub(super) const USAGE: &str = "Use createitem [to <character>] [<count>] <item>, createitem [to <character>] custom <name> [| <description>], or createitem list [filter].";

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub id: Option<String>,
    pub item: StoredObject,
}

#[derive(Debug)]
pub(super) enum Request {
    List(Option<String>),
    Make {
        target: Option<String>,
        count: usize,
        spec: Spec,
    },
}

#[derive(Debug)]
pub(super) enum Spec {
    Catalog(String),
    Custom {
        name: String,
        description: Option<String>,
    },
}

pub(super) fn normalize(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn parse_awardcredits(arg: &str) -> Result<(String, i64), String> {
    let arg = arg.trim();
    let (name, amount) = arg
        .rsplit_once(char::is_whitespace)
        .ok_or("Use awardcredits <character> <amount>.")?;
    let name = name.trim();
    let amount = amount.trim();
    if name.is_empty() || amount.is_empty() {
        return Err("Use awardcredits <character> <amount>.".into());
    }
    let amount = amount
        .parse::<i64>()
        .map_err(|_| "Credits must be an integer.")?;
    Ok((name.to_string(), amount))
}

pub(super) fn credit_amount(amount: i64) -> Result<u64, String> {
    if !(1..=1_000_000).contains(&amount) {
        return Err("Award between 1 and 1,000,000 credits.".into());
    }
    Ok(amount as u64)
}

pub(super) fn parse_createitem(arg: &str) -> Result<Request, String> {
    let arg = arg.trim();
    if arg.is_empty() {
        return Err(USAGE.into());
    }
    let lower = arg.to_ascii_lowercase();
    if lower == "list" || lower.starts_with("list ") {
        let filter = arg.get(4..).map(str::trim).unwrap_or("");
        return Ok(Request::List(
            (!filter.is_empty()).then(|| filter.to_string()),
        ));
    }
    let mut rest = arg;
    let mut target = None;
    if lower.starts_with("to ") {
        rest = arg.get(3..).map(str::trim).unwrap_or("");
        let (who, after) = rest.split_once(char::is_whitespace).ok_or(USAGE)?;
        if who.is_empty() || after.trim().is_empty() {
            return Err(USAGE.into());
        }
        target = Some(who.to_string());
        rest = after.trim();
    }
    let (count, rest) = parse_count(rest)?;
    if rest.is_empty() {
        return Err(USAGE.into());
    }
    let spec = if rest.eq_ignore_ascii_case("custom")
        || rest.to_ascii_lowercase().starts_with("custom ")
    {
        parse_custom(rest)?
    } else {
        Spec::Catalog(rest.to_string())
    };
    Ok(Request::Make {
        target,
        count,
        spec,
    })
}

fn parse_count(rest: &str) -> Result<(usize, &str), String> {
    if let Some((left, right)) = rest.split_once('*') {
        if !left.is_empty() && left.chars().all(|c| c.is_ascii_digit()) {
            return Ok((count_value(left)?, right.trim()));
        }
    }
    if let Some((first, tail)) = rest.split_once(char::is_whitespace) {
        if !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            return Ok((count_value(first)?, tail.trim()));
        }
    }
    Ok((1, rest))
}

fn count_value(raw: &str) -> Result<usize, String> {
    let n: usize = raw
        .parse()
        .map_err(|_| "Create between 1 and 100 items at once.")?;
    if !(1..=100).contains(&n) {
        return Err("Create between 1 and 100 items at once.".into());
    }
    Ok(n)
}

pub(super) fn parse_custom(rest: &str) -> Result<Spec, String> {
    let body = rest
        .get(6..)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(USAGE)?;
    let (name, description) = if let Some((n, d)) = body.split_once('|') {
        (n.trim(), Some(d.trim().to_string()))
    } else {
        (body, None)
    };
    validate_custom(name, description.as_deref())?;
    Ok(Spec::Custom {
        name: name.to_string(),
        description: description.filter(|d| !d.is_empty()),
    })
}

pub(super) fn validate_custom(name: &str, description: Option<&str>) -> Result<(), String> {
    if name.is_empty() {
        return Err(USAGE.into());
    }
    if name.chars().any(|c| c.is_control())
        || description.is_some_and(|d| d.chars().any(|c| c.is_control()))
    {
        return Err("Custom item text cannot contain control characters.".into());
    }
    if name.chars().count() > 80 {
        return Err("Custom item name must be 80 characters or fewer.".into());
    }
    if description.is_some_and(|d| d.chars().count() > 400) {
        return Err("Custom item description must be 400 characters or fewer.".into());
    }
    Ok(())
}

pub(super) fn custom_object(name: &str, description: Option<&str>) -> StoredObject {
    let desc = description
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{name}."));
    StoredObject {
        name: name.to_string(),
        description: vec![desc],
        keywords: custom_keywords(name),
        room_description: format!("{name} lies here."),
        condition: Some(Default::default()),
    }
}

fn custom_keywords(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let full = name.to_ascii_lowercase();
    out.push(full);
    for tok in name.split_whitespace() {
        let t = tok.to_ascii_lowercase();
        if t.chars().count() >= 2 && !out.iter().any(|k| k == &t) {
            out.push(t);
        }
    }
    out
}

pub(super) fn merge_catalog(world: &mut World) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let catalog = crate::crafting::load(world)?;
    for (id, item) in catalog.items {
        let key = normalize(&item.name);
        if !seen.insert(key) {
            continue;
        }
        let mut item = item;
        let tag = format!("craft:{id}");
        if !item.keywords.iter().any(|k| k == &tag) {
            item.keywords.push(tag);
        }
        entries.push(Entry { id: Some(id), item });
    }
    if let Some(stock) = world.get_resource::<crate::shop::MerchantCatalog>() {
        for item in stock.0.clone() {
            let key = normalize(&item.name);
            if seen.insert(key) {
                entries.push(Entry { id: None, item });
            }
        }
    }
    let mut merchants: Vec<_> = world
        .query::<(Entity, &crate::shop::Merchant)>()
        .iter(world)
        .map(|(e, m)| (e, m.stock.clone()))
        .collect();
    merchants.sort_by_key(|(e, _)| e.to_bits());
    let stocks: Vec<_> = merchants
        .into_iter()
        .flat_map(|(_, stock)| stock.into_iter().map(|o| o.item))
        .collect();
    for item in stocks {
        let key = normalize(&item.name);
        if seen.insert(key) {
            entries.push(Entry { id: None, item });
        }
    }
    if let Some(catalog) = world.get_resource::<EquipmentCatalog>() {
        for eq in &catalog.0 {
            let key = normalize(&eq.name);
            if !seen.insert(key) {
                continue;
            }
            let mut keywords = eq.keywords.clone();
            let lower = eq.name.to_ascii_lowercase();
            if !keywords.iter().any(|k| k.eq_ignore_ascii_case(&lower)) {
                keywords.push(lower);
            }
            entries.push(Entry {
                id: None,
                item: StoredObject {
                    name: eq.name.clone(),
                    keywords,
                    description: vec![format!(
                        "{} ({}, {:.2} kg).",
                        eq.name, eq.kind, eq.weight_kg
                    )],
                    room_description: format!("{} lies here.", eq.name),
                    condition: Some(Default::default()),
                },
            });
        }
    }
    Ok(entries)
}

pub(super) fn lookup<'a>(entries: &'a [Entry], query: &str) -> Result<&'a Entry, String> {
    let raw = query.trim();
    let q = normalize(raw);
    if q.is_empty() {
        return Err(USAGE.into());
    }
    let exact: Vec<_> = entries.iter().filter(|e| exact_hit(e, raw, &q)).collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    if exact.len() > 1 {
        return Err(ambiguous(&exact));
    }
    let fuzzy: Vec<_> = entries.iter().filter(|e| fuzzy_hit(e, &q)).collect();
    match fuzzy.len() {
        1 => Ok(fuzzy[0]),
        0 => Err(format!(
            "No catalog item matches '{raw}'. Try createitem list [filter] or createitem custom <name> [| <description>]."
        )),
        _ => Err(ambiguous(&fuzzy)),
    }
}

fn exact_hit(entry: &Entry, raw: &str, q: &str) -> bool {
    entry
        .id
        .as_ref()
        .is_some_and(|id| id.eq_ignore_ascii_case(raw) || normalize(id) == q)
        || normalize(&entry.item.name) == q
}

fn fuzzy_hit(entry: &Entry, q: &str) -> bool {
    if entry.item.keywords.iter().any(|k| normalize(k) == q) {
        return true;
    }
    if normalize(&entry.item.name).contains(q) {
        return true;
    }
    entry
        .id
        .as_ref()
        .is_some_and(|id| normalize(id).contains(q) || id.to_ascii_lowercase().contains(q))
}

fn ambiguous(matches: &[&Entry]) -> String {
    let names: Vec<_> = matches
        .iter()
        .take(10)
        .map(|e| e.item.name.as_str())
        .collect();
    format!(
        "Multiple items match: {}. Be more specific.",
        names.join(", ")
    )
}

pub(super) fn list_text(entries: &[Entry], filter: Option<&str>) -> String {
    let mut rows: Vec<_> = entries.iter().collect();
    rows.sort_by(|a, b| {
        a.item
            .name
            .to_ascii_lowercase()
            .cmp(&b.item.name.to_ascii_lowercase())
    });
    if let Some(filter) = filter {
        let f = filter.to_ascii_lowercase();
        rows.retain(|e| {
            e.item.name.to_ascii_lowercase().contains(&f)
                || e.id
                    .as_ref()
                    .is_some_and(|id| id.to_ascii_lowercase().contains(&f))
        });
    }
    if rows.is_empty() {
        return "No catalog items match.".into();
    }
    let total = rows.len();
    let shown = total.min(50);
    let mut out = String::new();
    for entry in rows.iter().take(shown) {
        out.push_str(&entry.item.name);
        if let Some(id) = &entry.id {
            if !id.eq_ignore_ascii_case(&entry.item.name) {
                out.push_str(&format!(" [{id}]"));
            }
        }
        out.push('\n');
    }
    if total > shown {
        out.push_str(&format!(
            "Showing {shown} of {total} items. Use createitem list <filter> to narrow."
        ));
    }
    out.trim_end().to_string()
}

pub(super) fn load_kg(inventory: &[StoredObject], catalog: Option<&EquipmentCatalog>) -> f64 {
    inventory
        .iter()
        .filter_map(|o| {
            catalog.and_then(|c| {
                c.0.iter()
                    .find(|g| g.name.eq_ignore_ascii_case(&o.name))
                    .map(|g| g.weight_kg)
            })
        })
        .sum()
}
