//! Room terrain tags used by Soulboy routing.
use bevy::prelude::*;
use grim::Room;
use serde::Deserialize;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoomTerrain {
    Normal,
    Rough,
    Water,
    Impassable,
}

const IMPASSABLE: &[&str] = &["molten lava", "lava pool", "impassable"];
const WATER_DESC: &[&str] = &[
    "surface of the water",
    "underwater",
    "submerged",
    "deep water",
    "open water",
    "treading water",
    "swim across",
    "muck filled lake",
];
const DRY: &[&str] = &[
    "dock",
    "docks",
    "pier",
    "bridge",
    "shore",
    "shoreline",
    "bank",
    "tunnel",
];
const ROUGH: &[&str] = &[
    "swamp",
    "bog",
    "marsh",
    "mire",
    "quicksand",
    "muddy",
    "mud-slick",
    "toxic",
    "acid",
    "radioactive",
    "sewer",
    "brambles",
    "thorns",
    "rubble",
    "sludge",
    "pit of spiders",
];
const ROUGH_SLUG: &[&str] = &["marsh", "swamp", "bog", "sewer", "sludge"];

fn ascii_words(text: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim().to_string()
}

fn has_phrase(text: &str, cue: &str) -> bool {
    let hay = format!(" {} ", ascii_words(text));
    let needle = format!(" {} ", ascii_words(cue));
    needle.len() > 2 && hay.contains(&needle)
}

fn has_any_phrase(text: &str, cues: &[&str]) -> bool {
    cues.iter().any(|c| has_phrase(text, c))
}

fn has_any_sub(text: &str, cues: &[&str]) -> bool {
    cues.iter().any(|c| text.contains(c))
}

/// Classify a room. Explicit tags win, then water, rough, and impassable cues.
pub fn classify_room(room: &Room, explicit: Option<&RoomTerrain>) -> RoomTerrain {
    if let Some(t) = explicit {
        return *t;
    }
    let slug = room.friendly_id.to_lowercase();
    let name = room.name.to_lowercase();
    let desc = room.description.to_lowercase();
    if has_any_phrase(&desc, IMPASSABLE) || has_any_phrase(&name, IMPASSABLE) {
        return RoomTerrain::Impassable;
    }
    let dry = has_any_sub(&slug, DRY) || has_any_phrase(&name, DRY);
    if !dry && has_any_phrase(&desc, WATER_DESC) {
        return RoomTerrain::Water;
    }
    if has_any_phrase(&desc, ROUGH)
        || has_any_phrase(&name, ROUGH)
        || has_any_sub(&slug, ROUGH_SLUG)
    {
        return RoomTerrain::Rough;
    }
    RoomTerrain::Normal
}

pub(crate) fn room_terrain(world: &World, room: Entity) -> RoomTerrain {
    let Some(r) = world.get::<Room>(room) else {
        return RoomTerrain::Impassable;
    };
    classify_room(r, world.get::<RoomTerrain>(room))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(slug: &str, name: &str, desc: &str) -> Room {
        Room {
            id: grim::GrimId::new(),
            friendly_id: slug.into(),
            name: name.into(),
            description: desc.into(),
            area: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn classifies_lake_docks_slag_and_overrides() {
        let water = room(
            "morlocklakewater02",
            "South Tully Lake",
            "The surface of the water bubbles.",
        );
        assert_eq!(classify_room(&water, None), RoomTerrain::Water);
        let docks = room(
            "morlocklakedock",
            "Tully Lake Docks",
            "The dock stands precariously out in the water.",
        );
        assert_eq!(classify_room(&docks, None), RoomTerrain::Normal);
        let slag = room(
            "slagpit",
            "Slag Pit Nest",
            "Heat rolls up from the slag pit.",
        );
        assert_eq!(classify_room(&slag, None), RoomTerrain::Normal);
        let muddy = room("bogpath", "Bog Path", "The trail is muddy and thick.");
        assert_eq!(classify_room(&muddy, None), RoomTerrain::Rough);
        let swamp = room("marsh01", "Misty Ruins", "Reeds fill the swamp.");
        assert_eq!(classify_room(&swamp, None), RoomTerrain::Rough);
        assert_eq!(
            classify_room(&slag, Some(&RoomTerrain::Impassable)),
            RoomTerrain::Impassable
        );
        let lava = room("pit", "Cave", "A pool of molten lava blocks the way.");
        assert_eq!(classify_room(&lava, None), RoomTerrain::Impassable);
    }

    #[test]
    fn rejects_terrain_false_positives() {
        let mill = room("watermill", "Watermill", "A dry mill with a wooden wheel.");
        assert_eq!(classify_room(&mill, None), RoomTerrain::Normal);
        let garden = room(
            "garden",
            "Placid Garden",
            "You admire the placid pool and boggle at the flowers.",
        );
        assert_eq!(classify_room(&garden, None), RoomTerrain::Normal);
        let cliff = room(
            "ridgepath",
            "Ridge Path",
            "A sheer cliff rises in the distance.",
        );
        assert_eq!(classify_room(&cliff, None), RoomTerrain::Normal);
        let tagged = room("pit", "Cave", "A dry cave.");
        assert_eq!(
            classify_room(&tagged, Some(&RoomTerrain::Impassable)),
            RoomTerrain::Impassable
        );
        let lava = room("pit", "Cave", "A pool of molten lava blocks the way.");
        assert_eq!(classify_room(&lava, None), RoomTerrain::Impassable);
        let lake = room(
            "morlocklakewater02",
            "South Tully Lake",
            "The surface of the water bubbles with an unusual green hue.",
        );
        assert_eq!(classify_room(&lake, None), RoomTerrain::Water);
        let marsh = room(
            "zombiemarsh01",
            "Misty Ruins",
            "Mist rises up like a wall in all directions.",
        );
        assert_eq!(classify_room(&marsh, None), RoomTerrain::Rough);
    }
}
