mod harness;
use harness::{Mud, Session};
use std::time::Duration;

fn login(mud: &mut Mud, email: &str, name: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
    mud.edit_character(name, |c| c.roles.push(grim::Role::Admin));
    s
}

fn with_soulboy(mud: &mut Mud, email: &str, name: &str) -> Session {
    let s = login(mud, email, name);
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    s
}

fn mortal_with_soulboy(mud: &mut Mud, email: &str, name: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", "human", ""] {
        let _ = mud.send(s, line);
    }
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    s
}

fn assert_steps_left(text: &str) {
    assert!(
        text.contains("step left") || text.contains("steps left"),
        "expected singular or plural step count, got:\n{text}"
    );
}

#[test]
fn soulboy_hub_requires_device() {
    let mut mud = Mud::with_savage_soul();
    let bare = login(&mut mud, "barehub@example.com", "Barehub");
    for cmd in [
        "soulboy",
        "soulboy stats",
        "soulboy quests",
        "soulboy map",
        "soulboy help",
        "sb buyoff",
    ] {
        mud.send(bare, cmd).assert_contains("You need a Soulboy");
    }
}

#[test]
fn soulboy_hub_status_shows_character_and_walk() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "hub@example.com", "Hub");
    let hub = mud.send(s, "soulboy");
    hub.assert_contains("Soulboy Personal Terminal")
        .assert_contains("Hub")
        .assert_contains("XP:")
        .assert_contains("Credits:")
        .assert_contains("Medical Center Hub")
        .assert_contains("Quests:")
        .assert_contains("Quest points:")
        .assert_contains("Character: soulboy stats")
        .assert_contains("pecs | learn | buyoff | train")
        .assert_contains("World:     soulboy map")
        .assert_contains("Use 'soulboy help' for all commands.");
    mud.send(s, "soulboy status")
        .assert_contains("Soulboy Personal Terminal")
        .assert_contains("Hub");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.set_tick_step(Duration::from_millis(70));
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    let walking = mud.send(s, "soulboy");
    walking.assert_contains("Auto-walk:");
    assert_steps_left(walking.text());
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy stops auto-walk.");
}

#[test]
fn soulboy_hub_modules_and_settings() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "mods@example.com", "Mods");
    mud.send(s, "soulboy stats").assert_contains("Savage Soul");
    mud.send(s, "soulboy quests").assert_contains("Quest Log");
    mud.send(s, "soulboy pack")
        .assert_contains("You are carrying:");
    mud.send(s, "soulboy gear")
        .assert_contains("Wielding:")
        .assert_contains("Wearing:");
    mud.send(s, "soulboy race")
        .assert_contains("Human (Zister)");
    mud.send(s, "soulboy pecs")
        .assert_contains("Peculiarities")
        .assert_contains("Budget:")
        .assert_contains("free Combat slots");
    mud.send(s, "soulboy train").assert_contains("Unspent XP:");
    mud.send(s, "soulboy recipes").assert_contains("Recipes:");
    mud.send(s, "soulboy resources")
        .assert_contains("You carry no catalogued crafting supplies.");
    mud.send(s, "soulboy map").assert_contains("@");
    mud.send(s, "soulboy areas")
        .assert_contains("Areas (")
        .assert_contains("savsoul");
    mud.send(s, "soulboy who")
        .assert_contains("Players online (");
    mud.send(s, "soulboy where")
        .assert_contains("In your area (");
    mud.send(s, "soulboy where Foundry Concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "soulboy settings")
        .assert_contains("Config options:");
    mud.send(s, "soulboy settings colors off")
        .assert_contains("colors set to off.");
    mud.send(s, "soulboy settings a b c")
        .assert_contains("Use soulboy settings [key] [value].");
    mud.send(s, "soulboy help")
        .assert_contains("Soulboy Help")
        .assert_contains("pecs, learn, buyoff, train")
        .assert_contains("World and Settings:")
        .assert_contains("help soulboy");
}

#[test]
fn soulboy_hub_stats_and_map_keep_autowalk() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "keepwalk@example.com", "Keepwalk");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.set_tick_step(Duration::from_millis(70));
    mud.send(s, "soulboy walk Royal Oak Med Room")
        .assert_contains("Walking");
    mud.send(s, "soulboy stats")
        .assert_contains("Savage Soul")
        .assert_excludes("Soulboy stops auto-walk.")
        .assert_excludes("arrived at");
    mud.send(s, "soulboy map")
        .assert_contains("@")
        .assert_excludes("Soulboy stops auto-walk.")
        .assert_excludes("arrived at");
    let walking = mud.send(s, "soulboy");
    walking.assert_contains("Auto-walk:");
    assert_steps_left(walking.text());
    mud.send(s, "soulboy stop")
        .assert_contains("Soulboy stops auto-walk.");
}

#[test]
fn soulboy_who_and_where_hide_wizinvis_admin() {
    let mut mud = Mud::with_savage_soul();
    let wizard = with_soulboy(&mut mud, "hiddenhub@example.com", "Hiddenhub");
    let mortal = mortal_with_soulboy(&mut mud, "mortalhub@example.com", "Mortalhub");
    mud.send(wizard, "wizinvis")
        .assert_contains("invisibility on");
    mud.send(mortal, "soulboy who")
        .assert_contains("Players online (")
        .assert_excludes("Hiddenhub");
    mud.send(mortal, "soulboy where")
        .assert_contains("In your area (")
        .assert_excludes("Hiddenhub");
}

#[test]
fn help_soulboy_and_activate_cover_hub() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "helphub@example.com", "Helphub");
    mud.send(s, "help soulboy")
        .assert_contains("soulboy stats")
        .assert_contains("soulboy quests")
        .assert_contains("soulboy map")
        .assert_contains("soulboy find");
    mud.send(s, "help activate").assert_contains("help soulboy");
}

#[test]
fn activate_soulboy_aliases_open_hub() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "alias@example.com", "Alias");
    mud.send(s, "activate soulboy")
        .assert_contains("Soulboy Personal Terminal")
        .assert_contains("Alias");
    mud.send(s, "activate soulboy stats")
        .assert_contains("Savage Soul");
}

#[test]
fn bang_repeats_soulboy_gear_not_equipment() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "bang@example.com", "Bang");
    mud.send(s, "soulboy gear").assert_contains("Wielding:");
    mud.send(s, "drop soulboy").assert_contains("Soulboy");
    mud.send(s, "get soulboy").assert_contains("Soulboy");
    mud.send(s, "soulboy gear").assert_contains("Wielding:");
    mud.drop_carried("Bang", "Soulboy");
    mud.send(s, "!").assert_contains("You need a Soulboy");
}

#[test]
fn queued_soulboy_gear_does_not_edit_description() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "deschub@example.com", "Deschub");
    let _ = mud.send(s, "look");
    mud.enqueue(s, "soulboy gear");
    mud.tick_once();
    mud.enqueue(s, "desc edit");
    mud.tick_once();
    for _ in 0..16 {
        mud.tick_once();
    }
    let _ = mud.send(s, ".s");
    let _ = mud.send(s, "@save");
    mud.send(s, "desc").assert_excludes("equipment");
}

#[test]
fn soulboy_quests_accept_is_read_only() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "qread@example.com", "Qread");
    mud.send(s, "goto foundry-works:foundry-concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "soulboy quests accept")
        .assert_contains("Quest Log")
        .assert_excludes("battered work slip");
    mud.send(s, "quests")
        .assert_contains("Available Lead")
        .assert_excludes("Active Quest");
}

fn ticks_until_body(mud: &mut Mud, name: &str) -> u32 {
    for ticks in 1..=6 {
        mud.tick_once();
        if mud.saved_character(name).game_state["savage_soul"]["attribute_levels"]["body"] == 1 {
            return ticks;
        }
    }
    panic!("{name} body did not train within 6 ticks");
}

#[test]
fn soulboy_train_persists_on_the_same_tick() {
    let mut mud = Mud::with_savage_soul();
    let direct = login(&mut mud, "directhub@example.com", "Directhub");
    let s = with_soulboy(&mut mud, "trainhub@example.com", "Trainhub");
    let before = mud.saved_character("Trainhub");
    let xp_before = before.game_state["savage_soul"]["total_xp"].clone();
    mud.enqueue(direct, "train body");
    let direct_ticks = ticks_until_body(&mut mud, "Directhub");
    mud.enqueue(s, "soulboy train body");
    let soulboy_ticks = ticks_until_body(&mut mud, "Trainhub");
    assert_eq!(soulboy_ticks, direct_ticks);
    let saved = mud.saved_character("Trainhub");
    assert_eq!(
        saved.game_state["savage_soul"]["attribute_levels"]["body"],
        1
    );
    assert_eq!(saved.game_state["savage_soul"]["total_xp"], xp_before);
    mud.recv(s).assert_contains("body is now 6");
    mud.send(s, "soulboy stats")
        .assert_contains("Savage Soul")
        .assert_contains("500 unspent");
    mud.send(s, "soulboy pecs")
        .assert_contains("Peculiarities")
        .assert_contains("Budget:");
}

#[test]
fn soulboy_unknown_module_args_return_clean_errors() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "badarg@example.com", "Badarg");
    mud.send(s, "soulboy train nonexistent")
        .assert_contains("Unknown attribute 'nonexistent'. Trainable attributes:");
    mud.send(s, "soulboy race nonexistent")
        .assert_contains("Unknown race. Use races to list choices.");
    mud.send(s, "soulboy crafting nonexistent")
        .assert_contains("No recipe by that name.");
}

#[test]
fn sb_shortcut_opens_hub_and_modules() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "sbhub@example.com", "Sbhub");
    mud.send(s, "sb")
        .assert_contains("Soulboy Personal Terminal")
        .assert_contains("Sbhub");
    mud.send(s, "sb stats").assert_contains("Savage Soul");
    mud.send(s, "sb quests").assert_contains("Quest Log");
    mud.send(s, "sb find Foundry Concourse")
        .assert_contains("Foundry Concourse");
    mud.send(s, "help sb")
        .assert_contains("Soulboy personal hub")
        .assert_contains("soulboy stats");
}

#[test]
fn sb_walk_stop_and_stats_keep_autowalk() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "sbwalk@example.com", "Sbwalk");
    mud.send(s, "goto southfield:southfieldcityeast02")
        .assert_contains("East Southfield");
    mud.set_tick_step(Duration::from_millis(70));
    mud.send(s, "sb walk Royal Oak Med Room")
        .assert_contains("Walking");
    mud.send(s, "sb stats")
        .assert_contains("Savage Soul")
        .assert_excludes("Soulboy stops auto-walk.")
        .assert_excludes("arrived at");
    let walking = mud.send(s, "sb");
    walking.assert_contains("Auto-walk:");
    assert_steps_left(walking.text());
    mud.send(s, "sb stop")
        .assert_contains("Soulboy stops auto-walk.");
}

fn login_race(mud: &mut Mud, email: &str, name: &str, race: &str) -> Session {
    let (s, _) = mud.connect();
    for line in [email, "y", "secretpw", "c", name, "1", race, ""] {
        let _ = mud.send(s, line);
    }
    mud.edit_character(name, |c| c.roles.push(grim::Role::Admin));
    s
}

fn with_soulboy_race(mud: &mut Mud, email: &str, name: &str, race: &str) -> Session {
    let s = login_race(mud, email, name, race);
    mud.send(s, "east")
        .assert_contains("Sue gives you a Soulboy");
    s
}

#[test]
fn soulboy_pecs_learn_train_and_score_are_self_explanatory() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "clearpecs@example.com", "Clearpecs");
    mud.send(s, "sb pecs")
        .assert_contains("Budget:")
        .assert_contains("free Combat slots (C)")
        .assert_contains("unspent XP")
        .assert_contains("Next purchase costs:")
        .assert_contains("brainy")
        .assert_contains("[0/1]")
        .assert_contains("+1 Intellect, -1 Strength")
        .assert_contains("unarmed fighter")
        .assert_contains("[0/3]")
        .assert_contains("quickness")
        .assert_contains("Use: learn <name> (or sb learn <name>)");
    mud.send(s, "sb stats")
        .assert_contains("Peculiarities: none")
        .assert_excludes("{")
        .assert_excludes("}");
    mud.send(s, "score")
        .assert_contains("Peculiarities: none")
        .assert_excludes("{")
        .assert_excludes("}");
    mud.send(s, "sb learn").assert_contains(
        "Use learn <name> (or sb learn <name>). Type pecs to see options, effects, and costs.",
    );
    mud.send(s, "sb learn quickness")
        .assert_contains("Learned quickness level 1/3 (used 1 free Combat slot,")
        .assert_contains("left).");
    mud.send(s, "sb stats")
        .assert_contains("Peculiarities: quickness 1")
        .assert_excludes("{")
        .assert_excludes("}");
    mud.send(s, "sb learn brutish")
        .assert_contains("Learned brutish level 1/1");
    mud.send(s, "sb learn brutish")
        .assert_contains("You already have brutish")
        .assert_contains("max level 1");
    mud.send(s, "sb pecs")
        .assert_contains("brutish          [1/1]")
        .assert_contains("(owned)")
        .assert_contains("(locked: already have brutish)");
    mud.send(s, "sb train brutish")
        .assert_contains("'brutish' is a Peculiarity, not an attribute. Use: learn brutish");
    mud.send(s, "train brutish")
        .assert_contains("'brutish' is a Peculiarity, not an attribute. Use: learn brutish");
    mud.send(s, "sb train nope")
        .assert_contains("Unknown attribute 'nope'. Trainable attributes:");
}

#[test]
fn soulboy_learn_slots_buyoff_and_blocks_are_exact() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy(&mut mud, "slotcopy@example.com", "Slotcopy");
    mud.send(s, "soulboy")
        .assert_contains("pecs | learn | buyoff | train");
    mud.send(s, "soulboy help")
        .assert_contains("pecs, learn, buyoff, train");
    mud.send(s, "sb learn quickness")
        .assert_contains("Learned quickness level 1/3");
    mud.send(s, "sb learn brutish")
        .assert_contains("1 slot left");
    mud.send(s, "sb pecs")
        .assert_contains("1 free Combat slot (C)")
        .assert_excludes("1 free Combat slots");
    mud.send(s, "learn brainy")
        .assert_contains("you already have brutish")
        .assert_excludes("from your species");
    mud.send(s, "sb learn quickness")
        .assert_contains("Learned quickness level 2/3");
    mud.send(s, "sb learn quickness")
        .assert_contains("Learned quickness level 3/3")
        .assert_contains("spent 100 XP");
    mud.send(s, "sb learn quickness")
        .assert_contains("quickness is already at its maximum level (3/3).");
    mud.send(s, "train unarmed fighter")
        .assert_contains("Use: learn unarmed fighter");
    mud.send(s, "train faith")
        .assert_contains(
            "Faith cannot be independently trained. It changes through applicable Peculiarities and effects.",
        )
        .assert_excludes(";");

    let broke = with_soulboy(&mut mud, "brokec@example.com", "Brokec");
    mud.send(broke, "train body")
        .assert_contains("body is now 6");
    mud.send(broke, "train body")
        .assert_contains("body is now 7");
    mud.send(broke, "train intellect")
        .assert_contains("intellect is now 6");
    mud.send(broke, "train intellect")
        .assert_contains("intellect is now 7");
    mud.send(broke, "train intellect")
        .assert_contains("intellect is now 8");
    mud.send(broke, "learn quickness")
        .assert_contains("Learned quickness level 1/3");
    mud.send(broke, "learn quickness")
        .assert_contains("Learned quickness level 2/3");
    mud.send(broke, "learn quickness")
        .assert_contains("Learned quickness level 3/3");
    mud.send(broke, "learn unarmed fighter")
        .assert_contains("You have 0 free Combat slots left and need 100 unspent XP.");

    let morlock = with_soulboy_race(
        &mut mud,
        "morlockbrainy@example.com",
        "Morlockbrainy",
        "morlock",
    );
    mud.send(morlock, "sb learn brainy")
        .assert_contains("brutish from your species");

    let sheltie = with_soulboy_race(
        &mut mud,
        "sheltiepecs@example.com",
        "Sheltiepecs",
        "human-sheltie",
    );
    mud.send(sheltie, "sb pecs")
        .assert_contains("(blocked: No Mutations)");
    mud.send(sheltie, "learn quickness")
        .assert_contains("No Mutations");
    mud.send(sheltie, "sb buyoff no mutations")
        .assert_contains("Bought off no mutations");
}

#[test]
fn soulboy_morlock_pecs_show_species_brutish() {
    let mut mud = Mud::with_savage_soul();
    let s = with_soulboy_race(
        &mut mud,
        "morlockpecs@example.com",
        "Morlockpecs",
        "morlock",
    );
    mud.send(s, "sb pecs")
        .assert_contains("brutish          [1/1]")
        .assert_contains("(owned: Morlock)")
        .assert_contains("brainy")
        .assert_contains("(locked: already have brutish)");
    mud.send(s, "sb learn brutish")
        .assert_contains("You already have brutish from your species")
        .assert_contains("max level 1");
    mud.send(s, "sb stats")
        .assert_contains("Peculiarities: brutish 1 (Morlock)")
        .assert_excludes("{")
        .assert_excludes("}");
}
