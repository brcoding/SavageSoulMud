//! Foundry gathering nodes, cooldowns, and command routing.
use bevy::prelude::*;
use grim::components::Name as GrimName;
use grim::events::InfoMessage;
use grim::{
    Actor, Character, Creature, GrimId, InRoom, Player, Room, StoredCharacter, StoredObject,
};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
pub(super) mod cards;
mod gather;
mod milestones;
pub(super) mod quest;
pub(super) mod slip;
mod speech;
pub(crate) use slip::read_work_slip;
pub(crate) use speech::on_say;

#[derive(Resource, Default)]
pub(crate) struct NodeCooldowns(pub HashMap<(GrimId, Entity, String), f64>);

#[derive(Resource, Default)]
pub(crate) struct FoundryVisits(HashMap<Entity, Entity>);

#[derive(Deserialize, Clone)]
pub(crate) struct Catalog {
    pub passive_bonus_tool: String,
    pub nodes: BTreeMap<String, Node>,
    pub tiers: Vec<Tier>,
    pub contract: Contract,
    #[serde(default)]
    pub quest: quest::QuestMeta,
}
#[derive(Deserialize, Clone)]
pub(crate) struct Node {
    pub name: String,
    pub item: String,
    pub base_yield: usize,
    pub cooldown_seconds: u64,
    #[serde(default)]
    pub required_tools: Vec<String>,
    #[serde(default)]
    pub tool_bonuses: Vec<ToolBonus>,
    #[serde(default)]
    pub bonus_chance_pct: u32,
    #[serde(default)]
    pub bonus_item: Option<String>,
    pub harvest_text: String,
    #[serde(default)]
    pub bonus_text: String,
}
#[derive(Deserialize, Clone)]
pub(crate) struct ToolBonus {
    pub tool: String,
    pub bonus: usize,
}
#[derive(Deserialize, Clone)]
pub(super) struct Tier {
    pub name: String,
    pub requirements: BTreeMap<String, usize>,
    pub xp: i64,
    pub credits: u64,
    pub quest_points: u64,
    pub quest_name: Option<String>,
    pub unlock_summary: String,
    #[serde(default)]
    pub stage_title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub goals: Vec<quest::StageGoal>,
    #[serde(default)]
    pub locations: Vec<quest::StageLocation>,
}
#[derive(Deserialize, Clone)]
pub(super) struct Contract {
    pub name: String,
    pub requirements: BTreeMap<String, usize>,
    pub xp: i64,
    pub credits: u64,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub locations: Vec<quest::StageLocation>,
}

pub(crate) fn load(world: &World) -> Result<Catalog, String> {
    let path = world
        .get_resource::<crate::seed::AreaBlueprintDir>()
        .map(|d| {
            d.0.parent()
                .unwrap_or(&d.0)
                .join("savage-soul/foundry.json")
        })
        .unwrap_or_else(|| "data/savage-soul/foundry.json".into());
    let bytes = std::fs::read(path).map_err(|_| "Foundry data is unavailable.".to_string())?;
    serde_json::from_slice(&bytes).map_err(|_| "The foundry catalog needs repair.".into())
}

pub(crate) fn player_tier(world: &World, actor: Entity) -> u32 {
    world
        .get::<Character>(actor)
        .and_then(|c| c.game_state.get("foundry"))
        .and_then(|v| v.get("tier"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32
}

pub(crate) fn command(
    world: &mut World,
    actor: Entity,
    verb: &str,
    arg: &str,
) -> Result<(), String> {
    match verb {
        "gather" | "mine" | "chop" | "salvage" | "forage" => gather::gather_node(world, actor, arg),
        "workshop" | "milestones" => milestones::status(world, actor),
        "deliver" => milestones::deliver(world, actor, arg),
        "quest" | "quests" => quest::status(world, actor, arg),
        "accept" => quest::accept(world, actor, arg),
        _ => Err("Unknown foundry command.".into()),
    }
}

pub(super) fn emit_rigs_say(world: &mut World, rigs: Entity, text: impl Into<String>) {
    let living = world.get::<Creature>(rigs).is_some()
        && world.get::<InRoom>(rigs).is_some()
        && !world
            .get::<crate::savage_rules::SoulData>(rigs)
            .is_some_and(|s| s.is_incapacitated());
    if !living {
        return;
    }
    let Some(channel) = world
        .get_resource::<grim::ChannelRegistry>()
        .and_then(|r| r.get("say").cloned())
    else {
        return;
    };
    world.write_message(grim::ChannelMessage {
        origin: None,
        hidden_origin: false,
        channel,
        actor: rigs,
        text: text.into(),
    });
}

pub(crate) fn tick(world: &mut World) {
    let mut visits = world.remove_resource::<FoundryVisits>().unwrap_or_default();
    let present: Vec<_> = world
        .query_filtered::<(Entity, &InRoom), With<Player>>()
        .iter(world)
        .map(|(e, r)| (e, r.room))
        .collect();
    visits.0.retain(|e, _| present.iter().any(|(v, _)| v == e));
    for (actor, room) in present {
        if visits.0.get(&actor) == Some(&room) {
            continue;
        }
        if greet_new_hand(world, actor, room) {
            visits.0.insert(actor, room);
        } else {
            visits.0.remove(&actor);
        }
    }
    world.insert_resource(visits);
}

fn greet_new_hand(world: &mut World, actor: Entity, room: Entity) -> bool {
    if !world
        .get::<Room>(room)
        .is_some_and(|r| r.friendly_id == "foundry-concourse")
    {
        return true;
    }
    let Some(rigs_entity) = quest::rigs_entity(world, actor) else {
        return false;
    };
    let Some(soul) = world.get::<crate::savage_rules::SoulData>(actor) else {
        return true;
    };
    if soul.is_incapacitated() || crate::savage_soul::in_combat(world, actor) {
        return false;
    }
    let state = world
        .get::<Character>(actor)
        .and_then(|c| c.game_state.get("foundry"));
    let tier = state
        .and_then(|v| v.get("tier"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let accepted = state
        .and_then(|v| v.get("quest_accepted"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if accepted || tier > 0 {
        return true;
    }
    let _ = say(
        world,
        actor,
        "Foreman Rigs wipes grease from his hands and looks you over.".into(),
    );
    emit_rigs_say(
        world,
        rigs_entity,
        "You look steady enough to swing a prybar. Half this floor is dark and I could use some help getting the Powered Bench back online. Talk to me if you are looking for work.",
    );
    true
}

pub(crate) fn ask_rigs(world: &mut World, actor: Entity, topic: &str) -> Result<(), String> {
    quest::ask_rigs(world, actor, topic)
}

pub(crate) fn quest_note(world: &World, actor: Entity) -> Option<String> {
    quest::foundry_note(world, actor)
}

pub(super) fn mark_accepted_state(
    state: &mut HashMap<String, serde_json::Value>,
) -> Result<(), String> {
    let entry = state
        .entry("foundry".into())
        .or_insert_with(|| serde_json::json!({}));
    let obj = entry
        .as_object()
        .ok_or("Your Foundry quest record needs repair.")?;
    for key in ["tier", "contracts_completed"] {
        if let Some(v) = obj.get(key) {
            if v.as_u64().and_then(|n| u32::try_from(n).ok()).is_none() {
                return Err("Your Foundry quest record needs repair.".into());
            }
        }
    }
    let obj = entry
        .as_object_mut()
        .ok_or("Your Foundry quest record needs repair.")?;
    obj.insert("quest_accepted".into(), serde_json::json!(true));
    obj.entry("tier").or_insert(serde_json::json!(0));
    obj.entry("contracts_completed")
        .or_insert(serde_json::json!(0));
    Ok(())
}

pub(super) fn say(world: &mut World, actor: Entity, text: String) -> Result<(), String> {
    world.write_message(InfoMessage {
        target: actor,
        text,
    });
    Ok(())
}

pub(super) fn ready(world: &World, actor: Entity, verb: &str) -> Result<(), String> {
    let soul = world
        .get::<crate::savage_rules::SoulData>(actor)
        .ok_or("Your character record is unavailable.")?;
    if soul.is_incapacitated() {
        return Err(format!("You cannot {verb} in your current condition."));
    }
    if crate::savage_soul::in_combat(world, actor) {
        return Err(format!("Finish combat before you {verb}."));
    }
    Ok(())
}

pub(super) fn cooldown_left(ready_at: f64, now: f64) -> Option<f64> {
    (now < ready_at).then_some(ready_at - now)
}

pub(super) fn best_tool(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, grim::StoredObject)],
    node: &Node,
) -> (usize, Option<String>) {
    let mut best = 0;
    let mut used = None;
    for entry in &node.tool_bonuses {
        let carried = pack.iter().any(|(_, i)| {
            !crate::crafting::expired(i) && crate::crafting::matches_item(catalog, i, &entry.tool)
        });
        if carried && entry.bonus > best {
            best = entry.bonus;
            used = Some(entry.tool.clone());
        }
    }
    if used.is_none() {
        for req in &node.required_tools {
            let carried = pack.iter().any(|(_, i)| {
                !crate::crafting::expired(i) && crate::crafting::matches_item(catalog, i, req)
            });
            if carried {
                used = Some(req.clone());
                break;
            }
        }
    }
    (best, used)
}

pub(super) fn harvest_yield(base: usize, tool_bonus: usize, passive: bool) -> usize {
    base + tool_bonus + usize::from(passive)
}

pub(super) fn snapshot(world: &World, actor: Entity) -> Result<StoredCharacter, String> {
    let mut character = world
        .get::<Character>(actor)
        .ok_or("Character data is unavailable.")?
        .clone();
    if let Some(soul) = world.get::<crate::savage_rules::SoulData>(actor) {
        character.game_state.insert(
            "savage_soul".into(),
            serde_json::to_value(soul).map_err(|_| "Could not save character conditions.")?,
        );
    }
    Ok(StoredCharacter::from_components(
        world
            .get::<GrimName>(actor)
            .ok_or("Missing character name.")?,
        world.get::<Actor>(actor).ok_or("Missing character data.")?,
        &character,
    ))
}

pub(super) fn persist_delivery(
    world: &World,
    actor: Entity,
    character: &Character,
    soul: &crate::savage_rules::SoulData,
    pack: &[(Entity, StoredObject)],
    removed: &HashSet<Entity>,
) -> Result<(), String> {
    let mut saved_character = character.clone();
    saved_character.game_state.insert(
        "savage_soul".into(),
        serde_json::to_value(soul).map_err(|_| "Could not save character conditions.")?,
    );
    let mut saved = StoredCharacter::from_components(
        world
            .get::<GrimName>(actor)
            .ok_or("Missing character name.")?,
        world.get::<Actor>(actor).ok_or("Missing character data.")?,
        &saved_character,
    );
    saved.inventory = pack
        .iter()
        .filter(|(e, _)| !removed.contains(e))
        .map(|(_, o)| o.clone())
        .collect();
    crate::shop::persist(world, &saved)
        .map_err(|_| "Could not save delivery. Your items have not changed.".into())
}

pub(super) fn apply_delivery(
    world: &mut World,
    actor: Entity,
    mut character: Character,
    soul: crate::savage_rules::SoulData,
    removed: HashSet<Entity>,
) {
    character.game_state.insert(
        "savage_soul".into(),
        serde_json::to_value(&soul).expect("Could not save character conditions."),
    );
    world.entity_mut(actor).insert((character, soul));
    for entity in removed {
        world.despawn(entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grim::StoredObject;

    fn item(id: &str, name: &str) -> StoredObject {
        StoredObject {
            condition: None,
            name: name.into(),
            description: Vec::new(),
            keywords: vec![format!("craft:{id}")],
            room_description: String::new(),
        }
    }

    fn node() -> Node {
        Node {
            name: "rusted hull pile".into(),
            item: "scrap-iron".into(),
            base_yield: 1,
            cooldown_seconds: 15,
            required_tools: vec![],
            tool_bonuses: vec![
                ToolBonus {
                    tool: "plasma-cutter".into(),
                    bonus: 3,
                },
                ToolBonus {
                    tool: "salvage-prybar".into(),
                    bonus: 1,
                },
            ],
            bonus_chance_pct: 20,
            bonus_item: Some("copper-wire".into()),
            harvest_text: "You pry plates free from the rusted hull pile".into(),
            bonus_text: "Motherlode!".into(),
        }
    }

    #[test]
    fn harvest_yield_adds_tool_and_passive_bonuses() {
        assert_eq!(harvest_yield(1, 0, false), 1);
        assert_eq!(harvest_yield(1, 3, false), 4);
        assert_eq!(harvest_yield(1, 3, true), 5);
    }

    #[test]
    fn cooldown_reports_remaining_time() {
        assert_eq!(cooldown_left(15.0, 10.0), Some(5.0));
        assert_eq!(cooldown_left(15.0, 15.0), None);
        assert_eq!(cooldown_left(15.0, 16.0), None);
    }

    #[test]
    fn best_carried_tool_picks_highest_bonus() {
        let mut catalog = crate::crafting::Catalog::default();
        catalog.items.insert(
            "plasma-cutter".into(),
            item("plasma-cutter", "plasma cutter"),
        );
        catalog.items.insert(
            "salvage-prybar".into(),
            item("salvage-prybar", "salvage prybar"),
        );
        let pack = vec![
            (
                Entity::from_bits(1),
                item("salvage-prybar", "salvage prybar"),
            ),
            (Entity::from_bits(2), item("plasma-cutter", "plasma cutter")),
        ];
        let (bonus, tool) = best_tool(&catalog, &pack, &node());
        assert_eq!(bonus, 3);
        assert_eq!(tool.as_deref(), Some("plasma-cutter"));
        let pry_only = vec![(
            Entity::from_bits(1),
            item("salvage-prybar", "salvage prybar"),
        )];
        assert_eq!(best_tool(&catalog, &pry_only, &node()).0, 1);
    }

    #[test]
    fn harvest_reply_names_only_the_stronger_tool() {
        let mut catalog = crate::crafting::Catalog::default();
        catalog
            .items
            .insert("scrap-iron".into(), item("scrap-iron", "scrap iron"));
        catalog
            .items
            .insert("arc-welder".into(), item("arc-welder", "arc welder"));
        catalog.items.insert(
            "salvage-prybar".into(),
            item("salvage-prybar", "salvage prybar"),
        );
        let mut n = node();
        n.tool_bonuses = vec![
            ToolBonus {
                tool: "arc-welder".into(),
                bonus: 2,
            },
            ToolBonus {
                tool: "salvage-prybar".into(),
                bonus: 1,
            },
        ];
        let pack = vec![
            (
                Entity::from_bits(1),
                item("salvage-prybar", "salvage prybar"),
            ),
            (Entity::from_bits(2), item("arc-welder", "arc welder")),
        ];
        let (bonus, tool) = best_tool(&catalog, &pack, &n);
        assert_eq!(tool.as_deref(), Some("arc-welder"));
        let text = gather::harvest_reply(
            &n,
            &catalog,
            &pack,
            gather::HarvestReport {
                yielded: 3,
                tool,
                passive_tool: None,
                bonus_hit: false,
                bonus,
            },
        );
        assert!(text.contains("You use arc welder."), "{text}");
        assert!(!text.contains("salvage prybar"), "{text}");
        assert!(!text.contains("bare-handed"), "{text}");
    }

    fn catalog_with(ids: &[(&str, &str)]) -> crate::crafting::Catalog {
        let mut catalog = crate::crafting::Catalog::default();
        for (id, name) in ids {
            catalog.items.insert((*id).into(), item(id, name));
        }
        catalog
    }

    fn pack_of(ids: &[(&str, &str)]) -> Vec<(Entity, StoredObject)> {
        ids.iter()
            .enumerate()
            .map(|(n, (id, name))| (Entity::from_bits((n + 1) as u64), item(id, name)))
            .collect()
    }

    fn deep_node(
        required: &[&str],
        bonuses: &[(&str, usize)],
        harvest: &str,
        product: &str,
    ) -> Node {
        Node {
            name: harvest.into(),
            item: product.into(),
            base_yield: 1,
            cooldown_seconds: 18,
            required_tools: required.iter().map(|s| (*s).to_string()).collect(),
            tool_bonuses: bonuses
                .iter()
                .map(|(tool, bonus)| ToolBonus {
                    tool: (*tool).into(),
                    bonus: *bonus,
                })
                .collect(),
            bonus_chance_pct: 0,
            bonus_item: None,
            harvest_text: harvest.into(),
            bonus_text: String::new(),
        }
    }

    fn reply_for(
        node: &Node,
        catalog: &crate::crafting::Catalog,
        pack: &[(Entity, StoredObject)],
        passive: Option<&str>,
    ) -> String {
        let (bonus, tool) = best_tool(catalog, pack, node);
        gather::harvest_reply(
            node,
            catalog,
            pack,
            gather::HarvestReport {
                yielded: harvest_yield(node.base_yield, bonus, passive.is_some()),
                tool,
                passive_tool: passive,
                bonus_hit: false,
                bonus,
            },
        )
    }

    #[test]
    fn deep_nodes_name_the_required_tool() {
        let catalog = catalog_with(&[
            ("titanium-ore", "titanium ore"),
            ("iron-pickaxe", "iron pickaxe"),
            ("power-drill", "power drill"),
            ("plasma-cutter", "plasma cutter"),
            ("power-cell", "power cell"),
            ("soldering-iron", "soldering iron"),
            ("arc-welder", "arc welder"),
            ("flux-crystal", "flux crystal"),
            ("auto-extractor-rig", "auto-extractor rig"),
            ("scrap-iron", "scrap iron"),
        ]);
        let titanium = deep_node(
            &["iron-pickaxe", "power-drill", "plasma-cutter"],
            &[("plasma-cutter", 2), ("power-drill", 1)],
            "You carve heavy ore from the titanium outcrop",
            "titanium-ore",
        );
        let pick = pack_of(&[("iron-pickaxe", "iron pickaxe")]);
        let (bonus, tool) = best_tool(&catalog, &pick, &titanium);
        assert_eq!(bonus, 0);
        assert_eq!(tool.as_deref(), Some("iron-pickaxe"));
        let text = reply_for(&titanium, &catalog, &pick, None);
        assert!(text.contains("You use iron pickaxe."), "{text}");
        assert!(!text.contains("bare-handed"), "{text}");
        let pick_rig = pack_of(&[
            ("iron-pickaxe", "iron pickaxe"),
            ("auto-extractor-rig", "auto-extractor rig"),
        ]);
        let text = reply_for(&titanium, &catalog, &pick_rig, Some("auto-extractor-rig"));
        assert!(
            text.contains("You use iron pickaxe. Your auto-extractor rig adds 1 yield."),
            "{text}"
        );
        assert!(!text.contains("bare-handed"), "{text}");

        let capacitor = deep_node(
            &["soldering-iron", "arc-welder", "plasma-cutter"],
            &[("plasma-cutter", 2), ("arc-welder", 1)],
            "You pull a charged cell from the capacitor bank",
            "power-cell",
        );
        let iron = pack_of(&[("soldering-iron", "soldering iron")]);
        let text = reply_for(&capacitor, &catalog, &iron, None);
        assert!(text.contains("You use soldering iron."), "{text}");
        assert!(!text.contains("bare-handed"), "{text}");

        let conduit = deep_node(
            &["power-drill", "plasma-cutter"],
            &[("plasma-cutter", 2)],
            "You extract a glowing crystal from the overcharged conduit",
            "flux-crystal",
        );
        let drill = pack_of(&[("power-drill", "power drill")]);
        let text = reply_for(&conduit, &catalog, &drill, None);
        assert!(text.contains("You use power drill."), "{text}");
        assert!(!text.contains("bare-handed"), "{text}");
    }

    #[test]
    fn outer_node_bare_handed_with_auto_extractor() {
        let catalog = catalog_with(&[
            ("scrap-iron", "scrap iron"),
            ("auto-extractor-rig", "auto-extractor rig"),
        ]);
        let pack = pack_of(&[("auto-extractor-rig", "auto-extractor rig")]);
        let text = reply_for(&node(), &catalog, &pack, Some("auto-extractor-rig"));
        assert!(
            text.contains("You gather bare-handed. Your auto-extractor rig adds 1 yield."),
            "{text}"
        );
    }

    fn character() -> Character {
        Character {
            credits: 0,
            id: grim::GrimId::new(),
            account_id: grim::GrimId::new(),
            created_at: chrono::Utc::now(),
            last_room: None,
            roles: Vec::new(),
            class: String::new(),
            title: None,
            restrings: HashMap::new(),
            config: HashMap::new(),
            game_state: HashMap::new(),
        }
    }

    #[test]
    fn apply_delivery_writes_rewarded_soul_into_game_state() {
        let mut world = World::new();
        let mut character = character();
        let old = crate::savage_rules::SoulData {
            total_xp: 10,
            ..Default::default()
        };
        character
            .game_state
            .insert("savage_soul".into(), serde_json::to_value(&old).unwrap());
        let actor = world.spawn(character.clone()).id();
        let rewarded = crate::savage_rules::SoulData {
            total_xp: 260,
            ..Default::default()
        };
        apply_delivery(
            &mut world,
            actor,
            character,
            rewarded.clone(),
            HashSet::new(),
        );
        let saved = world.get::<Character>(actor).unwrap();
        assert_eq!(
            saved.game_state["savage_soul"]["total_xp"],
            rewarded.total_xp
        );
        assert_eq!(
            world
                .get::<crate::savage_rules::SoulData>(actor)
                .unwrap()
                .total_xp,
            rewarded.total_xp
        );
    }

    #[test]
    fn pre_pr_foundry_json_deserializes_without_quest_fields() {
        let json = r#"{
          "passive_bonus_tool": "auto-extractor-rig",
          "nodes": {},
          "tiers": [{
            "name": "Powered Bench",
            "requirements": {},
            "xp": 250,
            "credits": 300,
            "quest_points": 5,
            "quest_name": null,
            "unlock_summary": "Unlocks Tier 1 recipes."
          }],
          "contract": {
            "name": "Foundry Supply Shipment",
            "requirements": {},
            "xp": 150,
            "credits": 600
          }
        }"#;
        let catalog: Catalog = serde_json::from_str(json).unwrap();
        assert_eq!(catalog.quest.title, "Rebuild the Southfield Foundry");
        assert!(catalog.tiers[0].stage_title.is_empty());
        assert!(catalog.tiers[0].summary.is_empty());
        assert!(catalog.tiers[0].goals.is_empty());
        assert!(catalog.tiers[0].locations.is_empty());
        assert!(catalog.contract.summary.is_empty());
        assert!(catalog.contract.locations.is_empty());
    }

    #[test]
    fn mark_accepted_rejects_malformed_counters() {
        let cases = [
            serde_json::json!({"tier": "2", "contracts_completed": -1}),
            serde_json::json!({"tier": 1.5, "contracts_completed": 0}),
            serde_json::json!({"tier": 0, "contracts_completed": 1.5}),
            serde_json::json!({"tier": (u32::MAX as u64) + 1, "contracts_completed": 0}),
            serde_json::json!({"tier": 0, "contracts_completed": (u32::MAX as u64) + 1}),
        ];
        for foundry in cases {
            let mut state = HashMap::new();
            state.insert("foundry".into(), foundry.clone());
            assert_eq!(
                mark_accepted_state(&mut state).unwrap_err(),
                "Your Foundry quest record needs repair."
            );
            assert!(state["foundry"].get("quest_accepted").is_none());
            assert_eq!(state["foundry"], foundry);
        }
    }
}
