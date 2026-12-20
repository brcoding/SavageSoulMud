//! Foundry quest board, accept, log, and Foreman Rigs advice.
use super::*;
use grim::components::Keywords;
use grim::events::{Command, EngineCommand};
use grim::{Character, InRoom, StoredObject};
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub(crate) struct QuestMeta {
    pub title: String,
    pub giver_location: String,
    pub intro: String,
}
impl Default for QuestMeta {
    fn default() -> Self {
        Self {
            title: "Rebuild the Southfield Foundry".into(),
            giver_location:
                "Foundry Gate (west of East Southfield) or Foreman Rigs in Foundry Concourse".into(),
            intro: "Foreman Rigs needs a reliable hand to restore the Southfield Foundry Works across three stages. Gather raw salvage from the yards and quarry, craft parts at the workstations, and deliver each stage at the HUB Milestone Console in Foundry Concourse.".into(),
        }
    }
}
#[derive(Deserialize, Clone)]
pub(crate) struct StageGoal {
    pub text: String,
    pub location: String,
    pub check: GoalCheck,
}
#[derive(Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum GoalCheck {
    CarriedAny { items: Vec<String> },
    Deliverable { item: String, count: usize },
}
#[derive(Deserialize, Clone)]
pub(crate) struct StageLocation {
    pub place: String,
    pub directions: String,
    pub details: String,
}

pub(super) fn read_board(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    if !room_has(world, actor, "foundry:board") {
        world.write_message(EngineCommand {
            client: actor,
            command: Command::Look {
                target: Some(arg.into()),
            },
        });
        return Ok(());
    }
    if world
        .get::<crate::savage_rules::SoulData>(actor)
        .is_some_and(|s| s.vision_penalty > 0)
    {
        return Err("It is too dark for that. Bring a light or use night vision.".into());
    }
    let foundry = load(world)?;
    let (tier, _, accepted) = progress(world, actor);
    let mut text = format!(
        "{}\n{}\nGiver: {}\nLoop: gather scrap, Craft parts at the workshop, Reduce corpses, then Deliver at the HUB console.\n",
        foundry.quest.title, foundry.quest.intro, foundry.quest.giver_location
    );
    if accepted || tier > 0 {
        text.push_str(&live_card(world, actor, &foundry, tier)?);
    } else {
        text.push_str(&stage_card(world, actor, &foundry, 0, false)?);
        text.push_str("\nUse accept here (or ask rigs west in Foundry Concourse) to start this quest. Use quests anytime to view your goals and locations.");
    }
    say(world, actor, text)
}

pub(super) fn accept(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    ready(world, actor, "accept")?;
    let key = arg.trim().to_ascii_lowercase();
    if !matches!(
        key.as_str(),
        "" | "quest" | "foundry" | "foundry quest" | "contract" | "job" | "board"
    ) {
        return Err("Use accept, accept quest, or accept foundry.".into());
    }
    if !at_giver(world, actor) {
        return Err("Visit the notice board at Foundry Gate (west of East Southfield) or Foreman Rigs in Foundry Concourse.".into());
    }
    let foundry = load(world)?;
    let (tier, _, accepted) = progress(world, actor);
    if accepted || tier as usize >= foundry.tiers.len() {
        return status(world, actor, "");
    }
    let card = stage_card(world, actor, &foundry, tier, true)?;
    super::persist_accept(world, actor)?;
    say(
        world,
        actor,
        format!("Quest accepted: {}.\n{card}", foundry.quest.title),
    )
}

pub(super) fn status(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    if arg.trim().eq_ignore_ascii_case("accept") {
        return accept(world, actor, "");
    }
    let foundry = load(world)?;
    let (tier, contracts, accepted) = progress(world, actor);
    let mut text = String::from("Quest Log");
    if (tier as usize) < foundry.tiers.len() && (accepted || tier > 0) {
        let stage = &foundry.tiers[tier as usize];
        text.push_str(&format!(
            "\nActive Quest: {}, {}\n",
            foundry.quest.title,
            stage_label(stage)
        ));
        text.push_str(&stage_card(world, actor, &foundry, tier, true)?);
    } else if (tier as usize) < foundry.tiers.len() {
        text.push_str(&format!(
            "\nAvailable Quest: {}\nGo west from East Southfield to Foundry Gate, read board, and use accept. Or visit Foreman Rigs in Foundry Concourse.",
            foundry.quest.title
        ));
    } else {
        text.push_str(&format!(
            "\nRepeatable Contract: {} (completed {contracts})",
            foundry.contract.name
        ));
        text.push_str(&contract_card(world, actor, &foundry)?);
    }
    text.push_str("\nCompleted Quests: ");
    text.push_str(&completed(world, actor));
    say(world, actor, text)
}

pub(super) fn ask_rigs(world: &mut World, actor: Entity, _topic: &str) -> Result<(), String> {
    let foundry = load(world)?;
    let (tier, _, accepted) = progress(world, actor);
    let mut text = String::from("Foreman Rigs says, ");
    if (tier as usize) >= foundry.tiers.len() {
        text.push_str(&format!(
            "\"The works are running. Bring the next {} when you can.\"",
            foundry.contract.name
        ));
        text.push_str(&contract_card(world, actor, &foundry)?);
    } else {
        let summary = &foundry.tiers[tier as usize].summary;
        if !summary.is_empty() {
            text.push_str(&format!("\"{summary}\"\n"));
        }
        text.push_str(&stage_card(
            world,
            actor,
            &foundry,
            tier,
            accepted || tier > 0,
        )?);
        if !accepted && tier == 0 {
            text.push_str(
                "\nRun accept right here in Foundry Concourse to start tracking it in quests.",
            );
        }
    }
    say(world, actor, text)
}

pub(super) fn location_block(locations: &[StageLocation]) -> String {
    if locations.is_empty() {
        return String::new();
    }
    let mut text = String::from("\nLocations:");
    for loc in locations {
        text.push_str(&format!(
            "\n{} ({}): {}",
            loc.place, loc.directions, loc.details
        ));
    }
    text
}

pub(super) fn stage_label(stage: &Tier) -> &str {
    if stage.stage_title.is_empty() {
        &stage.name
    } else {
        &stage.stage_title
    }
}

pub(super) fn foundry_note(world: &World, actor: Entity) -> Option<String> {
    let (tier, _, accepted) = progress(world, actor);
    let foundry = load(world).ok()?;
    if !(accepted || tier > 0) || tier as usize >= foundry.tiers.len() {
        return None;
    }
    let title = stage_label(foundry.tiers.get(tier as usize)?);
    Some(format!(
        "Active Foundry quest: {title}. Use quests for goals and locations."
    ))
}

fn live_card(
    world: &mut World,
    actor: Entity,
    foundry: &Catalog,
    tier: u32,
) -> Result<String, String> {
    if (tier as usize) < foundry.tiers.len() {
        stage_card(world, actor, foundry, tier, true)
    } else {
        let mut text = format!("Repeatable Contract: {}", foundry.contract.name);
        if !foundry.contract.summary.is_empty() {
            text.push('\n');
            text.push_str(&foundry.contract.summary);
        }
        text.push_str(&contract_card(world, actor, foundry)?);
        Ok(text)
    }
}

fn stage_card(
    world: &mut World,
    actor: Entity,
    foundry: &Catalog,
    tier: u32,
    live: bool,
) -> Result<String, String> {
    let stage = foundry
        .tiers
        .get(tier as usize)
        .ok_or("No further milestone.")?;
    let catalog = crate::crafting::load(world)?;
    let pack = crate::shop::held(world, actor);
    let (weapon, armor) = equipped_names(world, actor);
    let mut text = stage_label(stage).to_string();
    if !stage.summary.is_empty() {
        text.push('\n');
        text.push_str(&stage.summary);
    }
    if stage.goals.is_empty() {
        for (id, need) in &stage.requirements {
            let name = crate::crafting::display(&catalog, id);
            text.push('\n');
            if live {
                let have = count_item(&catalog, &pack, &weapon, &armor, id, true);
                text.push_str(&format!("[{have}/{need}] {name}"));
            } else {
                text.push_str(&format!("[ ] {need} {name}"));
            }
        }
    } else {
        for goal in &stage.goals {
            text.push('\n');
            text.push_str(&goal_line(&catalog, &pack, &weapon, &armor, goal, live));
            if !goal.location.is_empty() {
                text.push_str(&format!("\n  {}", goal.location));
            }
        }
    }
    text.push_str(&location_block(&stage.locations));
    text.push_str(&format!(
        "\nRewards: {} XP, {} credits, {} quest points.\n{}\nTurn in at the HUB Milestone Console in Foundry Concourse, then deliver.",
        stage.xp, stage.credits, stage.quest_points, stage.unlock_summary
    ));
    Ok(text)
}

fn contract_card(world: &mut World, actor: Entity, foundry: &Catalog) -> Result<String, String> {
    let catalog = crate::crafting::load(world)?;
    let pack = crate::shop::held(world, actor);
    let (weapon, armor) = equipped_names(world, actor);
    let mut text = String::new();
    if !foundry.contract.summary.is_empty() {
        text.push('\n');
        text.push_str(&foundry.contract.summary);
    }
    for (id, need) in &foundry.contract.requirements {
        let have = count_item(&catalog, &pack, &weapon, &armor, id, true);
        text.push_str(&format!(
            "\n[{have}/{need}] {}",
            crate::crafting::display(&catalog, id)
        ));
    }
    text.push_str(&location_block(&foundry.contract.locations));
    text.push_str(&format!(
        "\nRewards: {} XP, {} credits.\nTurn in at the HUB Milestone Console in Foundry Concourse, then deliver.",
        foundry.contract.xp, foundry.contract.credits
    ));
    Ok(text)
}

fn goal_line(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    weapon: &str,
    armor: &str,
    goal: &StageGoal,
    live: bool,
) -> String {
    if !live {
        return format!("[ ] {}", goal.text);
    }
    match &goal.check {
        GoalCheck::CarriedAny { items } => {
            let done = items
                .iter()
                .any(|id| count_item(catalog, pack, weapon, armor, id, false) > 0);
            format!("[{}] {}", if done { "x" } else { " " }, goal.text)
        }
        GoalCheck::Deliverable { item, count } => {
            let have = count_item(catalog, pack, weapon, armor, item, true);
            format!("[{have}/{count}] {}", goal.text)
        }
    }
}

fn count_item(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    weapon: &str,
    armor: &str,
    id: &str,
    skip_equipped: bool,
) -> usize {
    pack.iter()
        .filter(|(_, i)| {
            !crate::crafting::expired(i)
                && crate::crafting::matches_item(catalog, i, id)
                && !(skip_equipped
                    && ((!weapon.is_empty() && i.name.eq_ignore_ascii_case(weapon))
                        || (!armor.is_empty() && i.name.eq_ignore_ascii_case(armor))))
        })
        .count()
}

fn equipped_names(world: &World, actor: Entity) -> (String, String) {
    world
        .get::<crate::savage_rules::SoulData>(actor)
        .map(|s| (s.weapon.clone(), s.armor.clone()))
        .unwrap_or_default()
}

fn completed(world: &World, actor: Entity) -> String {
    let character = world.get::<Character>(actor);
    let names = character
        .and_then(|c| c.game_state.get("quests"))
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "None".into());
    let points = character
        .and_then(|c| c.game_state.get("quest_points"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    format!("{names}\nQuest points: {points}")
}

fn progress(world: &World, actor: Entity) -> (u32, u32, bool) {
    let state = world
        .get::<Character>(actor)
        .and_then(|c| c.game_state.get("foundry"));
    let num = |k: &str| {
        state
            .and_then(|v| v.get(k))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32
    };
    let accepted = state
        .and_then(|v| v.get("quest_accepted"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    (num("tier"), num("contracts_completed"), accepted)
}

fn at_giver(world: &mut World, actor: Entity) -> bool {
    if room_has(world, actor, "foundry:board") || room_has(world, actor, "foundry:hub") {
        return true;
    }
    let Some(room) = world.get::<InRoom>(actor).map(|r| r.room) else {
        return false;
    };
    world
        .query::<(&GrimName, &InRoom)>()
        .iter(world)
        .any(|(n, loc)| loc.room == room && n.0.eq_ignore_ascii_case("Foreman Rigs"))
}

fn room_has(world: &mut World, actor: Entity, key: &str) -> bool {
    let Some(room) = world.get::<InRoom>(actor).map(|r| r.room) else {
        return false;
    };
    world
        .query::<(&Keywords, &InRoom)>()
        .iter(world)
        .any(|(k, loc)| loc.room == room && k.0.iter().any(|item| item == key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_check_deserializes_tagged_kinds() {
        let any: GoalCheck =
            serde_json::from_str(r#"{"kind":"carried_any","items":["salvage-prybar"]}"#).unwrap();
        assert!(matches!(any, GoalCheck::CarriedAny { items } if items == ["salvage-prybar"]));
        let need: GoalCheck =
            serde_json::from_str(r#"{"kind":"deliverable","item":"iron-plate","count":4}"#)
                .unwrap();
        assert!(matches!(
            need,
            GoalCheck::Deliverable { item, count } if item == "iron-plate" && count == 4
        ));
    }

    #[test]
    fn mark_accepted_preserves_tier_and_contracts() {
        let mut character = Character {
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
        };
        character.game_state.insert(
            "foundry".into(),
            serde_json::json!({"tier": 1, "contracts_completed": 2}),
        );
        super::super::mark_accepted_state(&mut character.game_state).unwrap();
        assert_eq!(character.game_state["foundry"]["quest_accepted"], true);
        assert_eq!(character.game_state["foundry"]["tier"], 1);
        assert_eq!(character.game_state["foundry"]["contracts_completed"], 2);
    }

    #[test]
    fn mark_accepted_rejects_non_object_foundry() {
        let mut state = HashMap::new();
        state.insert("foundry".into(), serde_json::json!("broken"));
        assert_eq!(
            super::super::mark_accepted_state(&mut state).unwrap_err(),
            "Your Foundry quest record needs repair."
        );
    }

    #[test]
    fn location_block_omits_header_when_empty() {
        assert_eq!(location_block(&[]), "");
        assert!(location_block(&[StageLocation {
            place: "Yard".into(),
            directions: "north".into(),
            details: "Scrap.".into(),
        }])
        .contains("Locations:"));
    }

    #[test]
    fn stage_label_falls_back_to_tier_name() {
        let named = Tier {
            name: "Powered Bench".into(),
            requirements: Default::default(),
            xp: 1,
            credits: 1,
            quest_points: 1,
            quest_name: None,
            unlock_summary: String::new(),
            stage_title: String::new(),
            summary: String::new(),
            goals: Vec::new(),
            locations: Vec::new(),
        };
        assert_eq!(stage_label(&named), "Powered Bench");
    }

    #[test]
    fn accept_does_not_persist_when_crafting_json_fails() {
        let dir = std::env::temp_dir().join(format!(
            "foundry-accept-{}-{}",
            std::process::id(),
            grim::GrimId::new()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("areas")).unwrap();
        std::fs::create_dir_all(dir.join("savage-soul")).unwrap();
        std::fs::write(
            dir.join("savage-soul/foundry.json"),
            r#"{
              "passive_bonus_tool": "auto-extractor-rig",
              "nodes": {},
              "tiers": [{
                "name": "Powered Bench",
                "requirements": {},
                "xp": 1,
                "credits": 1,
                "quest_points": 1,
                "quest_name": null,
                "unlock_summary": "Unlocks recipes."
              }],
              "contract": {
                "name": "Foundry Supply Shipment",
                "requirements": {},
                "xp": 1,
                "credits": 1
              }
            }"#,
        )
        .unwrap();
        std::fs::write(dir.join("savage-soul/crafting.json"), "{not json").unwrap();

        let mut world = World::new();
        world.init_resource::<Messages<grim::events::InfoMessage>>();
        world.insert_resource(crate::seed::AreaBlueprintDir(dir.join("areas")));
        world.insert_resource(grim::plugins::PersistenceConfig { dir: dir.clone() });
        let room = world.spawn_empty().id();
        world.spawn((Keywords(vec!["foundry:board".into()]), InRoom { room }));
        let actor = world
            .spawn((
                GrimName("Failer".into()),
                Actor {
                    race: "human".into(),
                    level: 1,
                    gender: grim::Gender::Neutral,
                },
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
                },
                crate::savage_rules::SoulData::default(),
                InRoom { room },
            ))
            .id();

        let err = accept(&mut world, actor, "").unwrap_err();
        assert!(
            err.contains("crafting catalog") || err.contains("Crafting recipes"),
            "{err}"
        );
        let live = world.get::<Character>(actor).unwrap();
        assert!(live
            .game_state
            .get("foundry")
            .and_then(|v| v.get("quest_accepted"))
            .is_none());
        let saved = dir.join("characters").join("Failer.json");
        assert!(!saved.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_card_falls_back_to_requirements_when_goals_empty() {
        let dir = std::env::temp_dir().join(format!(
            "foundry-stage-{}-{}",
            std::process::id(),
            grim::GrimId::new()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("areas")).unwrap();
        std::fs::create_dir_all(dir.join("savage-soul")).unwrap();
        std::fs::write(
            dir.join("savage-soul/foundry.json"),
            r#"{
              "passive_bonus_tool": "auto-extractor-rig",
              "nodes": {},
              "tiers": [{
                "name": "Powered Bench",
                "requirements": {"iron-plate": 4},
                "xp": 1,
                "credits": 1,
                "quest_points": 1,
                "quest_name": null,
                "unlock_summary": "Unlocks recipes."
              }],
              "contract": {
                "name": "Foundry Supply Shipment",
                "requirements": {},
                "xp": 1,
                "credits": 1
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("savage-soul/crafting.json"),
            r#"{"items":{"iron-plate":{"name":"iron plate","description":[],"keywords":["craft:iron-plate"],"room_description":""}}}"#,
        )
        .unwrap();

        let mut world = World::new();
        world.insert_resource(crate::seed::AreaBlueprintDir(dir.join("areas")));
        let actor = world.spawn_empty().id();
        let foundry = load(&world).unwrap();
        assert!(foundry.tiers[0].goals.is_empty());
        let preview = stage_card(&mut world, actor, &foundry, 0, false).unwrap();
        assert!(preview.contains("[ ] 4 iron plate"), "{preview}");
        let live = stage_card(&mut world, actor, &foundry, 0, true).unwrap();
        assert!(live.contains("[0/4] iron plate"), "{live}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
