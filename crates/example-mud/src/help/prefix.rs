//! Prefix hits and disambiguated help labels.
use super::{crafting, static_page, Topic};
use bevy::prelude::*;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PrefixHit {
    Static(String),
    Craft { id: String, name: String },
}

impl PrefixHit {
    fn label(&self) -> &str {
        match self {
            Self::Static(id) => id,
            Self::Craft { name, .. } => name,
        }
    }

    fn key(&self) -> String {
        match self {
            Self::Static(id) => format!("s:{id}"),
            Self::Craft { id, .. } => format!("c:{id}"),
        }
    }
}

pub(super) fn collect_prefix_hits(
    topics: &[Topic],
    index: Option<&crafting::Index>,
    query: &str,
    lower: &str,
) -> Vec<PrefixHit> {
    let mut hits: Vec<PrefixHit> = topics
        .iter()
        .filter(|t| t.names().any(|n| n.to_ascii_lowercase().starts_with(lower)))
        .map(|t| PrefixHit::Static(t.id.clone()))
        .collect();
    if let Some(index) = index {
        hits.extend(
            crafting::prefix_hits(index, query)
                .into_iter()
                .map(|(id, name)| PrefixHit::Craft { id, name }),
        );
    }
    hits.sort_by_key(|a| a.key());
    hits.dedup_by(|a, b| a.key() == b.key());
    hits
}

pub(super) fn choice_labels(hits: &[PrefixHit]) -> Vec<String> {
    let mut labels: Vec<String> = hits
        .iter()
        .map(|hit| {
            let base = hit.label();
            let clash = hits
                .iter()
                .filter(|other| other.label().eq_ignore_ascii_case(base))
                .count()
                > 1;
            if !clash {
                return base.to_string();
            }
            match hit {
                PrefixHit::Static(_) => format!("{base} (topic)"),
                PrefixHit::Craft { id, .. } => format!("{base} ({id})"),
            }
        })
        .collect();
    labels.sort();
    labels
}

pub(super) fn render_prefix_hit(
    dir: &Path,
    topics: &[Topic],
    index: Option<&crafting::Index>,
    hit: &PrefixHit,
) -> String {
    match hit {
        PrefixHit::Static(id) => topics
            .iter()
            .find(|t| t.id == *id)
            .map(|t| static_page(dir, t).unwrap_or_else(|error| error))
            .unwrap_or_else(|| {
                "No such help topic. Type help to browse, or help search <words>.".into()
            }),
        PrefixHit::Craft { id, .. } => index
            .and_then(|index| crafting::card_named(index, id))
            .unwrap_or_else(|| {
                "No such help topic. Type help to browse, or help search <words>.".into()
            }),
    }
}

pub(super) fn disambiguated(query: &str) -> Option<(&str, &str)> {
    let (label, tag) = query.trim().strip_suffix(')')?.rsplit_once(" (")?;
    let (label, tag) = (label.trim(), tag.trim());
    (!label.is_empty() && !tag.is_empty()).then_some((label, tag))
}

pub(super) fn tagged_help(
    world: &mut World,
    dir: &Path,
    topics: &[Topic],
    label: &str,
    tag: &str,
    wizard: bool,
    actor: Entity,
) -> Option<String> {
    if tag.eq_ignore_ascii_case("topic") {
        if let Some(topic) = topics.iter().find(|t| {
            t.id.eq_ignore_ascii_case(label) || t.names().any(|n| n.eq_ignore_ascii_case(label))
        }) {
            return Some(static_page(dir, topic).unwrap_or_else(|error| error));
        }
    }
    let index = crafting::build(world, actor, wizard).ok()?;
    let entry = index
        .entries
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(tag) && e.name.eq_ignore_ascii_case(label))?;
    crafting::card_named(&index, &entry.id)
}
