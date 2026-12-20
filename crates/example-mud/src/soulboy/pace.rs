//! Auto-walk tick: cancel on manual movement and take the next step.
use super::autowalk::{
    can_walk, cancel, now, stop_with, visible_closed_door, AutoWalk, AutoWalks, PendingStep,
    SelfCmd, STEP_INTERVAL_SECS,
};
use super::terrain::{room_terrain, RoomTerrain};
use super::{emit, has_soulboy, reply};
use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;
use grim::events::{Command, EngineCommand};
use grim::{Cardinal, Exits, InRoom, Player};

fn take_self(walk: &mut AutoWalk, cmd: SelfCmd) -> bool {
    if walk.self_commands.first() == Some(&cmd) {
        walk.self_commands.remove(0);
        true
    } else {
        false
    }
}

fn read_cancels(world: &mut World, cursor: &mut MessageCursor<EngineCommand>) {
    let events: Vec<(Entity, Command)> = cursor
        .read(world.resource::<Messages<EngineCommand>>())
        .map(|m| (m.client, m.command.clone()))
        .collect();
    let mut cancel_actors = Vec::new();
    for (actor, command) in events {
        let Some(mut walks) = world.get_resource_mut::<AutoWalks>() else {
            continue;
        };
        let Some(walk) = walks.0.get_mut(&actor) else {
            continue;
        };
        let ours = match &command {
            Command::Move { direction } => take_self(walk, SelfCmd::Move(*direction)),
            Command::Open { direction } => take_self(walk, SelfCmd::Open(*direction)),
            _ => false,
        };
        if !ours
            && matches!(
                command,
                Command::Move { .. } | Command::Recall | Command::Goto { .. } | Command::Quit
            )
        {
            cancel_actors.push(actor);
        }
    }
    if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
        for walk in walks.0.values_mut() {
            walk.self_commands.clear();
        }
    }
    for actor in cancel_actors {
        cancel(world, actor, true);
    }
}

fn issue_move(world: &mut World, actor: Entity, dir: Cardinal, from: Entity, expected: Entity) {
    emit(world, actor, Command::Move { direction: dir });
    if let Some(walk) = world.resource_mut::<AutoWalks>().0.get_mut(&actor) {
        walk.self_commands.push(SelfCmd::Move(dir));
        walk.awaiting = Some(PendingStep {
            from,
            dir,
            expected_to: expected,
            opened_door: false,
            ticks: 0,
        });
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
    let walks = world.resource::<AutoWalks>();
    let walk = walks.0.get(&actor)?;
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
            if let Some(walk) = world.resource_mut::<AutoWalks>().0.get_mut(&actor) {
                if let Some(pending) = walk.awaiting.as_mut() {
                    if current == pending.from {
                        pending.ticks = pending.ticks.saturating_add(1);
                    }
                }
            }
        }
        Action::ArrivedWait => {
            let arrived = {
                let mut walks = world.resource_mut::<AutoWalks>();
                let Some(walk) = walks.0.get_mut(&actor) else {
                    return;
                };
                if walk.awaiting.is_some() {
                    walk.steps.pop_front();
                    walk.awaiting = None;
                    walk.next_step_at = t + STEP_INTERVAL_SECS;
                }
                walk.destination == current
            };
            if arrived {
                finish(world, actor);
            }
        }
        Action::Open(dir) => {
            emit(world, actor, Command::Open { direction: dir });
            if let Some(walk) = world.resource_mut::<AutoWalks>().0.get_mut(&actor) {
                walk.self_commands.push(SelfCmd::Open(dir));
                if let Some(pending) = walk.awaiting.as_mut() {
                    pending.opened_door = true;
                    pending.ticks = 0;
                } else {
                    let expected = walk.steps.front().map(|(_, to)| *to).unwrap_or(current);
                    walk.awaiting = Some(PendingStep {
                        from: current,
                        dir,
                        expected_to: expected,
                        opened_door: true,
                        ticks: 0,
                    });
                }
            }
        }
        Action::Move(dir, expected) => issue_move(world, actor, dir, current, expected),
        Action::Blocked(dir) => stop_with(
            world,
            actor,
            &format!("Soulboy stops auto-walk: the way {dir} is blocked."),
        ),
        Action::Lost => stop_with(
            world,
            actor,
            "Soulboy stops auto-walk: your location changed unexpectedly.",
        ),
    }
}

fn finish(world: &mut World, actor: Entity) {
    let name = world
        .resource::<AutoWalks>()
        .0
        .get(&actor)
        .map(|w| w.destination_name.clone())
        .unwrap_or_default();
    world.resource_mut::<AutoWalks>().0.remove(&actor);
    reply(world, actor, format!("Soulboy chimes: arrived at {name}."));
}

fn advance_actor(world: &mut World, actor: Entity, t: f64) {
    if world.get::<Player>(actor).is_none() {
        if let Some(mut walks) = world.get_resource_mut::<AutoWalks>() {
            walks.0.remove(&actor);
        }
        return;
    }
    if !has_soulboy(world, actor) {
        stop_with(world, actor, "Soulboy stops auto-walk.");
        return;
    }
    if let Err(msg) = can_walk(world, actor) {
        stop_with(world, actor, msg);
        return;
    }
    let Some(current) = world.get::<InRoom>(actor).map(|r| r.room) else {
        cancel(world, actor, false);
        return;
    };
    let dest = world
        .resource::<AutoWalks>()
        .0
        .get(&actor)
        .map(|w| w.destination);
    if dest == Some(current) {
        finish(world, actor);
        return;
    }
    if let Some(walk) = world.resource_mut::<AutoWalks>().0.get_mut(&actor) {
        if !walk.armed {
            walk.armed = true;
            return;
        }
    }
    if let Some(action) = decide(world, actor, current, t) {
        apply(world, actor, current, t, action);
    }
}

/// Advance auto-walks and cancel on manual movement.
pub(crate) fn tick(world: &mut World, mut cmd_cursor: Local<MessageCursor<EngineCommand>>) {
    read_cancels(world, &mut cmd_cursor);
    let actors: Vec<Entity> = world
        .get_resource::<AutoWalks>()
        .map(|w| w.0.keys().copied().collect())
        .unwrap_or_default();
    let t = now(world);
    for actor in actors {
        advance_actor(world, actor, t);
    }
}
