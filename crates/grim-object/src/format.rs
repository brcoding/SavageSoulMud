//! Categorized, stacked inventory formatting and a canonical carried-object snapshot.

use bevy::prelude::*;
use grim_actor::StoredObject;
use grim_core::components::{
    Description, ItemCondition, Keywords, Name as GrimName, RoomDescription,
};
use std::collections::BTreeMap;

use crate::object::{CarriedBy, Object};

/// One inventory heading and its colour markup.
pub struct InventoryCategory {
    pub name: &'static str,
    pub color: &'static str,
}

/// One carried row after the game has chosen a label and category.
pub struct InventoryItem<'a> {
    pub label: String,
    pub category: &'a str,
}

/// Player-facing strings for empty, header, and total lines.
pub struct InventoryStyle {
    pub empty: &'static str,
    pub header: &'static str,
    pub total_label: &'static str,
}

impl Default for InventoryStyle {
    fn default() -> Self {
        Self {
            empty: "You are carrying nothing.",
            header: "{MYou are carrying:{x",
            total_label: "{MTotal:{x",
        }
    }
}

/// Group `items` by `categories` order, stack identical labels, and total the pack.
pub fn format_categorized(
    items: &[InventoryItem<'_>],
    categories: &[InventoryCategory],
    style: &InventoryStyle,
) -> String {
    if items.is_empty() {
        return style.empty.into();
    }
    let mut buckets: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    for item in items {
        *buckets
            .entry(item.category)
            .or_default()
            .entry(item.label.clone())
            .or_default() += 1;
    }
    let mut lines = vec![style.header.into()];
    for cat in categories {
        let Some(rows) = buckets.get(cat.name) else {
            continue;
        };
        lines.push(format!("  {}{}:{{x", cat.color, cat.name));
        for (label, count) in rows {
            if *count == 1 {
                lines.push(format!("    {label}"));
            } else {
                lines.push(format!("    {label} {{Wx{count}{{x"));
            }
        }
    }
    let total = items.len();
    lines.push(if total == 1 {
        format!("{} {{W1{{x item", style.total_label)
    } else {
        format!("{} {{W{total}{{x items", style.total_label)
    });
    lines.join("\n")
}

/// Snapshot every object `actor` carries, including entity ids.
pub fn carried_objects(world: &mut World, actor: Entity) -> Vec<(Entity, StoredObject)> {
    world
        .query_filtered::<(
            Entity,
            &GrimName,
            Option<&Description>,
            Option<&Keywords>,
            Option<&RoomDescription>,
            Option<&ItemCondition>,
            &CarriedBy,
        ), With<Object>>()
        .iter(world)
        .filter(|(_, _, _, _, _, _, held)| held.carrier == actor)
        .map(|(entity, name, desc, keys, line, condition, _)| {
            (
                entity,
                StoredObject {
                    condition: condition.cloned(),
                    name: name.0.clone(),
                    description: desc.map(|d| d.0.clone()).unwrap_or_default(),
                    keywords: keys.map(|k| k.0.clone()).unwrap_or_default(),
                    room_description: line.map(|l| l.0.clone()).unwrap_or_default(),
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATS: &[InventoryCategory] = &[
        InventoryCategory {
            name: "Weapons",
            color: "{R",
        },
        InventoryCategory {
            name: "Other",
            color: "{w",
        },
    ];

    fn item<'a>(label: &str, category: &'a str) -> InventoryItem<'a> {
        InventoryItem {
            label: label.into(),
            category,
        }
    }

    #[test]
    fn empty_pack_uses_style_empty() {
        let text = format_categorized(&[], CATS, &InventoryStyle::default());
        assert_eq!(text, "You are carrying nothing.");
    }

    #[test]
    fn stacks_identical_labels() {
        let items = [
            item("scrap iron", "Other"),
            item("scrap iron", "Other"),
            item("power cell", "Other"),
        ];
        let text = format_categorized(&items, CATS, &InventoryStyle::default());
        assert!(text.contains("scrap iron {Wx2{x"), "{text}");
        assert!(text.contains("    power cell"), "{text}");
        assert!(!text.contains("power cell {Wx"), "{text}");
    }

    #[test]
    fn orders_categories_as_given() {
        let items = [item("coin", "Other"), item("knife", "Weapons")];
        let text = format_categorized(&items, CATS, &InventoryStyle::default());
        let weapons = text.find("{RWeapons:{x").expect("weapons");
        let other = text.find("{wOther:{x").expect("other");
        assert!(weapons < other, "{text}");
    }

    #[test]
    fn singular_and_plural_totals() {
        let one = format_categorized(&[item("coin", "Other")], CATS, &InventoryStyle::default());
        assert!(one.contains("{MTotal:{x {W1{x item"), "{one}");
        assert!(!one.contains("items"), "{one}");
        let two = format_categorized(
            &[item("coin", "Other"), item("rock", "Other")],
            CATS,
            &InventoryStyle::default(),
        );
        assert!(two.contains("{MTotal:{x {W2{x items"), "{two}");
    }
}
