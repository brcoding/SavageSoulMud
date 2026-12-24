//! Editable, immediately reloaded player documentation.
use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;
use grim::events::{Command, EngineCommand, InfoMessage};
use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

mod crafting;
mod prefix;
use prefix::{choice_labels, collect_prefix_hits, disambiguated, render_prefix_hit, tagged_help};

#[derive(Resource)]
pub struct HelpDir(pub PathBuf);
pub struct HelpPlugin;
impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<HelpDir>() {
            app.insert_resource(HelpDir(PathBuf::from("data/help")));
        }
        app.add_systems(Update, answer_help);
    }
}

#[derive(Deserialize)]
struct Topic {
    id: String,
    title: String,
    category: String,
    file: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    wizard: bool,
}
impl Topic {
    fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.id.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
}

fn read_file(root: &Path, file: &str) -> Result<String, String> {
    let relative = Path::new(file);
    if relative
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("Invalid help filename.".into());
    }
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|_| "Help file unavailable.")?;
    if !path.starts_with(root) {
        return Err("Help file is outside the help directory.".into());
    }
    if std::fs::metadata(&path)
        .map_err(|_| "Help file unavailable.")?
        .len()
        > 256 * 1024
    {
        return Err("Help file is too large.".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Help file unavailable.")?;
    String::from_utf8(bytes).map_err(|_| "Help file must be UTF-8.".into())
}

fn render(dir: &Path, query: &str, wizard: bool) -> Result<String, String> {
    let root = dir
        .canonicalize()
        .map_err(|_| "Help is temporarily unavailable.")?;
    let index = read_file(&root, "index.json")?;
    let mut topics: Vec<Topic> = serde_json::from_str(&index).map_err(|error| {
        warn!("Help index: {error}");
        "Help index needs repair.".to_string()
    })?;
    topics.retain(|t| !t.wizard || wizard);
    topics.sort_by(|a, b| (&a.category, &a.id).cmp(&(&b.category, &b.id)));
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() || matches!(query.as_str(), "topics" | "commands") {
        let mut out =
            String::from("Savsoul help\nUse: help <topic>, help search <words>, commands\n\n");
        let mut category = "";
        for topic in &topics {
            if category != topic.category {
                category = &topic.category;
                out.push_str(&format!("\n{category}:\n"));
            }
            out.push_str(&format!("  {} - {}\n", topic.id, topic.title));
        }
        return Ok(out);
    }
    if query == "search" {
        return Ok("Use: help search <words>\nExample: help search armor".into());
    }
    if let Some(words) = query.strip_prefix("search ") {
        let words: Vec<_> = words.split_whitespace().collect();
        if words.is_empty() {
            return Ok("Use: help search <words>".into());
        }
        let mut hits = Vec::new();
        for topic in &topics {
            let body = read_file(&root, &topic.file).unwrap_or_default();
            let text = format!(
                "{} {} {} {}",
                topic.id,
                topic.title,
                topic.aliases.join(" "),
                body
            )
            .to_ascii_lowercase();
            if words.iter().all(|word| text.contains(word)) {
                hits.push(format!("  {} - {}", topic.id, topic.title));
            }
        }
        return Ok(if hits.is_empty() {
            "No matching help topics. Type help to browse.".into()
        } else {
            format!(
                "Matching help topics:\n{}\nUse help <topic> to read one.",
                hits.join("\n")
            )
        });
    }
    let exact: Vec<_> = topics
        .iter()
        .filter(|t| t.names().any(|n| n.eq_ignore_ascii_case(&query)))
        .collect();
    let matches = if exact.is_empty() {
        topics
            .iter()
            .filter(|t| {
                t.names()
                    .any(|n| n.to_ascii_lowercase().starts_with(&query))
            })
            .collect::<Vec<_>>()
    } else {
        exact
    };
    match matches.as_slice() {
        [topic] => Ok(format!(
            "{}\n\n{}\n",
            topic.title,
            read_file(&root, &topic.file)?
        )),
        [] => Ok("No such help topic. Type help to browse, or help search <words>.".into()),
        _ => Ok(format!(
            "Choose a more specific topic: {}",
            matches
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn visible_topics(dir: &Path, wizard: bool) -> Result<Vec<Topic>, String> {
    let root = dir
        .canonicalize()
        .map_err(|_| "Help is temporarily unavailable.")?;
    let index = read_file(&root, "index.json")?;
    let mut topics: Vec<Topic> = serde_json::from_str(&index).map_err(|error| {
        warn!("Help index: {error}");
        "Help index needs repair.".to_string()
    })?;
    topics.retain(|t| !t.wizard || wizard);
    topics.sort_by(|a, b| (&a.category, &a.id).cmp(&(&b.category, &b.id)));
    Ok(topics)
}

fn static_page(dir: &Path, topic: &Topic) -> Result<String, String> {
    let root = dir
        .canonicalize()
        .map_err(|_| "Help is temporarily unavailable.")?;
    Ok(format!(
        "{}\n\n{}\n",
        topic.title,
        read_file(&root, &topic.file)?
    ))
}

fn merge_search(static_text: String, mut items: Vec<String>) -> String {
    let extra = items.len().saturating_sub(15);
    items.truncate(15);
    if extra > 0 {
        items.push(format!("  ...and {extra} more."));
    }
    if items.is_empty() {
        return static_text;
    }
    if static_text.starts_with("No matching help topics") {
        return format!(
            "Matching help topics:\n{}\nUse help <topic> to read one.",
            items.join("\n")
        );
    }
    if let Some(body) = static_text.strip_suffix("\nUse help <topic> to read one.") {
        return format!(
            "{body}\n{}\nUse help <topic> to read one.",
            items.join("\n")
        );
    }
    static_text
}

fn choose(labels: &[String]) -> String {
    let shown = labels
        .iter()
        .take(12)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    format!("Choose a more specific topic: {shown}")
}

fn resolve_help(world: &mut World, dir: &Path, query: &str, wizard: bool, actor: Entity) -> String {
    let trimmed = query.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.is_empty() || matches!(lower.as_str(), "topics" | "commands" | "search") {
        return render(dir, query, wizard).unwrap_or_else(|error| error);
    }
    if let Some(words) = lower.strip_prefix("search ") {
        let words: Vec<_> = words.split_whitespace().collect();
        if words.is_empty() {
            return "Use: help search <words>".into();
        }
        let static_text = render(dir, query, wizard).unwrap_or_else(|error| error);
        let items = crafting::build(world, actor, wizard)
            .map(|index| crafting::search_items(&index, &words))
            .unwrap_or_default();
        return merge_search(static_text, items);
    }
    let topics = match visible_topics(dir, wizard) {
        Ok(topics) => topics,
        Err(error) => return error,
    };
    if let Some((label, tag)) = disambiguated(trimmed) {
        if let Some(page) = tagged_help(world, dir, &topics, label, tag, wizard, actor) {
            return page;
        }
    }
    if let Some(topic) = topics
        .iter()
        .find(|t| t.names().any(|n| n.eq_ignore_ascii_case(&lower)))
    {
        return static_page(dir, topic).unwrap_or_else(|error| error);
    }
    let (index, craft_error) = match crafting::build(world, actor, wizard) {
        Ok(index) => (Some(index), None),
        Err(error) => (None, Some(error)),
    };
    if let Some(index) = index.as_ref() {
        match crafting::lookup(index, trimmed) {
            crafting::Lookup::Single(card) => return card,
            crafting::Lookup::Ambiguous(mut names) => {
                names.sort();
                names.dedup();
                return choose(&names);
            }
            crafting::Lookup::None => {}
        }
    }
    let hits = collect_prefix_hits(&topics, index.as_ref(), trimmed, &lower);
    match hits.as_slice() {
        [] => craft_error.unwrap_or_else(|| {
            "No such help topic. Type help to browse, or help search <words>.".into()
        }),
        [one] => render_prefix_hit(dir, &topics, index.as_ref(), one),
        many => choose(&choice_labels(many)),
    }
}

fn answer_help(world: &mut World, mut cursor: Local<MessageCursor<EngineCommand>>) {
    let requests: Vec<_> = cursor
        .read(world.resource::<Messages<EngineCommand>>())
        .filter_map(|request| match &request.command {
            Command::Help { topic } => Some((request.client, topic.clone())),
            _ => None,
        })
        .collect();
    for (client, topic) in requests {
        if world.get::<grim::Player>(client).is_none() {
            continue;
        }
        let Some(character) = world.get::<grim::Character>(client) else {
            continue;
        };
        let wizard = character.is_admin();
        let dir = world.resource::<HelpDir>().0.clone();
        let text = resolve_help(world, &dir, &topic, wizard, client);
        world.write_message(InfoMessage {
            target: client,
            text,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reloads_text_and_filters_wizard_topics_and_paths() {
        let dir = std::env::temp_dir().join(format!("grim-help-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.json"), r#"[
          {"id":"drink","title":"Drinking","category":"Items","file":"drink.md","aliases":["water"]},
          {"id":"copyover","title":"Hot restart","category":"Wizard","file":"copyover.md","wizard":true},
          {"id":"bad","title":"Bad path","category":"Items","file":"../outside.md"}
        ]"#).unwrap();
        std::fs::write(dir.join("drink.md"), "Drink water.").unwrap();
        std::fs::write(dir.join("copyover.md"), "Restart live connections.").unwrap();
        assert!(render(&dir, "WATER", false)
            .unwrap()
            .contains("Drink water."));
        std::fs::write(dir.join("drink.md"), "Updated immediately.").unwrap();
        assert!(render(&dir, "drink", false)
            .unwrap()
            .contains("Updated immediately."));
        assert!(!render(&dir, "", false).unwrap().contains("copyover"));
        assert!(!render(&dir, "search restart", false)
            .unwrap()
            .contains("copyover"));
        assert!(render(&dir, "copyover", true)
            .unwrap()
            .contains("Restart live"));
        assert!(render(&dir, "bad", false).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn write_drink_help(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("index.json"),
            r#"[{"id":"drink","title":"Drinking","category":"Items","file":"drink.md"}]"#,
        )
        .unwrap();
        std::fs::write(dir.join("drink.md"), "Drink water.").unwrap();
    }

    #[test]
    fn prefix_help_survives_crafting_catalog_failure() {
        let dir = std::env::temp_dir().join(format!("grim-help-craft-fail-{}", std::process::id()));
        write_drink_help(&dir);
        let missing =
            std::env::temp_dir().join(format!("grim-help-no-craft-{}", std::process::id()));
        std::fs::create_dir_all(missing.join("areas")).unwrap();
        let mut world = World::new();
        world.insert_resource(crate::seed::AreaBlueprintDir(missing.join("areas")));
        let actor = world.spawn_empty().id();
        let drink = resolve_help(&mut world, &dir, "dri", false, actor);
        assert!(drink.contains("Drink water."), "{drink}");
        let unknown = resolve_help(&mut world, &dir, "zzz", false, actor);
        assert_eq!(unknown, "Crafting recipes are unavailable.");
        std::fs::remove_dir_all(dir).unwrap();
        std::fs::remove_dir_all(missing).unwrap();
    }

    #[test]
    fn prefix_choice_keeps_colliding_labels() {
        let dir = std::env::temp_dir().join(format!("grim-help-collide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("index.json"),
            r#"[{"id":"chisel","title":"Chisel topic","category":"Items","file":"chisel.md"}]"#,
        )
        .unwrap();
        std::fs::write(dir.join("chisel.md"), "Static chisel help.").unwrap();
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut world = World::new();
        world.insert_resource(crate::seed::AreaBlueprintDir(data.join("areas")));
        let actor = world.spawn_empty().id();
        let text = resolve_help(&mut world, &dir, "chis", false, actor);
        assert!(text.contains("Choose a more specific topic:"), "{text}");
        assert!(text.contains("chisel (topic)"), "{text}");
        assert!(text.contains("chisel (chisel)"), "{text}");
        assert!(!text.contains("Static chisel help."), "{text}");
        let topic = resolve_help(&mut world, &dir, "chisel (topic)", false, actor);
        assert!(topic.contains("Static chisel help."), "{topic}");
        assert!(topic.contains("Chisel topic"), "{topic}");
        let craft = resolve_help(&mut world, &dir, "chisel (chisel)", false, actor);
        assert!(craft.contains("standard chisel"), "{craft}");
        assert!(!craft.contains("Static chisel help."), "{craft}");
        let mixed = resolve_help(&mut world, &dir, "Chisel (Chisel)", false, actor);
        assert!(mixed.contains("standard chisel"), "{mixed}");
        assert!(!mixed.contains("Static chisel help."), "{mixed}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
