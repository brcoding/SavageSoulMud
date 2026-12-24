//! display implementation, split from the parent subsystem.

use super::*;

pub(in crate::savage_soul) fn score(soul: &SoulData, credits: u64) -> String {
    let d = soul.derived();
    let mut out = format!(
        "Savage Soul\nXP: {} total, {} unspent | Credits: {}\nSize {} | Mass {} | {}{}{}\n",
        soul.total_xp,
        soul.available_xp(),
        credits,
        soul.size,
        soul.mass,
        soul.injury.label(),
        if soul.stunned { ", stunned" } else { "" },
        if soul.unconscious {
            ", unconscious"
        } else {
            ""
        }
    );
    for key in rules::ATTRIBUTES {
        out.push_str(&format!(
            "  {}: {} (level {})\n",
            key.replace('_', " "),
            soul.attribute(key),
            soul.attribute_levels.get(key).unwrap_or(&0)
        ));
    }
    out.push_str(&format!("  Faith: {} (not trainable)\nStrength {} | Passive Defense {} | Dodge {} | Quickness {}\nMana {}/{} | Base DR {} | Sharp DR {} | Armor DR {} | Armor Sharp DR {}\nWielding: {} | Wearing: {} | Token: {} | Defense: {}\nPeculiarities: {}\nCommands: train <attribute>, pecs, learn <peculiarity>, wield <item>, wear <armor>, attack <target>, stop, defend auto|none, task <attribute> <difficulty>.",soul.base_attribute("faith"),d.strength,d.passive_defense,d.dodge,d.quickness,soul.mana,d.mana_max,d.base_dr,d.base_sharp_dr,d.armor_dr,d.armor_sharp_dr,if soul.weapon.is_empty(){"unarmed"}else{&soul.weapon},if soul.armor.is_empty(){"none"}else{&soul.armor},if soul.token.is_empty(){"none"}else{&soul.token},soul.defense_mode,format_peculiarities(soul)));
    if let Some(species) = &soul.species {
        if let Some(t) = &species.template {
            out.push_str(&format!(
                "\nRace: {} (v{}); {} C available, {} NC available. Use race for traits.",
                t.name,
                t.version,
                soul.available_combat_levels(),
                species.spare_nc()
            ));
        }
    }
    out.push_str(&format!(
        "\nKnown equipment load: {:.2} kg ({})",
        soul.load_kg,
        soul.load_label()
    ));
    out
}

fn race_name(soul: &SoulData) -> &str {
    soul.species
        .as_ref()
        .and_then(|s| s.template.as_ref())
        .map(|t| t.name.as_str())
        .unwrap_or("species")
}

fn format_peculiarities(soul: &SoulData) -> String {
    let race = race_name(soul);
    let mut parts: Vec<String> = soul
        .peculiarities
        .iter()
        .map(|(name, lvl)| format!("{name} {lvl}"))
        .collect();
    for name in rules::supported_peculiarities() {
        if soul.trait_level(name) > 0 && !soul.peculiarities.contains_key(name) {
            parts.push(format!("{name} {} ({race})", soul.trait_level(name)));
        }
    }
    if parts.is_empty() {
        "none".into()
    } else {
        parts.join(", ")
    }
}

fn am_note(soul: &SoulData, key: &str, race: &str, owned_am: Option<&str>) -> String {
    if soul.trait_level(key) > 0 {
        format!("  (owned: {race})")
    } else if soul.peculiarity_level(key) > 0 {
        "  (owned)".into()
    } else if let Some(other) = owned_am {
        format!("  (locked: already have {other})")
    } else {
        String::new()
    }
}

pub(in crate::savage_soul) fn pecs_display(soul: &SoulData) -> String {
    let free_c = soul.available_combat_levels().max(0);
    let xp = soul.available_xp();
    let slot_word = if free_c == 1 { "slot" } else { "slots" };
    let cost_line = if free_c > 0 {
        "1 free Combat slot (when out of free slots, each level costs 100 XP)"
    } else {
        "100 unspent XP (0 free Combat slots left)"
    };
    let race = race_name(soul);
    let am = ["brainy", "brutish", "burly", "genteel"];
    let owned_am = am.iter().copied().find(|k| soul.peculiarity_level(k) > 0);
    let no_mutations = soul.trait_level("no mutations") > 0;
    let brainy = soul.peculiarity_level("brainy");
    let brutish = soul.peculiarity_level("brutish");
    let burly = soul.peculiarity_level("burly");
    let genteel = soul.peculiarity_level("genteel");
    let unarmed = soul.peculiarity_level("unarmed fighter");
    let quick = soul.peculiarity_level("quickness");
    let unarmed_note = if unarmed >= 3 { "  (maxed)" } else { "" };
    let quick_note = if quick >= 3 {
        "  (maxed)"
    } else if no_mutations {
        "  (blocked: No Mutations)"
    } else {
        ""
    };
    format!(
        "Peculiarities\n\
Budget: {free_c} free Combat {slot_word} (C) | {xp} unspent XP\n\
Next purchase costs: {cost_line}\n\
\n\
Attribute Modifiers (pick at most one total, max level 1):\n\
  brainy           [{brainy}/1]  +1 Intellect, -1 Strength{}\n\
  brutish          [{brutish}/1]  +1 Strength, -1 Intellect{}\n\
  burly            [{burly}/1]  +1 Body, -1 Athletics, -1 Defense{}\n\
  genteel          [{genteel}/1]  +1 Faith, +1 Leadership, +1 Performance, -1 Body{}\n\
\n\
Combat & Mutation (up to level 3 each):\n\
  unarmed fighter  [{unarmed}/3]  L1: +1 unarmed attack and +1 damage, L2: +1 Dodge, L3: +2 unarmed damage{unarmed_note}\n\
  quickness        [{quick}/3]  +1 / +3 / +5 Quickness at levels 1 / 2 / 3{quick_note}\n\
\n\
Use: learn <name> (or sb learn <name>). Other rulebook Peculiarities are not enabled yet.",
        am_note(soul, "brainy", race, owned_am),
        am_note(soul, "brutish", race, owned_am),
        am_note(soul, "burly", race, owned_am),
        am_note(soul, "genteel", race, owned_am),
    )
}

pub(crate) fn equipment_display(soul: &SoulData) -> String {
    format!(
        "Wielding: {}\nWearing: {}\nToken: {}\n",
        if soul.weapon.is_empty() {
            "unarmed"
        } else {
            &soul.weapon
        },
        if soul.armor.is_empty() {
            "none"
        } else {
            &soul.armor
        },
        if soul.token.is_empty() {
            "none"
        } else {
            &soul.token
        }
    )
}

/// Route by the requested source before invoking a specialized quest handler.
pub(in crate::savage_soul) fn get_from(
    world: &mut World,
    actor: Entity,
    arg: &str,
) -> Result<(), String> {
    if let Some(result) = crate::morlock::get_from(world, actor, arg) {
        return result;
    }
    let lower = arg.to_ascii_lowercase();
    let at = lower
        .rfind(" from ")
        .ok_or("Use get <item> from <container>.")?;
    let container = arg
        .get(at + 6..)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("Name a container.")?;
    if crate::desk::is_desk(container) {
        return crate::desk::interact(world, actor, "get_from", arg);
    }
    let room = world
        .get::<InRoom>(actor)
        .ok_or("You are not in a room.")?
        .room;
    let spec =
        grim::parse_target(container, grim::ParseOptions::BEING).ok_or("Name one container.")?;
    let objects: Vec<_> = world
        .query_filtered::<(
            Entity,
            &GrimName,
            Option<&grim::components::Keywords>,
            Option<&InRoom>,
            Option<&CarriedBy>,
        ), With<Object>>()
        .iter(world)
        .filter(|(_, _, _, r, h)| {
            r.is_some_and(|r| r.room == room) || h.is_some_and(|h| h.carrier == actor)
        })
        .map(|(e, n, k, _, _)| (e, n.0.clone(), k.map(|k| k.0.clone()).unwrap_or_default()))
        .collect();
    let found = grim::query(
        &spec,
        objects
            .iter()
            .map(|(e, n, k)| (*e, n.as_str(), k.as_slice())),
    );
    let (_, name, keywords) = objects
        .iter()
        .find(|(e, _, _)| Some(e) == found.first())
        .ok_or("You don't see that container here.")?;
    if keywords.iter().any(|k| k == "corpse")
        && (name.starts_with("corpse of ") || name.starts_with("remains of "))
    {
        reply(world, actor, "The corpse is empty.");
    } else {
        reply(world, actor, format!("{name} is not a container."));
    }
    Ok(())
}
