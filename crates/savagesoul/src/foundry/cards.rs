//! Live Foundry stage and contract checklist text.
use super::*;
use grim::StoredObject;

pub(super) fn location_block(locations: &[super::quest::StageLocation]) -> String {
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

pub(super) fn stage_card(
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
    let (weapon, armor, token) = equipped_names(world, actor);
    let mut text = if stage.stage_title.is_empty() {
        stage.name.clone()
    } else {
        stage.stage_title.clone()
    };
    if !stage.summary.is_empty() {
        text.push('\n');
        text.push_str(&stage.summary);
    }
    if stage.goals.is_empty() {
        for (id, need) in &stage.requirements {
            let name = crate::crafting::display(&catalog, id);
            text.push('\n');
            if live {
                let have = count_item(&catalog, &pack, &weapon, &armor, &token, id, true);
                text.push_str(&format!("[{have}/{need}] {name}"));
            } else {
                text.push_str(&format!("[ ] {need} {name}"));
            }
        }
    } else {
        for goal in &stage.goals {
            text.push('\n');
            text.push_str(&goal_line(
                &catalog, &pack, &weapon, &armor, &token, goal, live,
            ));
            if !goal.location.is_empty() {
                text.push_str(&format!("\n  {}", goal.location));
            }
        }
    }
    text.push_str(&location_block(&stage.locations));
    text.push_str(&format!(
        "\n\n{{MRewards{{x: {{W{}{{x XP, {{W{}{{x credits, {{W{}{{x quest points.\n{}\n\nTurn in at the {{yHUB Milestone Console{{x in {{bFoundry Concourse{{x, then deliver.",
        stage.xp, stage.credits, stage.quest_points, stage.unlock_summary
    ));
    Ok(text)
}

pub(super) fn contract_card(
    world: &mut World,
    actor: Entity,
    foundry: &Catalog,
) -> Result<String, String> {
    let catalog = crate::crafting::load(world)?;
    let pack = crate::shop::held(world, actor);
    let (weapon, armor, token) = equipped_names(world, actor);
    let mut text = String::new();
    if !foundry.contract.summary.is_empty() {
        text.push('\n');
        text.push_str(&foundry.contract.summary);
    }
    for (id, need) in &foundry.contract.requirements {
        let have = count_item(&catalog, &pack, &weapon, &armor, &token, id, true);
        text.push_str(&format!(
            "\n[{have}/{need}] {}",
            crate::crafting::display(&catalog, id)
        ));
    }
    text.push_str(&location_block(&foundry.contract.locations));
    text.push_str(&format!(
        "\n\n{{MRewards{{x: {{W{}{{x XP, {{W{}{{x credits.\n\nTurn in at the {{yHUB Milestone Console{{x in {{bFoundry Concourse{{x, then deliver.",
        foundry.contract.xp, foundry.contract.credits
    ));
    Ok(text)
}

fn goal_line(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    weapon: &str,
    armor: &str,
    token: &str,
    goal: &super::quest::StageGoal,
    live: bool,
) -> String {
    if !live {
        return format!("[ ] {}", goal.text);
    }
    match &goal.check {
        super::quest::GoalCheck::CarriedAny { items } => {
            let done = items
                .iter()
                .any(|id| count_item(catalog, pack, weapon, armor, token, id, false) > 0);
            format!("[{}] {}", if done { "x" } else { " " }, goal.text)
        }
        super::quest::GoalCheck::Deliverable { item, count } => {
            let have = count_item(catalog, pack, weapon, armor, token, item, true);
            format!("[{have}/{count}] {}", goal.text)
        }
    }
}

pub(super) fn count_item(
    catalog: &crate::crafting::Catalog,
    pack: &[(Entity, StoredObject)],
    weapon: &str,
    armor: &str,
    token: &str,
    id: &str,
    skip_equipped: bool,
) -> usize {
    pack.iter()
        .filter(|(_, i)| {
            !crate::crafting::expired(i)
                && crate::crafting::matches_item(catalog, i, id)
                && !(skip_equipped
                    && ((!weapon.is_empty() && i.name.eq_ignore_ascii_case(weapon))
                        || (!armor.is_empty() && i.name.eq_ignore_ascii_case(armor))
                        || (!token.is_empty() && i.name.eq_ignore_ascii_case(token))))
        })
        .count()
}

pub(super) fn equipped_names(world: &World, actor: Entity) -> (String, String, String) {
    world
        .get::<crate::savage_rules::SoulData>(actor)
        .map(|s| (s.weapon.clone(), s.armor.clone(), s.token.clone()))
        .unwrap_or_default()
}
