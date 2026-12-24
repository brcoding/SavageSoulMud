//! The `shutdown` / `reboot` / `copyover` commands: an admin schedules a warned
//! countdown with three different exits (halt, cold restart, hot restart).
//! This is the *being-reading* half of the shutdown subsystem. It gates on the
//! actor's [`Character`] admin role. The signal handling, countdown state, and
//! ticking stay in `grim_world`'s `ShutdownPlugin` (they are being-free).
//!
//! The handler slots into [`grim_world::ShutdownSet::Command`], between the
//! world's SIGTERM poll and countdown tick, so a SIGTERM and an admin
//! command arriving in the same tick still schedule exactly one countdown.

use bevy::prelude::*;
use grim_core::events::{Command, EngineCommand, InfoMessage, ServerBroadcast};
use grim_world::shutdown::{
    warn_text, ActiveShutdown, CopyoverShutdown, RebootShutdown, ShutdownCountdown,
};
use grim_world::ShutdownSet;

use crate::character::Character;

/// `shutdown|reboot|copyover [seconds]`: admin-gated (defense in depth, the
/// client gates first). Non-admins are ignored silently. A second `copyover`
/// resets an active copyover countdown. Any other second request while one is
/// pending is rejected. Exactly one countdown runs at a time no matter which
/// of the three (or SIGTERM) scheduled it.
fn handle_shutdown_command(
    mut engine: MessageReader<EngineCommand>,
    characters: Query<&Character>,
    active: Option<Res<ActiveShutdown>>,
    copyover_active: Option<Res<CopyoverShutdown>>,
    mut info: MessageWriter<InfoMessage>,
    mut broadcast: MessageWriter<ServerBroadcast>,
    mut commands: Commands,
) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PendingKind {
        Shutdown,
        Reboot,
        Copyover,
    }

    // `active` reflects last tick's resource. Track kind in this batch too.
    let mut pending = if active.is_some() {
        Some(if copyover_active.is_some() {
            PendingKind::Copyover
        } else {
            PendingKind::Shutdown
        })
    } else {
        None
    };
    let mut scheduled: Option<(PendingKind, u64)> = None;
    for cmd in engine.read() {
        // Which countdown exit this line asks for; anything else is another
        // handler's command.
        let seconds = match cmd.command {
            Command::Shutdown { seconds } => seconds,
            Command::Reboot { seconds } => seconds,
            Command::Copyover { seconds } => seconds,
            _ => continue,
        };
        let actor = cmd.client;
        // Defense in depth. The client already gates these verbs and masks them
        // as unknown commands for non-admins, so a well-behaved session never
        // sends one for a non-admin. If one arrives anyway (a non-client
        // command source), fail closed and stay silent. Emitting anything here
        // would leak the command's existence with the wrong output framing.
        let is_admin = characters
            .get(actor)
            .map(Character::is_admin)
            .unwrap_or(false);
        if !is_admin {
            continue;
        }
        let kind = match cmd.command {
            Command::Reboot { .. } => PendingKind::Reboot,
            Command::Copyover { .. } => PendingKind::Copyover,
            _ => PendingKind::Shutdown,
        };
        if let Some(cur) = pending {
            if cur == PendingKind::Copyover && kind == PendingKind::Copyover {
                pending = Some(kind);
                scheduled = Some((kind, seconds));
                continue;
            }
            info.write(InfoMessage {
                target: actor,
                text: "A shutdown is already scheduled.\n".into(),
            });
            continue;
        }
        pending = Some(kind);
        scheduled = Some((kind, seconds));
    }
    if let Some((kind, seconds)) = scheduled {
        broadcast.write(ServerBroadcast {
            text: warn_text(seconds),
        });
        commands.insert_resource(ActiveShutdown(ShutdownCountdown::new(seconds)));
        match kind {
            PendingKind::Reboot => {
                commands.insert_resource(RebootShutdown);
            }
            PendingKind::Copyover => {
                commands.insert_resource(CopyoverShutdown);
            }
            PendingKind::Shutdown => {}
        }
    }
}

/// Wire the `shutdown` handler into [`ShutdownSet::Command`] and register the
/// messages it reads/emits. `ServerBroadcast` and the countdown resources are
/// owned by `grim_world`'s `ShutdownPlugin`, which must also be present.
pub(crate) fn register(app: &mut App) {
    app.add_message::<EngineCommand>()
        .add_message::<InfoMessage>()
        .add_systems(Update, handle_shutdown_command.in_set(ShutdownSet::Command));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use grim_core::events::CopyoverDue;
    use grim_core::GrimId;
    use grim_world::ShutdownPlugin;

    use crate::character::Role;

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(ShutdownPlugin);
        register(&mut app);
        app
    }

    fn spawn_character(app: &mut App, roles: Vec<Role>) -> Entity {
        app.world_mut()
            .spawn(Character {
                credits: 100,
                id: GrimId::new(),
                account_id: GrimId::new(),
                created_at: Utc::now(),
                last_room: None,
                roles,
                class: String::new(),
                title: None,
                restrings: std::collections::HashMap::new(),
                config: std::collections::HashMap::new(),
                game_state: Default::default(),
            })
            .id()
    }

    fn drain<M: Message + std::fmt::Debug>(app: &App) -> Vec<String> {
        let messages = app.world().resource::<Messages<M>>();
        let mut cursor = messages.get_cursor();
        cursor.read(messages).map(|m| format!("{m:?}")).collect()
    }

    #[test]
    fn non_admin_is_denied_and_nothing_scheduled() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, Vec::new());
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 30 },
        });
        app.update();

        // Silent fail-closed: no schedule, and no output at all (the client
        // owns the unknown-command masking; the engine must not emit anything
        // that would leak the command's existence).
        assert!(app.world().get_resource::<ActiveShutdown>().is_none());
        assert_eq!(drain::<InfoMessage>(&app).len(), 0);
        assert_eq!(drain::<ServerBroadcast>(&app).len(), 0);
    }

    #[test]
    fn admin_schedules_and_broadcasts() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 30 },
        });
        app.update();

        assert!(app.world().get_resource::<ActiveShutdown>().is_some());
        let casts = drain::<ServerBroadcast>(&app);
        assert!(casts.iter().any(|c| c.contains("30")));
    }

    #[test]
    fn second_shutdown_is_rejected() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut()
            .insert_resource(ActiveShutdown(ShutdownCountdown::new(30)));
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 10 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(infos.iter().any(|i| i.contains("already scheduled")));
    }

    #[test]
    fn two_admin_shutdowns_in_one_tick_schedule_only_one() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        // Both land in the same batch, read before either `insert_resource`
        // applies. The loop-local guard must still schedule exactly one.
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 30 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 5 },
        });
        app.update();

        assert!(app.world().get_resource::<ActiveShutdown>().is_some());
        // First wins: one broadcast (for 30s), and the second request is
        // rejected with the "already scheduled" notice.
        let casts = drain::<ServerBroadcast>(&app);
        assert_eq!(casts.len(), 1, "exactly one countdown announced: {casts:?}");
        assert!(casts[0].contains("30"));
        let infos = drain::<InfoMessage>(&app);
        assert!(infos.iter().any(|i| i.contains("already scheduled")));
    }

    #[test]
    fn non_admin_reboot_and_copyover_are_silent_no_ops() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, Vec::new());
        for command in [
            Command::Reboot { seconds: 10 },
            Command::Copyover { seconds: 10 },
        ] {
            app.world_mut().write_message(EngineCommand {
                client: actor,
                command,
            });
        }
        app.update();

        assert!(app.world().get_resource::<ActiveShutdown>().is_none());
        assert!(app.world().get_resource::<RebootShutdown>().is_none());
        assert!(app.world().get_resource::<CopyoverShutdown>().is_none());
        assert_eq!(drain::<InfoMessage>(&app).len(), 0);
        assert_eq!(drain::<ServerBroadcast>(&app).len(), 0);
    }

    #[test]
    fn admin_reboot_schedules_with_reboot_marker() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Reboot { seconds: 10 },
        });
        app.update();

        assert!(app.world().get_resource::<ActiveShutdown>().is_some());
        assert!(app.world().get_resource::<RebootShutdown>().is_some());
        assert!(app.world().get_resource::<CopyoverShutdown>().is_none());
        let casts = drain::<ServerBroadcast>(&app);
        assert!(casts.iter().any(|c| c.contains("10")));
    }

    #[test]
    fn admin_copyover_schedules_with_copyover_marker() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 10 },
        });
        app.update();

        assert!(app.world().get_resource::<ActiveShutdown>().is_some());
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(app.world().get_resource::<RebootShutdown>().is_none());
        let casts = drain::<ServerBroadcast>(&app);
        assert!(casts.iter().any(|c| c.contains("10")));
    }

    #[test]
    fn mixed_shutdown_reboot_copyover_in_one_tick_schedule_only_one() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 30 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Reboot { seconds: 5 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();

        // First wins; the other two are rejected, and no exit marker lands.
        let casts = drain::<ServerBroadcast>(&app);
        assert_eq!(casts.len(), 1, "exactly one countdown announced: {casts:?}");
        assert!(casts[0].contains("30"));
        assert!(app.world().get_resource::<RebootShutdown>().is_none());
        assert!(app.world().get_resource::<CopyoverShutdown>().is_none());
        let infos = drain::<InfoMessage>(&app);
        assert_eq!(
            infos
                .iter()
                .filter(|i| i.contains("already scheduled"))
                .count(),
            2
        );
    }

    fn countdown_expires_after(app: &App, secs: f32) -> bool {
        let mut cd = app.world().resource::<ActiveShutdown>().0.clone();
        cd.advance(secs).expired
    }

    #[test]
    fn admin_copyover_resets_pending_copyover_countdown() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 30 },
        });
        app.update();
        let _ = drain::<ServerBroadcast>(&app);
        let _ = drain::<InfoMessage>(&app);

        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(
            !infos.iter().any(|i| i.contains("already scheduled")),
            "reset must not reject: {infos:?}"
        );
        let casts = drain::<ServerBroadcast>(&app);
        assert!(
            casts.iter().any(|c| c.contains("5")),
            "expected a 5s warning, got {casts:?}"
        );
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(app.world().get_resource::<ActiveShutdown>().is_some());
        assert!(
            countdown_expires_after(&app, 5.0),
            "reset countdown should expire after 5s"
        );
        assert!(
            !countdown_expires_after(&app, 4.0),
            "reset countdown should still be running after 4s"
        );
    }

    #[test]
    fn copyover_does_not_override_pending_shutdown_or_reboot() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut()
            .insert_resource(ActiveShutdown(ShutdownCountdown::new(30)));
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(infos.iter().any(|i| i.contains("already scheduled")));
        assert!(app.world().get_resource::<CopyoverShutdown>().is_none());
        assert!(!countdown_expires_after(&app, 10.0));
        assert!(countdown_expires_after(&app, 30.0));

        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut()
            .insert_resource(ActiveShutdown(ShutdownCountdown::new(30)));
        app.world_mut().insert_resource(RebootShutdown);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(infos.iter().any(|i| i.contains("already scheduled")));
        assert!(app.world().get_resource::<CopyoverShutdown>().is_none());
        assert!(app.world().get_resource::<RebootShutdown>().is_some());
        assert!(!countdown_expires_after(&app, 10.0));
        assert!(countdown_expires_after(&app, 30.0));
    }

    #[test]
    fn shutdown_and_reboot_do_not_override_pending_copyover() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut()
            .insert_resource(ActiveShutdown(ShutdownCountdown::new(30)));
        app.world_mut().insert_resource(CopyoverShutdown);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 5 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(infos.iter().any(|i| i.contains("already scheduled")));
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(app.world().get_resource::<RebootShutdown>().is_none());
        assert!(!countdown_expires_after(&app, 10.0));
        assert!(countdown_expires_after(&app, 30.0));

        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut()
            .insert_resource(ActiveShutdown(ShutdownCountdown::new(30)));
        app.world_mut().insert_resource(CopyoverShutdown);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Reboot { seconds: 5 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(infos.iter().any(|i| i.contains("already scheduled")));
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(app.world().get_resource::<RebootShutdown>().is_none());
        assert!(!countdown_expires_after(&app, 10.0));
        assert!(countdown_expires_after(&app, 30.0));
    }

    #[test]
    fn two_copyovers_in_one_tick_reset_to_latest() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 30 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(
            !infos.iter().any(|i| i.contains("already scheduled")),
            "second copyover in the same tick must reset: {infos:?}"
        );
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(app.world().get_resource::<ActiveShutdown>().is_some());
        let casts = drain::<ServerBroadcast>(&app);
        assert_eq!(casts.len(), 1, "exactly one countdown announced: {casts:?}");
        assert!(
            casts[0].contains("5"),
            "latest countdown must be announced: {casts:?}"
        );
        assert!(
            countdown_expires_after(&app, 5.0),
            "latest 5s countdown should win"
        );
        assert!(
            !countdown_expires_after(&app, 4.0),
            "latest countdown should still be running after 4s"
        );

        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 30 },
        });
        app.update();

        let infos = drain::<InfoMessage>(&app);
        assert!(
            !infos.iter().any(|i| i.contains("already scheduled")),
            "later copyover in the same tick must reset: {infos:?}"
        );
        let casts = drain::<ServerBroadcast>(&app);
        assert_eq!(casts.len(), 1, "exactly one countdown announced: {casts:?}");
        assert!(casts[0].contains("30"), "latest 30s must win: {casts:?}");
        assert!(
            !countdown_expires_after(&app, 29.0),
            "reset countdown should still be running after 29s"
        );
        assert!(
            countdown_expires_after(&app, 30.0),
            "reset countdown should expire after 30s"
        );
    }

    #[test]
    fn copyover_increase_across_ticks_resets_countdown() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();
        let _ = drain::<ServerBroadcast>(&app);
        let _ = drain::<InfoMessage>(&app);

        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 30 },
        });
        app.update();

        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        let infos = drain::<InfoMessage>(&app);
        assert!(
            !infos.iter().any(|i| i.contains("already scheduled")),
            "increase must not reject: {infos:?}"
        );
        let casts = drain::<ServerBroadcast>(&app);
        assert!(
            casts.iter().any(|c| c.contains("30")),
            "expected a 30s warning, got {casts:?}"
        );
        assert!(
            !countdown_expires_after(&app, 29.0),
            "reset countdown should still be running after 29s"
        );
        assert!(
            countdown_expires_after(&app, 30.0),
            "reset countdown should expire after 30s"
        );
    }

    #[test]
    fn copyover_zero_reset_emits_due_without_exit() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 30 },
        });
        app.update();
        let _ = drain::<ServerBroadcast>(&app);
        let _ = drain::<InfoMessage>(&app);
        let _ = drain::<CopyoverDue>(&app);
        let _ = drain::<AppExit>(&app);

        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 0 },
        });
        app.update();

        assert_eq!(drain::<CopyoverDue>(&app).len(), 1);
        assert!(app.world().get_resource::<ActiveShutdown>().is_none());
        assert!(app.world().get_resource::<CopyoverShutdown>().is_none());
        assert!(drain::<AppExit>(&app).is_empty());
    }

    #[test]
    fn non_admin_copyover_does_not_reset_pending_copyover() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, Vec::new());
        app.world_mut()
            .insert_resource(ActiveShutdown(ShutdownCountdown::new(30)));
        app.world_mut().insert_resource(CopyoverShutdown);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 5 },
        });
        app.update();

        assert_eq!(drain::<InfoMessage>(&app).len(), 0);
        assert_eq!(drain::<ServerBroadcast>(&app).len(), 0);
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(!countdown_expires_after(&app, 10.0));
        assert!(countdown_expires_after(&app, 30.0));
    }

    #[test]
    fn copyover_then_shutdown_and_reboot_in_one_tick_keeps_copyover() {
        let mut app = test_app();
        let actor = spawn_character(&mut app, vec![Role::Admin]);
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Copyover { seconds: 30 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Shutdown { seconds: 5 },
        });
        app.world_mut().write_message(EngineCommand {
            client: actor,
            command: Command::Reboot { seconds: 5 },
        });
        app.update();

        let casts = drain::<ServerBroadcast>(&app);
        assert_eq!(casts.len(), 1, "exactly one countdown announced: {casts:?}");
        assert!(casts[0].contains("30"));
        assert!(app.world().get_resource::<CopyoverShutdown>().is_some());
        assert!(app.world().get_resource::<RebootShutdown>().is_none());
        assert!(!countdown_expires_after(&app, 10.0));
        assert!(countdown_expires_after(&app, 30.0));
        let infos = drain::<InfoMessage>(&app);
        assert_eq!(
            infos
                .iter()
                .filter(|i| i.contains("already scheduled"))
                .count(),
            2
        );
    }
}
