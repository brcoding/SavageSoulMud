//! Room say handling so Foreman Rigs can answer spoken questions.
use super::*;
use bevy::ecs::message::MessageCursor;
use std::collections::HashSet;

pub(crate) fn on_say(
    world: &mut World,
    mut channel_cursor: Local<MessageCursor<grim::ChannelMessage>>,
    mut say_cursor: Local<MessageCursor<grim::events::SayEvent>>,
) {
    let mut heard = Vec::new();
    if let Some(msgs) = world.get_resource::<Messages<grim::ChannelMessage>>() {
        heard.extend(
            channel_cursor
                .read(msgs)
                .filter(|m| m.channel.name.eq_ignore_ascii_case("say"))
                .map(|m| (m.actor, m.text.clone())),
        );
    }
    if let Some(msgs) = world.get_resource::<Messages<grim::events::SayEvent>>() {
        heard.extend(say_cursor.read(msgs).map(|m| (m.actor, m.text.clone())));
    }
    let mut seen = HashSet::new();
    heard.retain(|pair| seen.insert(pair.clone()));
    for (actor, text) in heard {
        if world.get::<Player>(actor).is_some() {
            hear_say(world, actor, &text);
        }
    }
}

fn normalized(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn phrase_in(words: &[&str], phrase: &str) -> bool {
    let parts: Vec<_> = phrase.split_whitespace().collect();
    !parts.is_empty() && words.windows(parts.len()).any(|window| window == parts)
}

fn declined(text: &str) -> bool {
    let norm = normalized(text);
    let words: Vec<_> = norm.split_whitespace().collect();
    words
        .iter()
        .any(|w| ["no", "nope", "nah", "later", "pass", "nevermind"].contains(w))
        || [
            "not interested",
            "not now",
            "not today",
            "not right now",
            "do not want",
            "dont want",
            "don't want",
        ]
        .iter()
        .any(|phrase| phrase_in(&words, &normalized(phrase)))
}

fn hear_say(world: &mut World, actor: Entity, text: &str) {
    if !quest::at_rigs(world, actor) {
        return;
    }
    let norm = normalized(text);
    let words: Vec<_> = norm.split_whitespace().collect();
    let has = |cues: &[&str]| words.iter().any(|w| cues.contains(w));
    let declined = declined(text);
    let (tier, _, accepted) = quest::progress(world, actor);
    let trigger = if !accepted && tier == 0 {
        has(&[
            "work",
            "job",
            "help",
            "what",
            "bench",
            "foundry",
            "rigs",
            "foreman",
            "quest",
            "task",
            "yes",
            "yeah",
            "yep",
            "sure",
            "okay",
            "ok",
            "in",
            "ready",
            "need",
            "prybar",
            "floor",
            "online",
            "how",
            "tell",
            "stage",
            "sign",
            "count",
            "interested",
            "hire",
            "start",
            "accept",
        ]) && !declined
    } else {
        has(&[
            "rigs",
            "foreman",
            "work",
            "job",
            "quest",
            "stage",
            "bench",
            "foundry",
            "deliver",
            "where",
            "next",
            "tools",
            "materials",
            "parts",
            "contract",
            "help",
        ])
    };
    if trigger {
        if let Err(err) = quest::ask_rigs(world, actor, text) {
            let _ = say(world, actor, err);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::declined;

    #[test]
    fn decline_phrases_match_whole_words() {
        assert!(!declined(
            "I cannot now believe how much work this bench needs"
        ));
        assert!(declined("not now"));
        assert!(declined("not interested"));
        assert!(declined("I don't want the job"));
    }
}
