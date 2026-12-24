//! Auto-walk tick: cancel on manual movement and take the next step.
use super::autowalk::{
    cancel, now, open_visible_door, reply, stop_with, visible_closed_door, AutoWalk, AutoWalks,
    PendingStep, SelfCmd,
};
use super::terrain::{room_terrain, RoomTerrain};
use crate::hooks::hooks;
use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;
use grim_actor::{InRoom, Player};
use grim_command::CommandRegistry;
use grim_core::components::{Client, ClientState};
use grim_core::events::{Command, EngineCommand};
use grim_core::Cardinal;
use grim_networking::ConnectionInput;
use grim_world::Exits;

fn emit(world: &mut World, actor: Entity, command: Command) {
    world.write_message(EngineCommand {
        client: actor,
        command,
    });
}

fn take_self(walk: &mut AutoWalk, cmd: SelfCmd) -> bool {
    if walk.self_commands.first() == Some(&cmd) {
        walk.self_commands.remove(0);
        true
    } else {
        false
    }
}

fn engine_cancels(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Move { .. } | Command::Recall | Command::Goto { .. } | Command::Quit
    )
}

fn read_cancels(world: &mut World, cursor: &mut MessageCursor<EngineCommand>) {
    let Some(messages) = world.get_resource::<Messages<EngineCommand>>() else {
        return;
    };
    let events: Vec<(Entity, Command)> = cursor
        .read(messages)
        .map(|m| (m.client, m.command.clone()))
        .collect();
    let mut cancel_actors = Vec::new();
    for (actor, command) in events {
        let ours = {
            let Some(mut walks) = world.get_resource_mut::<AutoWalks>() else {
                continue;
            };
            let Some(walk) = walks.walks.get_mut(&actor) else {
                continue;
            };
            match &command {
                Command::Move { direction } => take_self(walk, SelfCmd::Move(*direction)),
                _ => false,
            }
        };
        if !ours && engine_cancels(&command) {
            cancel_actors.push(actor);
        }
    }
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        for walk in walks.walks.values_mut() {
            walk.self_commands.clear();
        }
    }
    for actor in cancel_actors {
        cancel(world, actor, true);
    }
}

fn issue_move(world: &mut World, actor: Entity, dir: Cardinal, from: Entity, expected: Entity) {
    emit(world, actor, Command::Move { direction: dir });
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        if let Some(walk) = walks.walks.get_mut(&actor) {
            walk.self_commands.push(SelfCmd::Move(dir));
            walk.in_flight_move = Some((from, dir));
            walk.awaiting = Some(PendingStep {
                from,
                dir,
                expected_to: expected,
                opened_door: false,
                ticks: 0,
            });
        }
    }
}

enum Action {
    Wait,
    ArrivedWait,
    Open(Cardinal),
    Move(Cardinal, Entity),
    Blocked(Cardinal),
    Lost,
}

fn decide(world: &World, actor: Entity, current: Entity, t: f64) -> Option<Action> {
    let walks = world.get_resource::<AutoWalks>()?;
    let walk = walks.walks.get(&actor)?;
    if let Some(pending) = &walk.awaiting {
        if current == pending.expected_to {
            return Some(Action::ArrivedWait);
        }
        if current != pending.from {
            return Some(Action::Lost);
        }
        if pending.opened_door {
            if visible_closed_door(world, current, pending.dir) {
                return Some(if pending.ticks < 2 {
                    Action::Wait
                } else {
                    Action::Blocked(pending.dir)
                });
            }
            return Some(Action::Move(pending.dir, pending.expected_to));
        }
        if pending.ticks < 2 {
            return Some(Action::Wait);
        }
        return Some(if visible_closed_door(world, current, pending.dir) {
            Action::Open(pending.dir)
        } else {
            Action::Blocked(pending.dir)
        });
    }
    if t < walk.next_step_at {
        return Some(Action::Wait);
    }
    let Some((dir, expected)) = walk.steps.front().copied() else {
        return Some(Action::Wait);
    };
    let exit_ok = world
        .get::<Exits>(current)
        .and_then(|e| e.exits.get(&dir).copied())
        == Some(expected);
    let terrain = room_terrain(world, expected);
    if !exit_ok || matches!(terrain, RoomTerrain::Water | RoomTerrain::Impassable) {
        return Some(Action::Blocked(dir));
    }
    Some(if visible_closed_door(world, current, dir) {
        Action::Open(dir)
    } else {
        Action::Move(dir, expected)
    })
}

fn apply(world: &mut World, actor: Entity, current: Entity, t: f64, action: Action) {
    match action {
        Action::Wait => {
            if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
                if let Some(walk) = walks.walks.get_mut(&actor) {
                    if let Some(pending) = walk.awaiting.as_mut() {
                        if current == pending.from {
                            pending.ticks = pending.ticks.saturating_add(1);
                        }
                    }
                }
            }
        }
        Action::ArrivedWait => {
            let interval = hooks(world).step_interval_secs;
            let arrived = {
                let Some(mut walks) = world.get_resource_mut::<AutoWalks>() else {
                    return;
                };
                let Some(walk) = walks.walks.get_mut(&actor) else {
                    return;
                };
                if walk.awaiting.is_some() {
                    walk.steps.pop_front();
                    walk.awaiting = None;
                    walk.in_flight_move = None;
                    walk.next_step_at = t + interval;
                }
                walk.destination == current
            };
            if arrived {
                finish(world, actor);
            }
        }
        Action::Open(dir) => {
            if !open_visible_door(world, actor, current, dir) {
                let brand = hooks(world).brand;
                stop_with(
                    world,
                    actor,
                    &format!("{brand} stops auto-walk: the way {dir} is blocked."),
                );
                return;
            }
            let expected = world
                .get_resource::<AutoWalks>()
                .and_then(|walks| walks.walks.get(&actor))
                .and_then(|w| {
                    w.awaiting
                        .as_ref()
                        .map(|p| p.expected_to)
                        .or_else(|| w.steps.front().map(|(_, to)| *to))
                })
                .unwrap_or(current);
            issue_move(world, actor, dir, current, expected);
        }
        Action::Move(dir, expected) => issue_move(world, actor, dir, current, expected),
        Action::Blocked(dir) => {
            let brand = hooks(world).brand;
            stop_with(
                world,
                actor,
                &format!("{brand} stops auto-walk: the way {dir} is blocked."),
            );
        }
        Action::Lost => {
            let brand = hooks(world).brand;
            stop_with(
                world,
                actor,
                &format!("{brand} stops auto-walk: your location changed unexpectedly."),
            );
        }
    }
}

fn finish(world: &mut World, actor: Entity) {
    let name = world
        .get_resource::<AutoWalks>()
        .and_then(|walks| walks.walks.get(&actor).map(|w| w.destination_name.clone()))
        .unwrap_or_default();
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        walks.walks.remove(&actor);
    }
    let brand = hooks(world).brand;
    reply(world, actor, format!("{brand} chimes: arrived at {name}."));
}

fn queue_busy(world: &mut World, actor: Entity) -> bool {
    let mut q = world.query::<&Client>();
    q.iter(world)
        .find(|c| c.character == Some(actor))
        .is_some_and(|c| !c.input_queue.is_empty())
}

fn advance_actor(world: &mut World, actor: Entity, t: f64) {
    if world.get::<Player>(actor).is_none() {
        if world
            .get_resource::<AutoWalks>()
            .is_some_and(|w| w.walks.contains_key(&actor))
        {
            super::autowalk::drop_walk(world, actor);
        }
        return;
    }
    if (hooks(world).can_navigate)(world, actor).is_err() {
        let brand = hooks(world).brand;
        stop_with(world, actor, &format!("{brand} stops auto-walk."));
        return;
    }
    if let Err(msg) = (hooks(world).can_step)(world, actor) {
        stop_with(world, actor, &msg);
        return;
    }
    let Some(current) = world.get::<InRoom>(actor).map(|r| r.room) else {
        cancel(world, actor, false);
        return;
    };
    let dest = world
        .get_resource::<AutoWalks>()
        .and_then(|walks| walks.walks.get(&actor).map(|w| w.destination));
    if dest == Some(current) {
        finish(world, actor);
        return;
    }
    if world
        .get_resource::<AutoWalks>()
        .and_then(|walks| walks.walks.get(&actor))
        .is_some_and(|w| w.paused)
    {
        let busy = queue_busy(world, actor);
        if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
            if let Some(walk) = walks.walks.get_mut(&actor) {
                if busy || walk.pause_ticks < 2 {
                    walk.pause_ticks = walk.pause_ticks.saturating_add(1);
                    return;
                }
                walk.paused = false;
            }
        }
        if !world
            .get_resource::<AutoWalks>()
            .is_some_and(|walks| walks.walks.contains_key(&actor))
        {
            return;
        }
    }
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        if let Some(walk) = walks.walks.get_mut(&actor) {
            if !walk.armed {
                walk.armed = true;
                return;
            }
        }
    }
    if let Some(action) = decide(world, actor, current, t) {
        apply(world, actor, current, t, action);
    }
}

fn classify(
    world_hooks: &crate::hooks::NavigationHooks,
    registry: Option<&CommandRegistry<Command>>,
    text: &str,
) -> bool {
    let Some(registry) = registry else {
        return false;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.starts_with('\'') {
        return false;
    }
    let (word, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
    registry.resolve(word, rest.trim()).is_some_and(|cmd| {
        matches!(
            cmd,
            Command::Move { .. } | Command::Recall | Command::Goto { .. } | Command::Quit
        ) || (world_hooks.command_pauses_walk)(&cmd)
    })
}

/// Revoke in-flight auto moves before queued walks resolve.
pub fn revoke_cancel_input(
    mut input: MessageReader<ConnectionInput>,
    clients: Query<&Client>,
    registry: Option<Res<CommandRegistry<Command>>>,
    hooks: Option<Res<crate::hooks::NavigationHooks>>,
    inroom: Query<&InRoom>,
    mut walks: ResMut<AutoWalks>,
) {
    let policy = hooks.as_deref().cloned().unwrap_or_default();
    for msg in input.read() {
        let Some(client) = clients.iter().find(|c| c.connection == msg.connection) else {
            continue;
        };
        if client.state != ClientState::InGame || client.editor.is_some() {
            continue;
        }
        let Some(actor) = client.character else {
            continue;
        };
        if !walks.walks.contains_key(&actor) {
            continue;
        }
        if classify(&policy, registry.as_deref(), &msg.text) {
            let room = inroom.get(actor).ok().map(|r| r.room);
            walks.pause_for_cancel(actor, room);
        }
    }
}

/// Advance auto-walks and cancel on manual movement.
pub fn tick(world: &mut World, mut cmd_cursor: Local<MessageCursor<EngineCommand>>) {
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        walks.expire_revoked();
    }
    read_cancels(world, &mut cmd_cursor);
    let actors: Vec<Entity> = world
        .get_resource::<AutoWalks>()
        .map(|w| w.walks.keys().copied().collect())
        .unwrap_or_default();
    let t = now(world);
    for actor in actors {
        advance_actor(world, actor, t);
    }
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        walks.bump_tick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::NavigationHooks;
    use grim_core::components::CarriedBy;
    use grim_core::components::Client;
    use grim_core::components::Name as GrimName;
    use std::collections::VecDeque;

    fn setup_paused_at_dest() -> (World, Entity, Entity) {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<AutoWalks>();
        world.insert_resource(NavigationHooks {
            brand: "Nav",
            can_step: |_, _| Ok(()),
            ..Default::default()
        });
        world.init_resource::<Messages<grim_core::events::InfoMessage>>();
        let dest = world.spawn_empty().id();
        let from = world.spawn_empty().id();
        let conn = world.spawn_empty().id();
        let actor = world
            .spawn((Player { connection: conn }, InRoom { room: dest }))
            .id();
        let _ = (GrimName("walker".into()), CarriedBy { carrier: actor });
        let mut client = Client::new(conn);
        client.state = ClientState::InGame;
        client.character = Some(actor);
        world.spawn(client);
        world.resource_mut::<AutoWalks>().walks.insert(
            actor,
            AutoWalk {
                destination: dest,
                destination_name: "Dest".into(),
                steps: VecDeque::from([(Cardinal::North, dest)]),
                next_step_at: 0.0,
                awaiting: Some(PendingStep {
                    from,
                    dir: Cardinal::North,
                    expected_to: dest,
                    opened_door: false,
                    ticks: 0,
                }),
                self_commands: Vec::new(),
                armed: true,
                in_flight_move: Some((from, Cardinal::North)),
                paused: false,
                pause_ticks: 0,
            },
        );
        world
            .resource_mut::<AutoWalks>()
            .pause_for_cancel(actor, Some(dest));
        (world, actor, dest)
    }

    #[test]
    fn pause_at_destination_finishes_on_next_tick() {
        let (mut world, actor, _) = setup_paused_at_dest();
        advance_actor(&mut world, actor, 0.0);
        assert!(!world.resource::<AutoWalks>().walks.contains_key(&actor));
        let messages = world.resource::<Messages<grim_core::events::InfoMessage>>();
        let mut infos = messages.get_cursor();
        assert!(infos
            .read(messages)
            .any(|m| m.text.contains("arrived at Dest")));
    }

    #[test]
    fn unknown_input_unpauses_when_queue_empty() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<AutoWalks>();
        world.insert_resource(NavigationHooks {
            brand: "Nav",
            can_step: |_, _| Ok(()),
            ..Default::default()
        });
        world.init_resource::<Messages<grim_core::events::InfoMessage>>();
        let room = world.spawn_empty().id();
        let dest = world.spawn_empty().id();
        let conn = world.spawn_empty().id();
        let actor = world
            .spawn((Player { connection: conn }, InRoom { room }))
            .id();
        let mut client = Client::new(conn);
        client.state = ClientState::InGame;
        client.character = Some(actor);
        world.spawn(client);
        world.resource_mut::<AutoWalks>().walks.insert(
            actor,
            AutoWalk {
                destination: dest,
                destination_name: "Dest".into(),
                steps: VecDeque::new(),
                next_step_at: 0.0,
                awaiting: None,
                self_commands: Vec::new(),
                armed: true,
                in_flight_move: None,
                paused: true,
                pause_ticks: 0,
            },
        );
        advance_actor(&mut world, actor, 0.0);
        advance_actor(&mut world, actor, 0.0);
        advance_actor(&mut world, actor, 0.0);
        let walk = world.resource::<AutoWalks>().walks.get(&actor).unwrap();
        assert!(!walk.paused);
        assert!(walk.pause_ticks >= 2);
    }
}
