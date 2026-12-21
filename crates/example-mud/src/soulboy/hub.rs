//! Soulboy hub overview, help, and module dispatch.
use super::{emit, reply};
use bevy::prelude::*;
use grim::components::Name as GrimName;
use grim::events::Command;
use grim::{Area, Character, InRoom, Room};

pub(super) fn status(world: &mut World, actor: Entity) -> Result<(), String> {
    super::need_soulboy(world, actor)?;
    let name = world
        .get::<GrimName>(actor)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| "Unknown".into());
    let soul = world
        .get::<crate::savage_rules::SoulData>(actor)
        .cloned()
        .ok_or("Your character record is unavailable.")?;
    let character = world
        .get::<Character>(actor)
        .ok_or("Your character record is unavailable.")?;
    let credits = character.credits;
    let quests = quest_names(character);
    let points = character
        .game_state
        .get("quest_points")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let species = soul
        .species
        .as_ref()
        .and_then(|s| s.template.as_ref())
        .map(|t| t.name.as_str());
    let mut injury = soul.injury.label().to_string();
    if soul.stunned {
        injury.push_str(", stunned");
    }
    if soul.unconscious {
        injury.push_str(", unconscious");
    }
    let mut character_line = name;
    if let Some(species) = species {
        character_line.push_str(" | ");
        character_line.push_str(species);
    }
    character_line.push_str(&format!(
        " | {injury} | XP: {} total, {} unspent | Credits: {credits}",
        soul.total_xp,
        soul.available_xp()
    ));
    let weapon = if soul.weapon.is_empty() {
        "unarmed"
    } else {
        soul.weapon.as_str()
    };
    let armor = if soul.armor.is_empty() {
        "none"
    } else {
        soul.armor.as_str()
    };
    let token = if soul.token.is_empty() {
        "none"
    } else {
        soul.token.as_str()
    };
    let (room_name, area_name) = location(world, actor);
    let mut location_line = format!("Location: {room_name} ({area_name})");
    if let Some((dest, remaining)) = super::walk_progress(world, actor) {
        let unit = if remaining == 1 { "step" } else { "steps" };
        location_line.push_str(&format!(" | Auto-walk: {dest} ({remaining} {unit} left)"));
    }
    let mut lines = vec![
        "Soulboy Personal Terminal".into(),
        character_line,
        format!(
            "Wielding: {weapon} | Wearing: {armor} | Token: {token} | Load: {:.2} kg ({})",
            soul.load_kg,
            soul.load_label()
        ),
        location_line,
        format!("Quests: {quests} | Quest points: {points}"),
    ];
    if let Some(note) = crate::foundry::quest_note(world, actor) {
        lines.push(note);
    }
    lines.push(
        "Character: soulboy stats | quests | pack | gear | race | pecs | train | crafting".into(),
    );
    lines.push("World:     soulboy map | areas | who | where | settings | find <place> | walk <place> | stop".into());
    lines.push("Use 'soulboy help' for all commands.".into());
    reply(world, actor, lines.join("\n"));
    Ok(())
}

pub(super) fn help(world: &mut World, actor: Entity) -> Result<(), String> {
    super::need_soulboy(world, actor)?;
    reply(
        world,
        actor,
        "\
Soulboy Help
Overview: soulboy, soulboy status (shortcut: sb)
Character: stats, quests, pack, gear, race, pecs, train, crafting/recipes/resources/reductions
World and Settings: map, areas, who, where, settings
Navigation: find <place>, walk <place>, stop, autowalk <place>
Use 'help soulboy' for full details.",
    );
    Ok(())
}

pub(super) fn dispatch(
    world: &mut World,
    actor: Entity,
    verb: &str,
    rest: &str,
) -> Option<Result<(), String>> {
    match verb {
        "status" | "home" | "overview" => Some(status(world, actor)),
        "help" | "commands" | "menu" | "?" => Some(help(world, actor)),
        "stats" | "score" | "sheet" | "char" | "character" => {
            Some(gated(world, actor, |world, actor| {
                emit(
                    world,
                    actor,
                    Command::SavageSoul {
                        verb: "score".into(),
                        arg: String::new(),
                    },
                );
                Ok(())
            }))
        }
        "quests" | "quest" | "log" => Some(gated(world, actor, |world, actor| {
            crate::foundry::command(world, actor, "quests", "")
        })),
        "pack" | "inv" | "inventory" | "bag" | "items" => {
            Some(gated(world, actor, |world, actor| {
                crate::inventory::show(world, actor);
                Ok(())
            }))
        }
        "gear" | "eq" | "equipment" | "load" => Some(gated(world, actor, |world, actor| {
            emit(world, actor, Command::Equipment);
            Ok(())
        })),
        "race" | "races" | "species" => Some(gated(world, actor, |world, actor| {
            crate::species::command(
                world,
                actor,
                if verb == "races" && rest.is_empty() {
                    "list"
                } else {
                    rest
                },
            );
            Ok(())
        })),
        "pecs" | "peculiarities" | "traits" => Some(gated(world, actor, |world, actor| {
            emit(
                world,
                actor,
                Command::SavageSoul {
                    verb: "pecs".into(),
                    arg: rest.into(),
                },
            );
            Ok(())
        })),
        "train" => Some(gated(world, actor, |world, actor| {
            emit(
                world,
                actor,
                Command::SavageSoul {
                    verb: "train".into(),
                    arg: rest.into(),
                },
            );
            Ok(())
        })),
        "crafting" | "craft" | "recipes" => Some(gated(world, actor, |world, actor| {
            crate::crafting::command(world, actor, "recipes", rest)
        })),
        "resources" => Some(gated(world, actor, |world, actor| {
            crate::crafting::command(world, actor, "resources", rest)
        })),
        "reductions" => Some(gated(world, actor, |world, actor| {
            crate::crafting::command(world, actor, "reductions", rest)
        })),
        "map" => Some(gated(world, actor, |world, actor| {
            emit(world, actor, Command::Map);
            Ok(())
        })),
        "areas" | "world" | "zones" => Some(gated(world, actor, |world, actor| {
            emit(world, actor, Command::Areas);
            Ok(())
        })),
        "who" | "players" | "online" => Some(gated(world, actor, |world, actor| {
            emit(world, actor, Command::Who);
            Ok(())
        })),
        "where" if rest.is_empty() => Some(gated(world, actor, |world, actor| {
            emit(world, actor, Command::Where);
            Ok(())
        })),
        "settings" | "config" | "prefs" | "preferences" => {
            Some(gated(world, actor, |world, actor| {
                settings(world, actor, rest)
            }))
        }
        _ => None,
    }
}

fn gated(
    world: &mut World,
    actor: Entity,
    run: impl FnOnce(&mut World, Entity) -> Result<(), String>,
) -> Result<(), String> {
    super::need_soulboy(world, actor)?;
    run(world, actor)
}

fn settings(world: &mut World, actor: Entity, rest: &str) -> Result<(), String> {
    let mut parts = rest.split_whitespace();
    let key = parts.next().map(str::to_string);
    let value = parts.next().map(str::to_string);
    if parts.next().is_some() {
        return Err("Use soulboy settings [key] [value].".into());
    }
    emit(world, actor, Command::Config { key, value });
    Ok(())
}

fn quest_names(character: &Character) -> String {
    character
        .game_state
        .get("quests")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "None".into())
}

fn location(world: &World, actor: Entity) -> (String, String) {
    let Some(room_ent) = world.get::<InRoom>(actor).map(|r| r.room) else {
        return ("nowhere".into(), "unknown".into());
    };
    let Some(room) = world.get::<Room>(room_ent) else {
        return ("nowhere".into(), "unknown".into());
    };
    let area_name = world
        .get::<Area>(room.area)
        .map(|a| a.name.clone())
        .unwrap_or_default();
    (room.name.clone(), area_name)
}
