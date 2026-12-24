//! Live crafting item, tool, and station help cards.
use super::*;
use grim::components::{Description, Keywords, Name as GrimName};
use grim::{Area, InRoom, Object, Room};
use std::collections::{BTreeMap, HashSet};

mod card;

pub(super) enum Lookup {
    Single(String),
    Ambiguous(Vec<String>),
    None,
}

pub(super) struct Index {
    pub catalog: crate::crafting::Catalog,
    pub foundry: crate::foundry::Catalog,
    pub live: Live,
    pub entries: Vec<Entry>,
}

pub(super) type Place = (String, String);

pub(super) struct Live {
    pub nodes: BTreeMap<String, Vec<Place>>,
    pub stations: BTreeMap<String, (String, Vec<String>, Vec<Place>)>,
    pub buys: BTreeMap<String, Vec<(String, String, u64)>>,
}

pub(super) struct Entry {
    pub id: String,
    pub name: String,
    pub description: Vec<String>,
    pub keywords: Vec<String>,
}

pub(super) fn normalize(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn place(world: &World, room: Entity) -> Place {
    let Some(room) = world.get::<Room>(room) else {
        return ("unknown".into(), "unknown".into());
    };
    let area = world
        .get::<Area>(room.area)
        .map(|a| a.name.clone())
        .unwrap_or_default();
    (room.name.clone(), area)
}

fn tag_id(keys: &[String], prefix: &str) -> Option<String> {
    keys.iter()
        .find_map(|k| k.strip_prefix(prefix).map(str::to_string))
}

fn hidden_rooms(world: &World, actor: Entity, admin: bool) -> HashSet<Entity> {
    if admin {
        return HashSet::new();
    }
    world
        .get::<InRoom>(actor)
        .map(|loc| crate::soulboy::concealed_rooms(world, loc.room))
        .unwrap_or_default()
}

fn live(world: &mut World, catalog: &crate::crafting::Catalog, hidden: &HashSet<Entity>) -> Live {
    let mut nodes: BTreeMap<String, Vec<Place>> = BTreeMap::new();
    let node_rows: Vec<_> = world
        .query_filtered::<(&Keywords, &InRoom), Without<Object>>()
        .iter(world)
        .filter_map(|(k, loc)| tag_id(&k.0, "node:").map(|id| (id, loc.room)))
        .collect();
    for (id, room) in node_rows {
        if hidden.contains(&room) {
            continue;
        }
        nodes.entry(id).or_default().push(place(world, room));
    }
    let mut stations: BTreeMap<String, (String, Vec<String>, Vec<Place>)> = BTreeMap::new();
    let station_rows: Vec<_> = world
        .query_filtered::<(&GrimName, Option<&Description>, &Keywords, &InRoom), Without<Object>>()
        .iter(world)
        .filter_map(|(n, d, k, loc)| {
            tag_id(&k.0, "craft:").map(|id| {
                (
                    id,
                    n.0.clone(),
                    d.map(|x| x.0.clone()).unwrap_or_default(),
                    loc.room,
                )
            })
        })
        .collect();
    for (id, name, desc, room) in station_rows {
        if hidden.contains(&room) {
            continue;
        }
        let slot = stations
            .entry(id)
            .or_insert_with(|| (name, desc, Vec::new()));
        slot.2.push(place(world, room));
    }
    let mut buys: BTreeMap<String, Vec<(String, String, u64)>> = BTreeMap::new();
    let shops: Vec<_> = world
        .query::<(&GrimName, &crate::shop::Merchant, &InRoom)>()
        .iter(world)
        .map(|(n, m, loc)| (n.0.clone(), m.stock.clone(), loc.room))
        .collect();
    for (merchant, stock, room) in shops {
        if hidden.contains(&room) {
            continue;
        }
        let room_name = place(world, room).0;
        for offer in stock {
            for id in catalog.items.keys() {
                let tagged = offer
                    .item
                    .keywords
                    .iter()
                    .any(|k| k == &format!("craft:{id}"));
                if tagged || crate::crafting::matches_item(catalog, &offer.item, id) {
                    buys.entry(id.clone()).or_default().push((
                        merchant.clone(),
                        room_name.clone(),
                        offer.buy_price,
                    ));
                }
            }
        }
    }
    for rooms in nodes
        .values_mut()
        .chain(stations.values_mut().map(|s| &mut s.2))
    {
        rooms.sort();
        rooms.dedup();
    }
    Live {
        nodes,
        stations,
        buys,
    }
}

fn entries(catalog: &crate::crafting::Catalog, live: &Live) -> Vec<Entry> {
    let mut out: Vec<_> = catalog
        .items
        .iter()
        .map(|(id, item)| Entry {
            id: id.clone(),
            name: item.name.clone(),
            description: item.description.clone(),
            keywords: item.keywords.clone(),
        })
        .collect();
    for (id, (name, desc, _)) in &live.stations {
        if catalog.items.contains_key(id) {
            continue;
        }
        out.push(Entry {
            id: id.clone(),
            name: name.clone(),
            description: desc.clone(),
            keywords: vec![format!("craft:{id}")],
        });
    }
    out
}

fn produced_aliases(catalog: &crate::crafting::Catalog, id: &str) -> Vec<String> {
    catalog
        .recipes
        .iter()
        .filter(|r| r.products.contains_key(id))
        .flat_map(|r| r.aliases.iter().cloned())
        .collect()
}

fn id_name_hit(entry: &Entry, query: &str) -> bool {
    let q = normalize(query);
    normalize(&entry.id) == q || normalize(&entry.name) == q
}

fn alias_hit(catalog: &crate::crafting::Catalog, entry: &Entry, query: &str) -> bool {
    let q = normalize(query);
    produced_aliases(catalog, &entry.id)
        .iter()
        .any(|a| normalize(a) == q)
        || entry
            .keywords
            .iter()
            .any(|k| !k.starts_with("craft:") && normalize(k) == q)
}

fn unique_hits(hits: Vec<&Entry>) -> Vec<&Entry> {
    let mut hits = hits;
    hits.sort_by(|a, b| a.id.cmp(&b.id));
    hits.dedup_by(|a, b| a.id == b.id);
    hits
}

fn lookup_hits(index: &Index, hits: Vec<&Entry>) -> Lookup {
    let hits = unique_hits(hits);
    match hits.as_slice() {
        [] => Lookup::None,
        [one] => Lookup::Single(card::render_card(
            one,
            &index.live,
            &index.catalog,
            &index.foundry,
        )),
        many => Lookup::Ambiguous(many.iter().map(|e| e.name.clone()).collect()),
    }
}

fn prefix_hit(entry: &Entry, query: &str) -> bool {
    let q = normalize(query);
    !q.is_empty()
        && (normalize(&entry.id).starts_with(&q) || normalize(&entry.name).starts_with(&q))
}

pub(super) fn build(world: &mut World, actor: Entity, admin: bool) -> Result<Index, String> {
    let catalog = crate::crafting::load(world)?;
    let foundry = crate::foundry::load(world)?;
    let hidden = hidden_rooms(world, actor, admin);
    let live = live(world, &catalog, &hidden);
    let entries = entries(&catalog, &live);
    Ok(Index {
        catalog,
        foundry,
        live,
        entries,
    })
}

pub(super) fn lookup(index: &Index, query: &str) -> Lookup {
    let named: Vec<_> = index
        .entries
        .iter()
        .filter(|e| id_name_hit(e, query))
        .collect();
    if !named.is_empty() {
        return lookup_hits(index, named);
    }
    let aliased: Vec<_> = index
        .entries
        .iter()
        .filter(|e| alias_hit(&index.catalog, e, query))
        .collect();
    lookup_hits(index, aliased)
}

pub(super) fn prefix_hits(index: &Index, query: &str) -> Vec<(String, String)> {
    let mut hits: Vec<_> = index
        .entries
        .iter()
        .filter(|e| {
            prefix_hit(e, query) || id_name_hit(e, query) || alias_hit(&index.catalog, e, query)
        })
        .map(|e| (e.id.clone(), e.name.clone()))
        .collect();
    hits.sort();
    hits.dedup();
    hits
}

pub(super) fn card_named(index: &Index, id: &str) -> Option<String> {
    index
        .entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| card::render_card(e, &index.live, &index.catalog, &index.foundry))
}

pub(crate) fn search_items(index: &Index, words: &[&str]) -> Vec<String> {
    card::search_items(index, words)
}
