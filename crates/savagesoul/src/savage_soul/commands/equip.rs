//! Wear, wield, and remove Savage Soul equipment.

use super::super::*;

pub(super) fn equip_item(
    world: &mut World,
    actor: Entity,
    verb: &str,
    arg: &str,
    soul: &mut SoulData,
) -> Result<String, String> {
    let spec = grim::parse_target(arg, grim::ParseOptions::BEING)
        .ok_or("Name an item you are carrying.")?;
    let pack = crate::shop::held(world, actor);
    let matches = grim::query(
        &spec,
        pack.iter()
            .map(|(e, o)| (*e, o.name.as_str(), o.keywords.as_slice())),
    );
    let item = &pack
        .iter()
        .find(|(e, _)| Some(e) == matches.first())
        .ok_or("You are not carrying that item.")?
        .1;
    let Some(gear) = world
        .resource::<EquipmentCatalog>()
        .0
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(&item.name))
    else {
        if crate::inventory::is_pack_tool(world, item) {
            return Err(format!(
                "{} works automatically from your pack and does not need to be equipped.",
                item.name
            ));
        }
        return Err(format!("You cannot equip {}.", item.name));
    };
    if soul.size < gear.min_size || (gear.kind == "armor" && soul.size != gear.min_size) {
        return Err(format!(
            "{} requires Size {}{}.",
            gear.name,
            gear.min_size,
            if gear.kind == "weapon" {
                " or greater"
            } else {
                " exactly"
            }
        ));
    }
    Ok(
        if gear.kind == "weapon" && ["wield", "equip", "hold"].contains(&verb) {
            soul.weapon = item.name.clone();
            format!("You wield {}.", item.name)
        } else if gear.kind == "armor" && ["wear", "equip"].contains(&verb) {
            soul.armor = item.name.clone();
            soul.armor_bonus = gear.armor_bonus;
            soul.sharp_armor_bonus = gear.sharp_armor_bonus;
            soul.armor_coverage = gear.armor_coverage;
            format!("You wear {}.", item.name)
        } else if gear.kind == "token" && ["wear", "equip", "hold"].contains(&verb) {
            soul.token = item.name.clone();
            format!("You wear {}.", item.name)
        } else {
            return Err(
                "Use wield, hold, or equip for a weapon, wear or equip for armor, and wear, hold, or equip for a token.".into(),
            );
        },
    )
}

pub(super) fn remove_item(soul: &mut SoulData, arg: &str) -> Result<String, String> {
    if ["weapon", "all"].contains(&arg) {
        soul.weapon.clear();
    }
    if ["armor", "all"].contains(&arg) {
        soul.armor.clear();
        soul.armor_bonus = 0;
        soul.sharp_armor_bonus = 0;
        soul.armor_coverage = 0;
    }
    if ["token", "all"].contains(&arg) {
        soul.token.clear();
    }
    if !["weapon", "armor", "token", "all"].contains(&arg) {
        return Err("Use remove weapon, remove armor, remove token, or remove all.".into());
    }
    Ok("Equipment removed.".into())
}
