//! dialogue implementation, split from the parent subsystem.

use super::*;

fn local_candidates(world: &mut World, room: Entity) -> Vec<(Entity, String, Vec<String>)> {
    world
        .query::<(Entity, &GrimName, &InRoom, Option<&Keywords>, &Creature)>()
        .iter(world)
        .filter(|(_, _, location, _, _)| location.room == room)
        .map(|(entity, name, _, keywords, _)| {
            (
                entity,
                name.0.clone(),
                keywords.map(|k| k.0.clone()).unwrap_or_default(),
            )
        })
        .collect()
}

fn matched_local_name(candidates: &[(Entity, String, Vec<String>)], input: &str) -> Option<String> {
    let input = input.strip_prefix("to ").unwrap_or(input);
    let mut names: Vec<_> = candidates
        .iter()
        .flat_map(|(_, name, keywords)| {
            std::iter::once(name.to_lowercase()).chain(keywords.iter().map(|k| k.to_lowercase()))
        })
        .collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    names.into_iter().find(|name| {
        input == name.as_str()
            || input
                .strip_prefix(name.as_str())
                .is_some_and(|tail| tail.starts_with(' '))
    })
}

/// True when `arg` names a creature in the actor's room, using `ask` matching.
pub(crate) fn has_local_npc_target(world: &mut World, actor: Entity, arg: &str) -> bool {
    let Some(room) = world.get::<InRoom>(actor).map(|r| r.room) else {
        return false;
    };
    let input = arg.trim().to_lowercase();
    let candidates = local_candidates(world, room);
    matched_local_name(&candidates, &input).is_some()
}

fn sees_actor(world: &mut World, viewer: Entity, subject: Entity) -> bool {
    let mut state = bevy::ecs::system::SystemState::<grim::Visibility>::new(world);
    state
        .get(world)
        .map(|visibility| visibility.sees_actor(viewer, subject))
        .unwrap_or(false)
}

fn visible_player_target(world: &mut World, actor: Entity, target: &str) -> bool {
    if target.eq_ignore_ascii_case("self") {
        return true;
    }
    let want = target.to_lowercase();
    let candidates: Vec<(Entity, String)> = world
        .query_filtered::<(Entity, &GrimName), (With<Character>, Or<(With<Player>, With<grim::Linkdead>)>)>()
        .iter(world)
        .map(|(entity, name)| (entity, name.0.clone()))
        .collect();
    candidates.into_iter().any(|(entity, name)| {
        sees_actor(world, actor, entity)
            && sees_actor(world, entity, actor)
            && grim::rank_match(&name, &[], std::slice::from_ref(&want)).is_some()
    })
}

/// Route `tell`/`whisper` to a visible player, a local NPC, or native tell.
pub(crate) fn route_tell(world: &mut World, actor: Entity, arg: &str) -> Result<bool, String> {
    let Some((target, text)) = arg.trim().split_once(' ') else {
        return Ok(false);
    };
    let (target, text) = (target.trim(), text.trim());
    if target.is_empty() || text.is_empty() {
        return Ok(false);
    }
    if !visible_player_target(world, actor, target) && has_local_npc_target(world, actor, arg) {
        return ask(world, actor, arg).map(|_| true);
    }
    world.write_message(grim::events::EngineCommand {
        client: actor,
        command: grim::events::Command::Tell {
            target: target.into(),
            text: text.into(),
        },
    });
    Ok(true)
}

/// Recovered trainer interaction, adapted to Savage Soul XP rather than LP skills.
pub(crate) fn ask(world: &mut World, actor: Entity, arg: &str) -> Result<(), String> {
    let input = arg.trim().to_lowercase();
    let room = world.get::<InRoom>(actor).ok_or("You are nowhere.")?.room;
    let candidates = local_candidates(world, room);
    let input = input.strip_prefix("to ").unwrap_or(&input);
    let target = matched_local_name(&candidates, input).ok_or(
        "Name someone here, followed by your question. For example: ask tully how do I level up?",
    )?;
    let topic = input[target.len()..].trim();
    let topic = topic
        .strip_prefix("for ")
        .or_else(|| topic.strip_prefix("about "))
        .unwrap_or(topic);
    let spec = grim::parse_target(&target, grim::ParseOptions::BEING)
        .ok_or("Who would you like to ask?")?;
    let matches = grim::query(
        &spec,
        candidates
            .iter()
            .map(|(entity, name, keywords)| (*entity, name.as_str(), keywords.as_slice())),
    );
    let npc = *matches.first().ok_or("That person is not here.")?;
    let name = &world
        .get::<GrimName>(npc)
        .ok_or("That person is not here.")?
        .0;
    if name.eq_ignore_ascii_case("Foreman Rigs") {
        return crate::foundry::ask_rigs(world, actor, topic);
    }
    if !name.eq_ignore_ascii_case("tully") {
        reply(world, actor, format!("{name} has no advice about that."));
        return Ok(());
    }
    let mut question = topic.to_string();
    if let Some(previous) = world
        .get::<crate::trainer::Conversation>(actor)
        .filter(|previous| previous.npc == npc)
    {
        let words: Vec<_> = topic.split(|c: char| !c.is_alphanumeric()).collect();
        if words
            .iter()
            .any(|word| ["it", "that", "this"].contains(word))
            && !crate::savage_rules::ATTRIBUTES
                .iter()
                .any(|a| topic.contains(&a.replace('_', " ")))
        {
            question.push(' ');
            question.push_str(&previous.attribute.replace('_', " "));
        }
    }
    if crate::trainer_ai::submit(world, actor, npc, &question) {
        return Ok(());
    }
    let soul = world
        .get::<SoulData>(actor)
        .ok_or("Your Savage Soul record could not be loaded.")?;
    let text = crate::trainer::advice(soul, &question);
    if let Some(attribute) = crate::savage_rules::ATTRIBUTES
        .iter()
        .find(|a| question.contains(&a.replace('_', " ")))
    {
        world
            .entity_mut(actor)
            .insert(crate::trainer::Conversation {
                npc,
                attribute: attribute.to_string(),
            });
    }
    reply(world, actor, text);
    Ok(())
}
