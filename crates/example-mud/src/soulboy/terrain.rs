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

const IMPASSABLE: &[&str] = &[
    "bottomless chasm",
    "sheer cliff",
    "molten lava",
    "lava pool",
    "magma",
    "impassable",
    "endless void",
];
const WATER_DESC: &[&str] = &[
    "surface of the water",
    "underwater",
    "submerged",
    "deep water",
    "open water",
    "treading water",
    "swim across",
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

fn has_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// Classify a room. Explicit tags win, then water, rough, and impassable cues.
pub fn classify_room(room: &Room, explicit: Option<&RoomTerrain>) -> RoomTerrain {
    if let Some(t) = explicit {
        return *t;
    }
    let slug = room.friendly_id.to_lowercase();
    let name = room.name.to_lowercase();
    let desc = room.description.to_lowercase();
    if has_any(&desc, IMPASSABLE) {
        return RoomTerrain::Impassable;
    }
    let dry = has_any(&slug, DRY) || has_any(&name, DRY);
    if !dry && (slug.contains("water") || has_any(&desc, WATER_DESC)) {
        return RoomTerrain::Water;
    }
    if has_any(&desc, ROUGH) || has_any(&slug, ROUGH) || has_any(&name, ROUGH) {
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
}
