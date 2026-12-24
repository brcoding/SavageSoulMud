//! Foundry quest accept, log, and Foreman Rigs advice.
pub(super) use super::cards::{contract_card, location_block, stage_card};
use super::*;
use grim::{Character, Creature, InRoom};
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub(crate) struct QuestMeta {
    pub title: String,
    #[allow(dead_code)]
    pub giver_location: String,
    #[allow(dead_code)]
    pub intro: String,
}
impl Default for QuestMeta {
    fn default() -> Self {
        Self {
            title: "Rebuild the Southfield Foundry".into(),
            giver_location:
                "Foreman Rigs in Foundry Concourse (west from East Southfield, through Foundry Gate)"
                    .into(),
            intro: "Foreman Rigs in Foundry Concourse needs a reliable hand to restore the Southfield Foundry Works. Talk to him to start, then gather salvage, craft parts, and deliver each stage at the HUB Milestone Console.".into(),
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

fn hand_off(world: &mut World, actor: Entity, tier: u32) -> Result<(), String> {
    let Some(rigs) = rigs_entity(world, actor) else {
        return Err("Foreman Rigs is not here.".into());
    };
    say(
        world,
        actor,
        "Foreman Rigs nods and hands you a battered work slip.".into(),
    )?;
    let text: String = if tier == 0 {
        "Good. Start by getting the Powered Bench back online. Read the work slip for the parts and yard directions, and check Quartermaster Wren south in the Supply Crib if you need starter tools.".into()
    } else {
        "Read your work slip for the parts list and yard directions.".into()
    };
    super::emit_rigs_say(world, rigs, text);
    Ok(())
}

pub(super) fn accept(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    ready(world, actor, "accept")?;
    let key = arg.trim().to_ascii_lowercase();
    if !matches!(
        key.as_str(),
        "" | "quest" | "foundry" | "foundry quest" | "contract" | "job" | "work" | "help"
    ) {
        return Err("Use accept, accept quest, or accept foundry.".into());
    }
    if !at_rigs(world, actor) {
        return Err("Foreman Rigs handles new hands in the Foundry Concourse (west of East Southfield, through Foundry Gate). Head there and talk to him.".into());
    }
    let foundry = load(world)?;
    let (tier, _, accepted) = progress(world, actor);
    if !accepted && (tier as usize) < foundry.tiers.len() {
        stage_card(world, actor, &foundry, tier, true)?;
        super::slip::persist_accept(world, actor)?;
        return hand_off(world, actor, tier);
    }
    if (accepted || tier > 0) && super::slip::ensure_work_slip(world, actor)? {
        let _ = say(
            world,
            actor,
            "Foreman Rigs pulls a fresh work slip from his clipboard and hands it to you.".into(),
        );
    }
    status(world, actor, "")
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
        text.push_str(
            "\nAvailable Lead: Foreman Rigs in Foundry Concourse (west of East Southfield, through Foundry Gate) is looking for help getting the Foundry back online. Talk to him there.",
        );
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
    let Some(rigs) = rigs_entity(world, actor) else {
        return Err("Foreman Rigs is not here.".into());
    };
    let foundry = load(world)?;
    let (tier, _, accepted) = progress(world, actor);
    if !accepted && tier == 0 {
        ready(world, actor, "accept")?;
        stage_card(world, actor, &foundry, 0, true)?;
        super::slip::persist_accept(world, actor)?;
        return hand_off(world, actor, 0);
    }
    if accepted || tier > 0 {
        if super::slip::ensure_work_slip(world, actor)? {
            let _ = say(
                world,
                actor,
                "Foreman Rigs pulls a fresh work slip from his clipboard and hands it to you."
                    .into(),
            );
        }
        if (tier as usize) < foundry.tiers.len() {
            let stage = &foundry.tiers[tier as usize];
            if has_all_requirements(world, actor, stage) {
                let _ = say(
                    world,
                    actor,
                    "Foreman Rigs glances at your pack and grins.".into(),
                );
                super::emit_rigs_say(
                    world,
                    rigs,
                    format!(
                        "Looks like you have everything for {}. Step up to the HUB console right here and use deliver.",
                        stage_label(stage)
                    ),
                );
                return Ok(());
            }
            let summary = strip_markup(stage.summary.trim());
            let summary = summary.trim();
            let text = if !summary.is_empty() {
                format!("{summary} Read your work slip for the parts list and yard directions.")
            } else {
                "Read your work slip for the parts list and yard directions.".into()
            };
            super::emit_rigs_say(world, rigs, text);
            return Ok(());
        }
        super::emit_rigs_say(
            world,
            rigs,
            format!(
                "The works are running. Bring the next {} when you can, or read your work slip for the list.",
                foundry.contract.name
            ),
        );
        return Ok(());
    }
    Ok(())
}

pub(super) fn stage_label(stage: &Tier) -> &str {
    let title = stage.stage_title.trim();
    if title.is_empty() {
        &stage.name
    } else {
        title
    }
}

fn is_brace_code(c: char) -> bool {
    matches!(
        c,
        'x' | 'X' | '9' | '1'
            ..='8'
                | 'k'
                | 'r'
                | 'g'
                | 'y'
                | 'b'
                | 'm'
                | 'c'
                | 'w'
                | 'K'
                | 'R'
                | 'G'
                | 'Y'
                | 'B'
                | 'M'
                | 'C'
                | 'W'
                | '!'
                | '@'
                | '#'
                | '%'
                | '^'
                | '&'
                | '*'
    )
}

fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' => match chars.next() {
                None => out.push('{'),
                Some('{') => out.push('{'),
                Some(c) if is_brace_code(c) => {}
                Some(c) => {
                    out.push('{');
                    out.push(c);
                }
            },
            '@' => match chars.next() {
                None => out.push('@'),
                Some('@') => out.push('@'),
                Some('r' | 'R') => {}
                Some(c @ ('x' | 'X' | 'b' | 'B')) => {
                    let mut hex = String::new();
                    while hex.len() < 3 {
                        match chars.peek() {
                            Some(d) if d.is_ascii_hexdigit() => {
                                hex.push(*d);
                                chars.next();
                            }
                            _ => break,
                        }
                    }
                    if hex.len() != 3 {
                        out.push('@');
                        out.push(c);
                        out.push_str(&hex);
                    }
                }
                Some(c) => {
                    out.push('@');
                    out.push(c);
                }
            },
            c => out.push(c),
        }
    }
    out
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

pub(super) fn progress(world: &World, actor: Entity) -> (u32, u32, bool) {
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

pub(super) fn rigs_entity(world: &mut World, actor: Entity) -> Option<Entity> {
    let room = world.get::<InRoom>(actor).map(|r| r.room)?;
    world
        .query_filtered::<(Entity, &GrimName, &InRoom, &crate::savage_rules::SoulData), With<Creature>>()
        .iter(world)
        .find_map(|(e, n, loc, s)| {
            (loc.room == room
                && n.0.eq_ignore_ascii_case("Foreman Rigs")
                && !s.is_incapacitated())
            .then_some(e)
        })
}

pub(super) fn at_rigs(world: &mut World, actor: Entity) -> bool {
    rigs_entity(world, actor).is_some()
}

fn has_all_requirements(world: &mut World, actor: Entity, stage: &Tier) -> bool {
    let Ok(catalog) = crate::crafting::load(world) else {
        return false;
    };
    let pack = crate::shop::held(world, actor);
    let (weapon, armor, token) = super::cards::equipped_names(world, actor);
    stage.requirements.iter().all(|(id, need)| {
        super::cards::count_item(&catalog, &pack, &weapon, &armor, &token, id, true) >= *need
    })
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
        let padded = Tier {
            name: "Powered Bench".into(),
            requirements: Default::default(),
            xp: 1,
            credits: 1,
            quest_points: 1,
            quest_name: None,
            unlock_summary: String::new(),
            stage_title: "\nStage 1 of 3: Powered Bench\n".into(),
            summary: String::new(),
            goals: Vec::new(),
            locations: Vec::new(),
        };
        assert_eq!(stage_label(&padded), "Stage 1 of 3: Powered Bench");
    }

    #[test]
    fn strip_markup_drops_color_codes() {
        assert_eq!(
            strip_markup("{WGather yard salvage{x at the {bHUB console{x."),
            "Gather yard salvage at the HUB console."
        );
        assert_eq!(strip_markup("@xf00Hi@r"), "Hi");
        assert_eq!(strip_markup("@b0a0Hi@R"), "Hi");
        assert_eq!(strip_markup("{{Wliteral"), "{Wliteral");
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
        world.spawn((
            Creature,
            GrimName("Foreman Rigs".into()),
            crate::savage_rules::SoulData::default(),
            InRoom { room },
        ));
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
