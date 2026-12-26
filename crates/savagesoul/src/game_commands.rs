//! Game-owned command vocabulary and extensions to ordinary engine verbs.
use bevy::prelude::*;
use grim::{events::Command, Cardinal, CommandRegistry};

const GAME_WORDS: &[&str] = &[
    "creator",
    "rebuild",
    "respec",
    "race",
    "races",
    "buyoff",
    "ask",
    "talk",
    "score",
    "stats",
    "train",
    "pecs",
    "learn",
    "wield",
    "wear",
    "hold",
    "remove",
    "attack",
    "kill",
    "stop",
    "defend",
    "rest",
    "recover",
    "task",
    "soulheal",
    "awardxp",
    "awardcredits",
    "createitem",
    "exchange",
    "drink",
    "eat",
    "disarm",
    "activate",
    "trample",
    "stomp",
    "screenreader",
    "combatlog",
    "prompt",
    "spawns",
    "put",
    "place",
    "sit",
    "lie",
    "lay",
    "stand",
    "hack",
    "craft",
    "reduce",
    "recipes",
    "reductions",
    "resources",
    "press",
    "intermud",
    "i3",
    "imud",
    "zebedee",
    "i2",
    "protocols",
    "grapevine",
    "gv",
    "gather",
    "mine",
    "chop",
    "salvage",
    "forage",
    "workshop",
    "milestones",
    "deliver",
    "quest",
    "quests",
    "accept",
    "soulboy",
    "autowalk",
    "regenerate",
    "zap",
    "peace",
];

pub(crate) fn register(app: &mut App) {
    let Some(mut registry) = app
        .world_mut()
        .get_resource_mut::<CommandRegistry<Command>>()
    else {
        return;
    };
    register_words(&mut registry, GAME_WORDS);
    registry.replace("inventory", |_| {
        Some(Command::SavageSoul {
            verb: "inventory".into(),
            arg: String::new(),
        })
    });
    registry.replace("inv", |_| {
        Some(Command::SavageSoul {
            verb: "inventory".into(),
            arg: String::new(),
        })
    });
    registry.register("sb", |rest| {
        Some(Command::SavageSoul {
            verb: "soulboy".into(),
            arg: rest.into(),
        })
    });
    registry.deprioritize("sb");
    registry.replace("look", look);
    registry.replace("read", |rest| {
        (!rest.is_empty()).then(|| look(rest)).flatten()
    });
    registry.replace("get", get);
    registry.replace("open", |rest| door(rest, true));
    registry.replace("close", |rest| door(rest, false));
    registry.replace("tell", tell);
    registry.replace("whisper", tell);
    registry.replace("equipment", equipment);
    registry.replace("eq", equipment);
}

fn equipment(rest: &str) -> Option<Command> {
    if rest.is_empty() {
        Some(Command::Equipment)
    } else {
        Some(Command::SavageSoul {
            verb: "equip".into(),
            arg: rest.into(),
        })
    }
}

fn get(rest: &str) -> Option<Command> {
    if rest.is_empty() {
        return None;
    }
    Some(if rest.to_ascii_lowercase().contains(" from ") {
        Command::SavageSoul {
            verb: "get_from".into(),
            arg: rest.into(),
        }
    } else {
        Command::Get {
            target: rest.into(),
        }
    })
}

fn tell(rest: &str) -> Option<Command> {
    let rest = rest.trim();
    let (target, text) = rest.split_once(' ')?;
    if target.trim().is_empty() || text.trim().is_empty() {
        return None;
    }
    Some(Command::SavageSoul {
        verb: "tell".into(),
        arg: rest.into(),
    })
}

fn register_words(registry: &mut CommandRegistry<Command>, words: &[&str]) {
    for word in words {
        let verb = (*word).to_string();
        registry.register(word, move |rest| {
            Some(Command::SavageSoul {
                verb: verb.clone(),
                arg: rest.into(),
            })
        });
        registry.deprioritize(word);
    }
}

fn look(rest: &str) -> Option<Command> {
    let lower = rest.to_ascii_lowercase();
    Some(
        if [
            "desk",
            "drawer",
            "wooden desk",
            "in desk",
            "in drawer",
            "in wooden desk",
        ]
        .contains(&lower.as_str())
        {
            Command::SavageSoul {
                verb: "inspect".into(),
                arg: lower,
            }
        } else if ["work slip", "battered work slip"].contains(&lower.as_str()) {
            Command::SavageSoul {
                verb: "read_work_slip".into(),
                arg: rest.into(),
            }
        } else if ["note", "dagger note", "paper", "slip"].contains(&lower.as_str()) {
            Command::SavageSoul {
                verb: "read_note".into(),
                arg: rest.into(),
            }
        } else {
            Command::Look {
                target: (!rest.is_empty()).then(|| rest.into()),
            }
        },
    )
}

fn door(rest: &str, open: bool) -> Option<Command> {
    if rest.is_empty() {
        return None;
    }
    Some(match (Cardinal::parse(rest), open) {
        (Some(direction), true) => Command::Open { direction },
        (Some(direction), false) => Command::Close { direction },
        (None, _) => Command::SavageSoul {
            verb: if open { "open_object" } else { "close_object" }.into(),
            arg: rest.into(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_commands_preserve_engine_prefixes_and_directional_doors() {
        let mut app = App::new();
        app.add_plugins(grim::GrimHeadlessPlugins);
        register(&mut app);
        let registry = app.world().resource::<CommandRegistry<Command>>();
        assert_eq!(
            registry.resolve("n", ""),
            Some(Command::Move {
                direction: Cardinal::North
            })
        );
        assert!(
            matches!(registry.resolve("l", "desk"), Some(Command::SavageSoul { verb, .. }) if verb == "inspect")
        );
        assert!(matches!(
            registry.resolve("open", "east"),
            Some(Command::Open { .. })
        ));
        assert!(
            matches!(registry.resolve("get", "all from corpse"), Some(Command::SavageSoul { verb, .. }) if verb == "get_from")
        );
        assert!(matches!(
            registry.resolve("read", "sign"),
            Some(Command::Look { .. })
        ));
        assert!(matches!(
            registry.resolve("read", "board"),
            Some(Command::Look { .. })
        ));
        assert!(
            matches!(registry.resolve("quests", ""), Some(Command::SavageSoul { verb, .. }) if verb == "quests")
        );
        assert!(
            matches!(registry.resolve("accept", ""), Some(Command::SavageSoul { verb, .. }) if verb == "accept")
        );
        assert_eq!(registry.resolve("q", ""), Some(Command::Quit));
        assert!(matches!(
            registry.resolve("kill", "rat"),
            Some(Command::SavageSoul { .. })
        ));
        assert!(
            !matches!(registry.resolve("g", "lantern"), Some(Command::SavageSoul { verb, .. }) if verb == "gather")
        );
        assert!(matches!(
            registry.resolve("d", ""),
            Some(Command::Move {
                direction: Cardinal::Down
            })
        ));
        assert!(
            matches!(registry.resolve("gather", "hull"), Some(Command::SavageSoul { verb, .. }) if verb == "gather")
        );
        assert_eq!(
            registry.resolve("w", ""),
            Some(Command::Move {
                direction: Cardinal::West
            })
        );
        assert_eq!(
            registry.resolve("s", ""),
            Some(Command::Move {
                direction: Cardinal::South
            })
        );
        assert_eq!(registry.resolve("a", ""), Some(Command::Areas));
        assert_eq!(registry.resolve("m", ""), Some(Command::Map));
        assert_eq!(
            registry.resolve("d", ""),
            Some(Command::Move {
                direction: Cardinal::Down
            })
        );
        assert!(matches!(
            registry.resolve("get", "lantern"),
            Some(Command::Get { .. })
        ));
        assert!(matches!(
            registry.resolve("g", "lantern"),
            Some(Command::Goto { .. })
        ));
        assert!(
            !matches!(registry.resolve("g", "lantern"), Some(Command::SavageSoul { verb, .. }) if verb == "gather" || verb == "gv")
        );
        assert!(
            matches!(registry.resolve("tell", "rigs what work?"), Some(Command::SavageSoul { verb, arg }) if verb == "tell" && arg == "rigs what work?")
        );
        assert!(
            matches!(registry.resolve("te", "rigs what work?"), Some(Command::SavageSoul { verb, .. }) if verb == "tell")
        );
        assert!(matches!(
            registry.resolve("t", "the Bold"),
            Some(Command::Title { .. })
        ));
        assert!(
            matches!(registry.resolve("whisper", "rigs what work?"), Some(Command::SavageSoul { verb, arg }) if verb == "tell" && arg == "rigs what work?")
        );
        assert!(
            matches!(registry.resolve("whisper", "Bob hi"), Some(Command::SavageSoul { verb, arg }) if verb == "tell" && arg == "Bob hi")
        );
    }

    #[test]
    fn plugin_commands_register_soulboy_and_autowalk() {
        let mut app = App::new();
        app.add_plugins(grim::GrimHeadlessPlugins);
        register(&mut app);
        let registry = app.world().resource::<CommandRegistry<Command>>();
        assert!(
            matches!(registry.resolve("soulboy", "find gate"), Some(Command::SavageSoul { verb, .. }) if verb == "soulboy")
        );
        assert!(
            matches!(registry.resolve("autowalk", "gate"), Some(Command::SavageSoul { verb, .. }) if verb == "autowalk")
        );
        assert!(
            matches!(registry.resolve("sb", ""), Some(Command::SavageSoul { verb, arg }) if verb == "soulboy" && arg.is_empty())
        );
        assert!(
            matches!(registry.resolve("sb", "stats"), Some(Command::SavageSoul { verb, arg }) if verb == "soulboy" && arg == "stats")
        );
        assert!(
            matches!(registry.resolve("sb", "walk gate"), Some(Command::SavageSoul { verb, arg }) if verb == "soulboy" && arg == "walk gate")
        );
        assert_eq!(
            registry.resolve("s", ""),
            Some(Command::Move {
                direction: Cardinal::South
            })
        );
        assert!(
            matches!(registry.resolve("i", ""), Some(Command::SavageSoul { verb, .. }) if verb == "inventory")
        );
        assert!(
            matches!(registry.resolve("inv", ""), Some(Command::SavageSoul { verb, .. }) if verb == "inventory")
        );
        assert!(
            matches!(registry.resolve("inventory", ""), Some(Command::SavageSoul { verb, .. }) if verb == "inventory")
        );
    }

    #[test]
    fn wizard_credit_and_item_commands_keep_engine_prefixes() {
        let mut app = App::new();
        app.add_plugins(grim::GrimHeadlessPlugins);
        register(&mut app);
        let registry = app.world().resource::<CommandRegistry<Command>>();
        assert!(
            matches!(registry.resolve("awardcredits", "self 1"), Some(Command::SavageSoul { verb, .. }) if verb == "awardcredits")
        );
        assert!(
            matches!(registry.resolve("createitem", "list"), Some(Command::SavageSoul { verb, .. }) if verb == "createitem")
        );
        assert_eq!(registry.resolve("a", ""), Some(Command::Areas));
        assert!(matches!(
            registry.resolve("c", ""),
            Some(cmd) if !matches!(cmd, Command::SavageSoul { .. })
        ));
    }

    #[test]
    fn wizard_combat_commands_keep_engine_prefixes() {
        let mut app = App::new();
        app.add_plugins(grim::GrimHeadlessPlugins);
        register(&mut app);
        let registry = app.world().resource::<CommandRegistry<Command>>();
        assert!(
            matches!(registry.resolve("zap", "rat"), Some(Command::SavageSoul { verb, .. }) if verb == "zap")
        );
        assert!(
            matches!(registry.resolve("peace", ""), Some(Command::SavageSoul { verb, .. }) if verb == "peace")
        );
        assert!(
            matches!(registry.resolve("pecs", ""), Some(Command::SavageSoul { verb, .. }) if verb == "pecs")
        );
        assert!(
            matches!(registry.resolve("pe", ""), Some(Command::SavageSoul { verb, .. }) if verb == "pecs")
        );
        assert!(
            matches!(registry.resolve("put", "item"), Some(Command::SavageSoul { verb, .. }) if verb == "put")
        );
        assert!(
            matches!(registry.resolve("prompt", ""), Some(Command::SavageSoul { verb, .. }) if verb == "prompt")
        );
        assert!(
            matches!(registry.resolve("zebedee", ""), Some(Command::SavageSoul { verb, .. }) if verb == "zebedee")
        );
        assert!(
            matches!(registry.resolve("z", ""), Some(Command::SavageSoul { verb, .. }) if verb == "zebedee")
        );
        assert!(
            !matches!(registry.resolve("p", ""), Some(Command::SavageSoul { verb, .. }) if verb == "peace")
        );
        assert_eq!(registry.resolve("q", ""), Some(Command::Quit));
        assert_eq!(
            registry.resolve("s", ""),
            Some(Command::Move {
                direction: Cardinal::South
            })
        );
    }

    #[test]
    fn equip_hold_and_engine_prefixes_resolve() {
        let mut app = App::new();
        app.add_plugins(grim::GrimHeadlessPlugins);
        register(&mut app);
        let registry = app.world().resource::<CommandRegistry<Command>>();
        assert_eq!(
            registry.resolve("e", ""),
            Some(Command::Move {
                direction: Cardinal::East
            })
        );
        assert_eq!(registry.resolve("eq", ""), Some(Command::Equipment));
        assert_eq!(registry.resolve("equip", ""), Some(Command::Equipment));
        assert_eq!(registry.resolve("equipment", ""), Some(Command::Equipment));
        assert!(
            matches!(registry.resolve("eq", "pickaxe"), Some(Command::SavageSoul { verb, arg }) if verb == "equip" && arg == "pickaxe")
        );
        assert!(
            matches!(registry.resolve("equip", "pickaxe"), Some(Command::SavageSoul { verb, arg }) if verb == "equip" && arg == "pickaxe")
        );
        assert!(
            matches!(registry.resolve("equipment", "pickaxe"), Some(Command::SavageSoul { verb, arg }) if verb == "equip" && arg == "pickaxe")
        );
        assert!(matches!(
            registry.resolve("h", ""),
            Some(Command::Help { .. })
        ));
        assert!(
            matches!(registry.resolve("hold", "pickaxe"), Some(Command::SavageSoul { verb, arg }) if verb == "hold" && arg == "pickaxe")
        );
        assert!(
            matches!(registry.resolve("ho", "pickaxe"), Some(Command::SavageSoul { verb, arg }) if verb == "hold" && arg == "pickaxe")
        );
    }
}
