//! Physical battered work slip handoff and reading.
use super::*;
use grim::components::{Description, Keywords, RoomDescription};
use grim::{CarriedBy, Object};

fn owner_tag(owner_id: grim::GrimId) -> String {
    format!("foundry:work_slip:{owner_id}")
}

fn owner_id(world: &World, actor: Entity) -> Option<grim::GrimId> {
    world.get::<Character>(actor).map(|c| c.id)
}

pub(super) fn work_slip(owner_id: grim::GrimId) -> StoredObject {
    StoredObject {
        condition: None,
        name: "battered work slip".into(),
        keywords: vec![
            "battered work slip".into(),
            "work slip".into(),
            "slip".into(),
            "paper".into(),
            "foundry:work_slip".into(),
            owner_tag(owner_id),
        ],
        description: vec!["A grease-stained foundry work slip covered in Foreman Rigs's neat block lettering. Use 'read work slip' to check your current stage goals and yard directions.".into()],
        room_description: "A grease-stained foundry work slip lies here.".into(),
    }
}

pub(super) fn has_work_slip(world: &mut World, actor: Entity) -> bool {
    crate::shop::held(world, actor).iter().any(|(_, o)| {
        o.name == "battered work slip" || o.keywords.iter().any(|k| k == "foundry:work_slip")
    })
}

fn spawn_slip(world: &mut World, actor: Entity, slip: &StoredObject) {
    world.spawn((
        Object,
        GrimName(slip.name.clone()),
        Description(slip.description.clone()),
        Keywords(slip.keywords.clone()),
        RoomDescription(slip.room_description.clone()),
        CarriedBy { carrier: actor },
    ));
}

pub(super) fn persist_accept(world: &mut World, actor: Entity) -> Result<(), String> {
    let mut saved = snapshot(world, actor)?;
    mark_accepted_state(&mut saved.game_state)?;
    saved.inventory = crate::shop::held(world, actor)
        .into_iter()
        .map(|(_, o)| o)
        .collect();
    let give = !has_work_slip(world, actor);
    let slip = owner_id(world, actor).map(work_slip);
    if give {
        saved
            .inventory
            .push(slip.clone().ok_or("Character data is unavailable.")?);
    }
    crate::shop::persist(world, &saved)
        .map_err(|_| "Could not save quest acceptance. Your progress has not changed.")?;
    world.entity_mut(actor).insert(saved.into_components().2);
    if let (true, Some(slip)) = (give, slip) {
        spawn_slip(world, actor, &slip);
    }
    Ok(())
}

fn clear_floor_slips(world: &mut World, actor: Entity) {
    let Some(room) = world.get::<InRoom>(actor).map(|r| r.room) else {
        return;
    };
    let Some(id) = owner_id(world, actor) else {
        return;
    };
    let tag = owner_tag(id);
    let dropped: Vec<_> = world
        .query_filtered::<(Entity, Option<&Keywords>, &InRoom), With<Object>>()
        .iter(world)
        .filter(|(_, k, loc)| {
            loc.room == room && k.is_some_and(|keys| keys.0.iter().any(|key| key == &tag))
        })
        .map(|(e, _, _)| e)
        .collect();
    for entity in dropped {
        world.despawn(entity);
    }
}

pub(super) fn ensure_work_slip(world: &mut World, actor: Entity) -> Result<bool, String> {
    if has_work_slip(world, actor) {
        return Ok(false);
    }
    let mut saved = snapshot(world, actor)?;
    saved.inventory = crate::shop::held(world, actor)
        .into_iter()
        .map(|(_, o)| o)
        .collect();
    let slip = work_slip(owner_id(world, actor).ok_or("Character data is unavailable.")?);
    saved.inventory.push(slip.clone());
    crate::shop::persist(world, &saved)
        .map_err(|_| "Could not save a replacement work slip. Your pack has not changed.")?;
    clear_floor_slips(world, actor);
    spawn_slip(world, actor, &slip);
    Ok(true)
}

pub(crate) fn read_work_slip(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    if !has_work_slip(world, actor) {
        world.write_message(grim::events::EngineCommand {
            client: actor,
            command: grim::events::Command::Look {
                target: Some(arg.into()),
            },
        });
        return Ok(());
    }
    let foundry = load(world)?;
    let (tier, contracts, _) = super::quest::progress(world, actor);
    let mut text = format!("Battered Work Slip: {}", foundry.quest.title);
    if (tier as usize) < foundry.tiers.len() {
        text.push('\n');
        text.push_str(&super::cards::stage_card(
            world, actor, &foundry, tier, true,
        )?);
    } else {
        text.push_str(&format!(
            "\nRepeatable Contract: {} (completed {contracts})",
            foundry.contract.name
        ));
        text.push_str(&super::cards::contract_card(world, actor, &foundry)?);
    }
    say(world, actor, text)
}
