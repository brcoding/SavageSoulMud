//! Foundry milestone status and hub delivery.
use super::*;
use grim::components::Keywords;
use grim::{Character, InRoom, StoredObject};
use std::collections::HashSet;

pub(super) fn status(world: &mut World, actor: Entity) -> Result<(), String> {
    let foundry = load(world)?;
    let catalog = crate::crafting::load(world)?;
    let (tier, contracts) = progress(world, actor);
    let pack = crate::shop::held(world, actor);
    let (weapon, armor, token) = equipped_names(world, actor);
    let mut text = format!("Foundry Tier {tier}.");
    if tier > 0 {
        let done = foundry
            .tiers
            .iter()
            .take(tier as usize)
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        text.push_str(&format!(" Completed: {done}."));
    }
    if (tier as usize) < foundry.tiers.len() {
        let next = &foundry.tiers[tier as usize];
        text.push_str(&format!("\nNext: {}.", next.name));
        text.push_str(&checklist(
            &catalog,
            &pack,
            &next.requirements,
            &weapon,
            &armor,
            &token,
        ));
        text.push_str(&format!(
            "\n{{MRewards{{x: {{W{}{{x XP, {{W{}{{x credits, {{W{}{{x quest points.\n{}",
            next.xp, next.credits, next.quest_points, next.unlock_summary
        ));
    } else {
        text.push_str(&format!(
            "\nRepeatable contract: {} (completed {contracts}).",
            foundry.contract.name
        ));
        text.push_str(&checklist(
            &catalog,
            &pack,
            &foundry.contract.requirements,
            &weapon,
            &armor,
            &token,
        ));
        text.push_str(&format!(
            "\n{{MRewards{{x: {{W{}{{x XP, {{W{}{{x credits.",
            foundry.contract.xp, foundry.contract.credits
        ));
    }
    text.push_str(
        "\nVisit the {{yHUB Milestone Console{{x in {{bFoundry Concourse{{x and run deliver when ready.",
    );
    if (tier as usize) < foundry.tiers.len() {
        text.push_str(&super::quest::location_block(
            &foundry.tiers[tier as usize].locations,
        ));
    } else {
        text.push_str(&super::quest::location_block(&foundry.contract.locations));
    }
    text.push_str("\nUse quests for step-by-step Foundry goals and directions.");
    say(world, actor, text)
}

pub(super) fn deliver(world: &mut World, actor: Entity, _arg: &str) -> Result<(), String> {
    ready(world, actor, "deliver")?;
    if !in_hub(world, actor) {
        return Err("Deliver at the Milestone Console in Foundry Concourse.".into());
    }
    let foundry = load(world)?;
    let catalog = crate::crafting::load(world)?;
    let (tier, contracts) = progress(world, actor);
    if (tier as usize) < foundry.tiers.len() {
        complete_tier(world, actor, &catalog, &foundry, tier)
    } else {
        complete_contract(world, actor, &catalog, &foundry, contracts)
    }
}

fn in_hub(world: &mut World, actor: Entity) -> bool {
    let Some(room) = world.get::<InRoom>(actor).map(|r| r.room) else {
        return false;
    };
    world
        .query::<(&Keywords, &InRoom)>()
        .iter(world)
        .any(|(k, loc)| loc.room == room && k.0.iter().any(|key| key == "foundry:hub"))
}

fn progress(world: &World, actor: Entity) -> (u32, u32) {
    let state = world
        .get::<Character>(actor)
        .and_then(|c| c.game_state.get("foundry"));
    let tier = state
        .and_then(|v| v.get("tier"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let contracts = state
        .and_then(|v| v.get("contracts_completed"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    (tier, contracts)
}

fn equipped_names(world: &World, actor: Entity) -> (String, String, String) {
    world
        .get::<crate::savage_rules::SoulData>(actor)
        .map(|s| (s.weapon.clone(), s.armor.clone(), s.token.clone()))
        .unwrap_or_default()
}

fn equipped(item: &StoredObject, weapon: &str, armor: &str, token: &str) -> bool {
    (!weapon.is_empty() && item.name.eq_ignore_ascii_case(weapon))
        || (!armor.is_empty() && item.name.eq_ignore_ascii_case(armor))
        || (!token.is_empty() && item.name.eq_ignore_ascii_case(token))
}

fn checklist(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    requirements: &BTreeMap<String, usize>,
    weapon: &str,
    armor: &str,
    token: &str,
) -> String {
    let mut lines = String::new();
    for (id, need) in requirements {
        let have = pack
            .iter()
            .filter(|(_, i)| {
                !crate::crafting::expired(i)
                    && !equipped(i, weapon, armor, token)
                    && crate::crafting::matches_item(catalog, i, id)
            })
            .count();
        lines.push_str(&format!(
            "\n[{have}/{need}] {}",
            crate::crafting::display(catalog, id)
        ));
    }
    lines
}

fn take_requirements(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    requirements: &BTreeMap<String, usize>,
    weapon: &str,
    armor: &str,
    token: &str,
) -> Result<HashSet<Entity>, String> {
    let mut removed = HashSet::new();
    for (id, amount) in requirements {
        let selected: Vec<Entity> = pack
            .iter()
            .filter(|(e, i)| {
                !removed.contains(e)
                    && !crate::crafting::expired(i)
                    && !equipped(i, weapon, armor, token)
                    && crate::crafting::matches_item(catalog, i, id)
            })
            .map(|(e, _)| *e)
            .take(*amount)
            .collect();
        if selected.len() != *amount {
            return Err(format!(
                "You need {amount} {}.",
                crate::crafting::display(catalog, id)
            ));
        }
        removed.extend(selected);
    }
    Ok(removed)
}

fn complete_tier(
    world: &mut World,
    actor: Entity,
    catalog: &crate::crafting::Catalog,
    foundry: &Catalog,
    tier: u32,
) -> Result<(), String> {
    let next = foundry
        .tiers
        .get(tier as usize)
        .ok_or("No further milestone.")?;
    let pack = crate::shop::held(world, actor);
    let (mut character, mut soul) = live_state(world, actor)?;
    let removed = take_requirements(
        catalog,
        &pack,
        &next.requirements,
        &soul.weapon,
        &soul.armor,
        &soul.token,
    )?;
    soul.total_xp = soul.total_xp.checked_add(next.xp).ok_or("XP overflow.")?;
    character.credits = character
        .credits
        .checked_add(next.credits)
        .ok_or("Credit overflow.")?;
    write_progress(&mut character, tier + 1, 0);
    add_quest(
        &mut character,
        next.quest_points,
        next.quest_name.as_deref(),
    )?;
    super::persist_delivery(world, actor, &character, &soul, &pack, &removed)?;
    super::apply_delivery(world, actor, character, soul, removed);
    let mut text = format!(
        "{{MMilestone complete{{x: {{W{}{{x. You gain {{W{}{{x XP and {{W{}{{x credits.\n{}",
        next.name, next.xp, next.credits, next.unlock_summary
    );
    let advanced = tier + 1;
    if (advanced as usize) < foundry.tiers.len() {
        if super::quest::at_rigs(world, actor) {
            text.push_str("\nForeman Rigs nods as the console chimes.");
        }
        text.push_str(&format!(
            "\n{{WNext stage{{x: {}. Use quests or talk to rigs for goals and locations.",
            super::quest::stage_label(&foundry.tiers[advanced as usize])
        ));
    } else {
        text.push_str("\n{{MQuest complete{{x: Master of the Southfield Foundry!");
    }
    say(world, actor, text)
}

fn complete_contract(
    world: &mut World,
    actor: Entity,
    catalog: &crate::crafting::Catalog,
    foundry: &Catalog,
    contracts: u32,
) -> Result<(), String> {
    let pack = crate::shop::held(world, actor);
    let (mut character, mut soul) = live_state(world, actor)?;
    let removed = take_requirements(
        catalog,
        &pack,
        &foundry.contract.requirements,
        &soul.weapon,
        &soul.armor,
        &soul.token,
    )?;
    soul.total_xp = soul
        .total_xp
        .checked_add(foundry.contract.xp)
        .ok_or("XP overflow.")?;
    character.credits = character
        .credits
        .checked_add(foundry.contract.credits)
        .ok_or("Credit overflow.")?;
    let next = contracts.checked_add(1).ok_or("Contract count overflow.")?;
    write_progress(&mut character, 3, next);
    super::persist_delivery(world, actor, &character, &soul, &pack, &removed)?;
    super::apply_delivery(world, actor, character, soul, removed);
    say(
        world,
        actor,
        format!(
            "You deliver {{W{}{{x. You gain {{W{}{{x XP and {{W{}{{x credits.",
            foundry.contract.name, foundry.contract.xp, foundry.contract.credits
        ),
    )
}

fn live_state(
    world: &World,
    actor: Entity,
) -> Result<(Character, crate::savage_rules::SoulData), String> {
    let character = world
        .get::<Character>(actor)
        .ok_or("Character data is unavailable.")?
        .clone();
    let soul = world
        .get::<crate::savage_rules::SoulData>(actor)
        .ok_or("Your character record is unavailable.")?
        .clone();
    Ok((character, soul))
}

fn write_progress(character: &mut Character, tier: u32, contracts: u32) {
    let accepted = character
        .game_state
        .get("foundry")
        .and_then(|v| v.get("quest_accepted"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut state = serde_json::json!({"tier": tier, "contracts_completed": contracts});
    if accepted {
        state["quest_accepted"] = serde_json::json!(true);
    }
    character.game_state.insert("foundry".into(), state);
}

fn add_quest(character: &mut Character, points: u64, name: Option<&str>) -> Result<(), String> {
    let current = character
        .game_state
        .get("quest_points")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let next = current.checked_add(points).ok_or("Quest point overflow.")?;
    character
        .game_state
        .insert("quest_points".into(), serde_json::json!(next));
    let Some(name) = name else {
        return Ok(());
    };
    let entry = character
        .game_state
        .entry("quests".into())
        .or_insert_with(|| serde_json::json!([]));
    if let Some(list) = entry.as_array_mut() {
        if !list.iter().any(|v| v.as_str() == Some(name)) {
            list.push(serde_json::json!(name));
        }
    }
    Ok(())
}
