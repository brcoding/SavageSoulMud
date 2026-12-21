//! Wizard recovery, awards, item creation, and combat overrides.

use super::*;
use grim::components::{Description, Keywords, RoomDescription};
use grim::StoredObject;
mod combat;
mod items;
use items::{
    credit_amount, custom_object, list_text, load_kg, lookup, merge_catalog, parse_awardcredits,
    parse_createitem, Request, Spec,
};

pub(in crate::savage_soul) fn wizard_command(
    world: &mut World,
    actor: Entity,
    verb: &str,
    arg: &str,
) -> Result<(), String> {
    if !world.get::<Character>(actor).unwrap().is_admin() {
        return Err("That command requires wizard privileges.".into());
    }
    match verb {
        "awardcredits" => award_credits(world, actor, arg),
        "createitem" => create_item(world, actor, arg),
        "zap" => combat::zap(world, actor, arg),
        "peace" => combat::peace(world, actor, arg),
        _ => restore_or_xp(world, actor, verb, arg),
    }
}

fn restore_or_xp(world: &mut World, actor: Entity, verb: &str, arg: &str) -> Result<(), String> {
    let (name, amount) = if verb == "awardxp" {
        let (n, a) = arg
            .rsplit_once(' ')
            .ok_or("Use awardxp <character> <amount>.")?;
        (
            n,
            Some(a.parse::<i64>().map_err(|_| "XP must be an integer.")?),
        )
    } else {
        (arg, None)
    };
    let target = if name.is_empty() || name.eq_ignore_ascii_case("self") {
        actor
    } else {
        world
            .query::<(Entity, &GrimName, &SoulData)>()
            .iter(world)
            .find(|(_, n, _)| n.0.eq_ignore_ascii_case(name))
            .map(|(e, _, _)| e)
            .ok_or("That character is not loaded.")?
    };
    let mut soul = world.get::<SoulData>(target).unwrap().clone();
    if let Some(xp) = amount {
        if !(1..=1000000).contains(&xp) {
            return Err("Award between 1 and 1,000,000 XP.".into());
        }
        soul.total_xp = soul.total_xp.checked_add(xp).ok_or("XP overflow")?;
    } else {
        soul.reset_conditions();
        if let Some(mut character) = world.get_mut::<Character>(target) {
            if let Some(state) = character.game_state.get_mut("royal_oak_desk") {
                state["venom_next"] = serde_json::Value::Null;
            }
        }
        world
            .resource_mut::<Battles>()
            .0
            .retain(|b| b.player != target && b.npc != target);
    }
    commit(world, target, soul, None)?;
    if verb == "soulheal" {
        if let Err(e) = super::super::death::return_if_void(world, target) {
            return Err(format!(
                "Conditions restored and saved, but returning from the death room failed: {e}"
            ));
        }
    }
    if verb == "soulheal" && world.get::<Creature>(target).is_some() {
        let name = world
            .get::<GrimName>(target)
            .map(|n| n.0.clone())
            .unwrap_or_else(|| "A creature".into());
        world
            .entity_mut(target)
            .insert(RoomDescription(format!("{name} is here.")));
    }
    reply(
        world,
        actor,
        if verb == "awardxp" {
            "XP awarded and saved."
        } else {
            "Conditions restored and saved."
        },
    );
    Ok(())
}

fn loaded_player(world: &mut World, actor: Entity, name: &str) -> Result<Entity, String> {
    if name.eq_ignore_ascii_case("self") {
        return Ok(actor);
    }
    world
        .query::<(Entity, &GrimName, &Character, &SoulData)>()
        .iter(world)
        .find(|(_, n, _, _)| n.0.eq_ignore_ascii_case(name))
        .map(|(e, _, _, _)| e)
        .ok_or_else(|| "That character is not loaded.".into())
}

fn award_credits(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    let (name, amount) = parse_awardcredits(arg)?;
    let amount = credit_amount(amount)?;
    let target = loaded_player(world, actor, &name)?;
    let soul = world
        .get::<SoulData>(target)
        .ok_or("That character is not loaded.")?
        .clone();
    let credits = world
        .get::<Character>(target)
        .ok_or("That character is not loaded.")?
        .credits;
    let balance = credits.checked_add(amount).ok_or("Credit overflow.")?;
    commit(world, target, soul, Some(balance))?;
    let target_name = world
        .get::<GrimName>(target)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| name.clone());
    reply(
        world,
        actor,
        format!("Credits awarded and saved. {target_name} now has {balance} credits."),
    );
    if target != actor {
        reply(
            world,
            target,
            format!("A wizard awards you {amount} credits. You now have {balance} credits."),
        );
    }
    Ok(())
}

fn create_item(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    match parse_createitem(arg)? {
        Request::List(filter) => {
            let catalog = merge_catalog(world)?;
            reply(world, actor, list_text(&catalog, filter.as_deref()));
            Ok(())
        }
        Request::Make {
            target,
            count,
            spec,
        } => {
            let target = match target.as_deref() {
                Some(name) => loaded_player(world, actor, name)?,
                None => actor,
            };
            let template = match spec {
                Spec::Custom { name, description } => custom_object(&name, description.as_deref()),
                Spec::Catalog(query) => {
                    let catalog = merge_catalog(world)?;
                    lookup(&catalog, &query)?.item.clone()
                }
            };
            give_items(world, actor, target, count, template)
        }
    }
}

fn give_items(
    world: &mut World,
    actor: Entity,
    target: Entity,
    count: usize,
    template: StoredObject,
) -> Result<(), String> {
    let pack = crate::shop::held(world, target);
    let mut character = world
        .get::<Character>(target)
        .ok_or("That character is not loaded.")?
        .clone();
    let mut soul = world
        .get::<SoulData>(target)
        .ok_or("That character is not loaded.")?
        .clone();
    let name = world
        .get::<GrimName>(target)
        .ok_or("That character is not loaded.")?
        .clone();
    let actor_data = world
        .get::<Actor>(target)
        .ok_or("That character is not loaded.")?
        .clone();
    let mut stored = StoredCharacter::from_components(&name, &actor_data, &character);
    stored.inventory = pack.into_iter().map(|(_, o)| o).collect();
    stored
        .inventory
        .extend(std::iter::repeat_n(template.clone(), count));
    stored.inventory.sort_by(|a, b| a.name.cmp(&b.name));
    soul.load_kg = load_kg(&stored.inventory, world.get_resource::<EquipmentCatalog>());
    let soul_json = serde_json::to_value(&soul).map_err(|e| e.to_string())?;
    character.game_state.insert("savage_soul".into(), soul_json);
    if !soul.can_move() {
        character.game_state.insert(
            "action_restriction".into(),
            serde_json::Value::String(
                "You cannot act while incapacitated or helpless from your load.".into(),
            ),
        );
    } else {
        character.game_state.remove("action_restriction");
    }
    character.game_state.insert(
        "action_restriction_allow_drop".into(),
        serde_json::Value::Bool(
            soul.is_helpless()
                && !soul.stunned
                && !soul.unconscious
                && !soul.comatose
                && !soul.injury.is_dead(),
        ),
    );
    stored.game_state = character.game_state.clone();
    crate::shop::persist(world, &stored)
        .map_err(|e| format!("Could not save character: {e}. No edit applied."))?;
    world.entity_mut(target).insert(character);
    world.entity_mut(target).insert(soul);
    for _ in 0..count {
        world.spawn((
            Object,
            GrimName(template.name.clone()),
            Description(template.description.clone()),
            Keywords(template.keywords.clone()),
            RoomDescription(template.room_description.clone()),
            template.condition.clone().unwrap_or_default(),
            CarriedBy { carrier: target },
        ));
    }
    let target_name = name.0;
    reply(
        world,
        actor,
        format!(
            "Created {count}x {} for {target_name} and saved.",
            template.name
        ),
    );
    if target != actor {
        reply(
            world,
            target,
            format!("A wizard creates {count}x {} in your pack.", template.name),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::items::*;
    use crate::savage_soul::EquipmentCatalog;
    use bevy::prelude::World;
    use grim::StoredObject;

    fn entry(id: Option<&str>, name: &str, keywords: &[&str]) -> Entry {
        Entry {
            id: id.map(str::to_string),
            item: StoredObject {
                name: name.into(),
                keywords: keywords.iter().map(|k| (*k).to_string()).collect(),
                description: vec![],
                room_description: String::new(),
                condition: None,
            },
        }
    }

    #[test]
    fn awardcredits_parses_name_and_amount() {
        assert_eq!(
            parse_awardcredits("self 500").unwrap(),
            ("self".into(), 500)
        );
        assert_eq!(
            parse_awardcredits("  Bob   250 ").unwrap(),
            ("Bob".into(), 250)
        );
        assert_eq!(
            parse_awardcredits("").unwrap_err(),
            "Use awardcredits <character> <amount>."
        );
        assert_eq!(
            parse_awardcredits("Bob").unwrap_err(),
            "Use awardcredits <character> <amount>."
        );
        assert_eq!(
            parse_awardcredits("Bob lots").unwrap_err(),
            "Credits must be an integer."
        );
    }

    #[test]
    fn awardcredits_enforces_bounds() {
        assert_eq!(credit_amount(1).unwrap(), 1);
        assert_eq!(credit_amount(1_000_000).unwrap(), 1_000_000);
        assert_eq!(
            credit_amount(0).unwrap_err(),
            "Award between 1 and 1,000,000 credits."
        );
        assert_eq!(
            credit_amount(1_000_001).unwrap_err(),
            "Award between 1 and 1,000,000 credits."
        );
        assert_eq!(
            credit_amount(-5).unwrap_err(),
            "Award between 1 and 1,000,000 credits."
        );
    }

    #[test]
    fn createitem_parses_list_target_count_and_custom() {
        match parse_createitem("list token").unwrap() {
            Request::List(Some(f)) => assert_eq!(f, "token"),
            _ => panic!("list"),
        }
        match parse_createitem("to Bob 3 iron-ingot").unwrap() {
            Request::Make {
                target,
                count,
                spec: Spec::Catalog(q),
            } => {
                assert_eq!(target.as_deref(), Some("Bob"));
                assert_eq!(count, 3);
                assert_eq!(q, "iron-ingot");
            }
            _ => panic!("catalog"),
        }
        match parse_createitem("2*Pocket Knife").unwrap() {
            Request::Make {
                count,
                spec: Spec::Catalog(q),
                ..
            } => {
                assert_eq!(count, 2);
                assert_eq!(q, "Pocket Knife");
            }
            _ => panic!("star"),
        }
        match parse_createitem("custom Golden Key | A heavy brass key.").unwrap() {
            Request::Make {
                spec: Spec::Custom { name, description },
                count,
                ..
            } => {
                assert_eq!(count, 1);
                assert_eq!(name, "Golden Key");
                assert_eq!(description.as_deref(), Some("A heavy brass key."));
            }
            _ => panic!("custom"),
        }
        assert_eq!(parse_createitem("").unwrap_err(), USAGE);
        assert_eq!(
            parse_createitem("0 knife").unwrap_err(),
            "Create between 1 and 100 items at once."
        );
        assert_eq!(
            parse_createitem("101 knife").unwrap_err(),
            "Create between 1 and 100 items at once."
        );
    }

    #[test]
    fn custom_items_reject_empty_control_and_long_text() {
        assert!(validate_custom("", None).is_err());
        assert!(validate_custom("bad\nname", None).is_err());
        assert!(validate_custom(&"a".repeat(81), None).is_err());
        assert!(validate_custom("ok", Some(&"d".repeat(401))).is_err());
        assert!(validate_custom("Golden Key", Some("A heavy brass key.")).is_ok());
        let item = custom_object("Golden Key", Some("A heavy brass key."));
        assert_eq!(item.name, "Golden Key");
        assert_eq!(item.description, vec!["A heavy brass key."]);
        assert!(item.keywords.contains(&"golden key".into()));
        assert!(item.keywords.contains(&"golden".into()));
        assert_eq!(item.room_description, "Golden Key lies here.");
        let plain = custom_object("Relic", None);
        assert_eq!(plain.description, vec!["Relic."]);
    }

    #[test]
    fn catalog_lookup_prefers_exact_then_disambiguates() {
        let catalog = vec![
            entry(
                Some("iron-ingot"),
                "iron ingot",
                &["ingot", "craft:iron-ingot"],
            ),
            entry(None, "Combat Knife", &["knife", "combat knife"]),
            entry(None, "Pocket Knife", &["knife", "pocket knife"]),
            entry(None, "Phoenix Resurrection Token", &["token", "phoenix"]),
        ];
        assert_eq!(
            lookup(&catalog, "iron-ingot").unwrap().item.name,
            "iron ingot"
        );
        assert_eq!(
            lookup(&catalog, "Combat Knife").unwrap().item.name,
            "Combat Knife"
        );
        assert_eq!(
            lookup(&catalog, "phoenix resurrection token")
                .unwrap()
                .item
                .name,
            "Phoenix Resurrection Token"
        );
        let err = lookup(&catalog, "knife").unwrap_err();
        assert!(err.contains("Multiple items match"));
        assert!(err.contains("Combat Knife"));
        assert!(err.contains("Pocket Knife"));
        let miss = lookup(&catalog, "no-such-item").unwrap_err();
        assert!(miss.contains("createitem list"));
        assert!(miss.contains("createitem custom"));
        assert_eq!(normalize("iron-ingot"), "iron ingot");
        assert_eq!(normalize("  Foo_Bar  "), "foo bar");
    }

    #[test]
    fn merge_catalog_propagates_crafting_load_errors() {
        let mut world = World::new();
        world.insert_resource(crate::seed::AreaBlueprintDir(std::path::PathBuf::from(
            "/no/such/savage-soul-areas",
        )));
        assert_eq!(
            merge_catalog(&mut world).unwrap_err(),
            "Crafting recipes are unavailable."
        );
    }

    #[test]
    fn merge_catalog_keeps_shop_stock_without_live_merchants() {
        use bevy::prelude::*;
        let areas = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/areas");
        let mut app = App::new();
        app.insert_resource(crate::seed::AreaBlueprintDir(areas.clone()));
        app.add_systems(Startup, crate::seed::seed_world);
        app.update();
        let items: Vec<crate::savage_soul::Equipment> = serde_json::from_slice(
            &std::fs::read(areas.parent().unwrap().join("savage-soul/items.json")).unwrap(),
        )
        .unwrap();
        let world = app.world_mut();
        world.insert_resource(EquipmentCatalog(items));
        let merchants: Vec<_> = world
            .query_filtered::<Entity, With<crate::shop::Merchant>>()
            .iter(world)
            .collect();
        assert!(!merchants.is_empty());
        for entity in merchants {
            world.entity_mut(entity).remove::<crate::shop::Merchant>();
        }
        assert!(world
            .query::<&crate::shop::Merchant>()
            .iter(world)
            .next()
            .is_none());
        let catalog = merge_catalog(world).unwrap();
        let knife = lookup(&catalog, "Combat Knife").unwrap();
        assert_eq!(
            knife.item.description,
            vec!["An Average-quality combat knife. It weighs 0.5 kg.".to_string()]
        );
        assert_eq!(
            knife.item.keywords,
            vec![
                "knife".to_string(),
                "combat".to_string(),
                "combat knife".to_string(),
                "weapon".to_string()
            ]
        );
        assert_eq!(
            lookup(&catalog, "water bottle").unwrap().item.name,
            "water bottle"
        );
        assert_eq!(lookup(&catalog, "shovel").unwrap().item.name, "shovel");
    }
}
