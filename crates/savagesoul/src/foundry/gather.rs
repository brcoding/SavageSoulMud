//! Node selection, tool checks, and harvest publication.
use super::*;
use grim::components::{Description, Keywords, Name as GrimName, RoomDescription};
use grim::{CarriedBy, InRoom, Object, StoredObject};

pub(super) struct HarvestReport<'a> {
    pub yielded: usize,
    pub tool: Option<String>,
    pub passive_tool: Option<&'a str>,
    pub bonus_hit: bool,
    pub bonus: usize,
}

pub(super) fn harvest_reply(
    node: &Node,
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, grim::StoredObject)],
    report: HarvestReport<'_>,
) -> String {
    let mut text = format!(
        "{}. You gather {} {}.",
        node.harvest_text,
        report.yielded,
        crate::crafting::display(catalog, &node.item)
    );
    match &report.tool {
        Some(id) => text.push_str(&format!(
            " You use {}.",
            crate::crafting::display(catalog, id)
        )),
        None => text.push_str(" You gather bare-handed."),
    }
    if let Some(id) = report.passive_tool {
        text.push_str(&format!(
            " Your {} adds 1 yield.",
            crate::crafting::display(catalog, id)
        ));
    }
    if report.bonus_hit && !node.bonus_text.is_empty() {
        text.push(' ');
        text.push_str(&node.bonus_text);
    }
    if let Some(tip) = node.tool_bonuses.iter().find(|t| {
        t.bonus > report.bonus
            && !pack
                .iter()
                .any(|(_, i)| crate::crafting::matches_item(catalog, i, &t.tool))
    }) {
        text.push_str(&format!(
            " A {} would increase your yield.",
            crate::crafting::display(catalog, &tip.tool)
        ));
    }
    text
}

pub(super) fn gather_node(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    ready(world, actor, "gather")?;
    let foundry = load(world)?;
    let catalog = crate::crafting::load(world)?;
    let room = world.get::<InRoom>(actor).ok_or("You are nowhere.")?.room;
    let (node_id, node) = select_node(world, room, arg, &foundry)?;
    check_cooldown(world, actor, room, &node_id)?;
    let pack = crate::shop::held(world, actor);
    let required = require_tools(world, room, &catalog, &pack, node)?;
    let (bonus, tool) = best_tool(&catalog, &pack, node);
    let tool = tool.or(required);
    let passive = pack.iter().any(|(_, i)| {
        !crate::crafting::expired(i)
            && crate::crafting::matches_item(&catalog, i, &foundry.passive_bonus_tool)
    });
    let yielded = harvest_yield(node.base_yield, bonus, passive);
    let bonus_hit = rand::random_range(0..100) < node.bonus_chance_pct;
    let bonus_id = node.bonus_item.as_deref().unwrap_or(node.item.as_str());
    let mut outputs = clone_items(&catalog, &node.item, yielded)?;
    if bonus_hit {
        outputs.extend(clone_items(&catalog, bonus_id, 1)?);
    }
    persist_gather(world, actor, &pack, &outputs)?;
    spawn_items(world, actor, outputs);
    let ready_at = world.resource::<Time>().elapsed_secs_f64() + node.cooldown_seconds as f64;
    let id = world
        .get::<Character>(actor)
        .ok_or("Character data is unavailable.")?
        .id;
    world
        .resource_mut::<NodeCooldowns>()
        .0
        .insert((id, room, node_id), ready_at);
    say(
        world,
        actor,
        harvest_reply(
            node,
            &catalog,
            &pack,
            HarvestReport {
                yielded,
                tool,
                passive_tool: passive.then_some(foundry.passive_bonus_tool.as_str()),
                bonus_hit,
                bonus,
            },
        ),
    )
}

fn select_node<'a>(
    world: &mut World,
    room: Entity,
    arg: &str,
    foundry: &'a Catalog,
) -> Result<(String, &'a Node), String> {
    let nodes = room_nodes(world, room);
    if nodes.is_empty() {
        return Err("There is nothing here to gather.".into());
    }
    let id = if arg.trim().is_empty() {
        if nodes.len() > 1 {
            let names = nodes
                .iter()
                .filter_map(|id| foundry.nodes.get(id).map(|n| n.name.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!("Name a node: {names}."));
        }
        nodes[0].clone()
    } else {
        match_node(world, room, arg, &nodes)?
    };
    let node = foundry
        .nodes
        .get(&id)
        .ok_or("That node is not configured.")?;
    Ok((id, node))
}

fn room_nodes(world: &mut World, room: Entity) -> Vec<String> {
    let mut ids = Vec::new();
    for (keys, loc) in world.query::<(&Keywords, &InRoom)>().iter(world) {
        if loc.room != room {
            continue;
        }
        for key in &keys.0 {
            if let Some(id) = key.strip_prefix("node:") {
                if !ids.iter().any(|seen| seen == id) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids
}

fn match_node(
    world: &mut World,
    room: Entity,
    arg: &str,
    nodes: &[String],
) -> Result<String, String> {
    let spec = grim::parse_target(arg, grim::ParseOptions::BEING).ok_or("Name a node.")?;
    let scenery: Vec<(Entity, String, Vec<String>)> = world
        .query::<(Entity, &GrimName, Option<&Keywords>, &InRoom)>()
        .iter(world)
        .filter(|(_, _, _, loc)| loc.room == room)
        .map(|(e, n, k, _)| (e, n.0.clone(), k.map(|k| k.0.clone()).unwrap_or_default()))
        .collect();
    let hits = grim::query(
        &spec,
        scenery
            .iter()
            .map(|(e, n, k)| (*e, n.as_str(), k.as_slice())),
    );
    let entity = hits.first().ok_or("You do not see that node here.")?;
    let keys = scenery
        .iter()
        .find(|(e, _, _)| e == entity)
        .map(|(_, _, k)| k.as_slice())
        .unwrap_or(&[]);
    keys.iter()
        .find_map(|k| k.strip_prefix("node:").map(str::to_string))
        .filter(|id| nodes.iter().any(|n| n == id))
        .ok_or_else(|| "That is not a gathering node.".into())
}

fn check_cooldown(world: &World, actor: Entity, room: Entity, node_id: &str) -> Result<(), String> {
    let now = world.resource::<Time>().elapsed_secs_f64();
    let id = world
        .get::<Character>(actor)
        .ok_or("Character data is unavailable.")?
        .id;
    if let Some(ready) = world
        .resource::<NodeCooldowns>()
        .0
        .get(&(id, room, node_id.to_string()))
        .copied()
    {
        if let Some(left) = cooldown_left(ready, now) {
            return Err(format!(
                "That node is still cooling down. Wait {} seconds.",
                left.ceil() as u64
            ));
        }
    }
    Ok(())
}

fn require_tools(
    world: &mut World,
    room: Entity,
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    node: &Node,
) -> Result<Option<String>, String> {
    if node.required_tools.is_empty() {
        return Ok(None);
    }
    if let Some(req) = node
        .required_tools
        .iter()
        .find(|req| has_tool(world, room, catalog, pack, req))
    {
        return Ok(Some(req.clone()));
    }
    let names = node
        .required_tools
        .iter()
        .map(|id| crate::crafting::display(catalog, id))
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!("You need one of these tools: {names}."))
}

fn has_tool(
    world: &mut World,
    room: Entity,
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    tool: &str,
) -> bool {
    if pack.iter().any(|(_, i)| {
        !crate::crafting::expired(i)
            && (crate::crafting::matches_item(catalog, i, tool)
                || i.keywords.iter().any(|k| k == tool))
    }) {
        return true;
    }
    world
        .query_filtered::<(&GrimName, Option<&Keywords>, &InRoom), Without<Actor>>()
        .iter(world)
        .filter(|(_, _, loc)| loc.room == room)
        .any(|(name, keys, _)| {
            let keys = keys.map(|k| k.0.as_slice()).unwrap_or(&[]);
            crate::crafting::matches_item(
                catalog,
                &StoredObject {
                    condition: None,
                    name: name.0.clone(),
                    description: Vec::new(),
                    keywords: keys.to_vec(),
                    room_description: String::new(),
                },
                tool,
            ) || keys
                .iter()
                .any(|k| k == tool || k == &format!("craft:{tool}"))
        })
}

fn clone_items(
    catalog: &crate::crafting::Catalog,
    id: &str,
    count: usize,
) -> Result<Vec<StoredObject>, String> {
    let item = catalog
        .items
        .get(id)
        .ok_or("That node product is missing; no items changed.")?;
    let mut out = Vec::new();
    for _ in 0..count {
        let mut item = item.clone();
        let tag = format!("craft:{id}");
        if !item.keywords.iter().any(|k| k == &tag) {
            item.keywords.push(tag);
        }
        out.push(item);
    }
    Ok(out)
}

fn persist_gather(
    world: &World,
    actor: Entity,
    pack: &[(Entity, StoredObject)],
    outputs: &[StoredObject],
) -> Result<(), String> {
    let mut saved = snapshot(world, actor)?;
    saved.inventory = pack
        .iter()
        .map(|(_, o)| o.clone())
        .chain(outputs.iter().cloned())
        .collect();
    crate::shop::persist(world, &saved)
        .map_err(|_| "Could not save gathering. Your items have not changed.".into())
}

fn spawn_items(world: &mut World, actor: Entity, outputs: Vec<StoredObject>) {
    for item in outputs {
        world.spawn((
            Object,
            GrimName(item.name),
            Description(item.description),
            Keywords(item.keywords),
            RoomDescription(item.room_description),
            item.condition.unwrap_or_default(),
            CarriedBy { carrier: actor },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grim::GrimId;
    use std::collections::HashMap;

    fn character(id: GrimId) -> Character {
        Character {
            credits: 0,
            id,
            account_id: GrimId::new(),
            created_at: chrono::Utc::now(),
            last_room: None,
            roles: Vec::new(),
            class: String::new(),
            title: None,
            restrings: HashMap::new(),
            config: HashMap::new(),
            game_state: Default::default(),
        }
    }

    #[test]
    fn cooldown_survives_new_entity_for_same_character() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<NodeCooldowns>();
        let room = world.spawn_empty().id();
        let id = GrimId::new();
        let first = world.spawn(character(id)).id();
        let ready_at = world.resource::<Time>().elapsed_secs_f64() + 60.0;
        world
            .resource_mut::<NodeCooldowns>()
            .0
            .insert((id, room, "rusted-hull".into()), ready_at);
        assert!(check_cooldown(&world, first, room, "rusted-hull").is_err());
        world.despawn(first);
        let second = world.spawn(character(id)).id();
        assert_ne!(first, second);
        let err = check_cooldown(&world, second, room, "rusted-hull").unwrap_err();
        assert!(err.contains("cooling down"), "{err}");
    }
}
