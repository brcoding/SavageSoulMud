//! answers implementation, split from the parent subsystem.

use super::*;
use crate::sockets::ClientSnapshot;

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct InfoAnswer<'w, 's> {
    clients: Query<'w, 's, (Entity, &'static Client)>,
    player_chars: PlayerChars<'w, 's>,
    linkdead: Query<'w, 's, &'static Linkdead>,
    characters: Query<
        'w,
        's,
        (
            Entity,
            &'static Character,
            &'static Actor,
            &'static GrimName,
        ),
    >,
    rooms: RoomResolver<'w, 's>,
    res: SessionRes<'w>,
}

/// Answer Who/Where/Equipment/Areas that arrived as EngineCommand.
pub(crate) fn handle_engine_info_commands(
    mut engine: MessageReader<EngineCommand>,
    answer: InfoAnswer,
    mut outputs: MessageWriter<ConnectionOutput>,
) {
    let InfoAnswer {
        clients,
        player_chars,
        linkdead,
        characters,
        rooms,
        res,
    } = answer;
    let cmds: Vec<(Entity, Command)> = engine
        .read()
        .filter(|cmd| {
            matches!(
                cmd.command,
                Command::Who | Command::Where | Command::Equipment | Command::Areas
            )
        })
        .map(|cmd| (cmd.client, cmd.command.clone()))
        .collect();
    let mut snapshot: Option<Vec<ClientSnapshot>> = None;
    for (actor, command) in cmds {
        let Some((_, client)) = clients.iter().find(|(_, c)| c.character == Some(actor)) else {
            continue;
        };
        match command {
            Command::Who => {
                let snap = snapshot.get_or_insert_with(|| who_snapshot(&clients, &res));
                answer_who(
                    client.connection,
                    &player_chars,
                    &linkdead,
                    snap,
                    &res,
                    &mut outputs,
                );
            }
            Command::Where => {
                outputs.write(ConnectionOutput {
                    echo: None,
                    ..ConnectionOutput::new(
                        client.connection,
                        format_where(actor, &player_chars, &rooms),
                    )
                });
            }
            Command::Equipment => {
                answer_character_equipment(client.connection, actor, &characters, &mut outputs);
            }
            Command::Areas => {
                outputs.write(ConnectionOutput {
                    echo: None,
                    ..ConnectionOutput::new(client.connection, format_areas(&rooms))
                });
            }
            _ => {}
        }
    }
}

fn who_snapshot(clients: &Query<(Entity, &Client)>, res: &SessionRes) -> Vec<ClientSnapshot> {
    let now = res.time.elapsed();
    clients
        .iter()
        .map(|(entity, c)| ClientSnapshot {
            client: entity,
            connection: c.connection,
            state: c.state.clone(),
            account: c.account,
            character: c.character,
            afk: c.afk,
            idle_secs: c.last_active.map(|last| now.saturating_sub(last).as_secs()),
        })
        .collect()
}

pub(super) fn answer_character_equipment(
    conn: Entity,
    char_entity: Entity,
    characters: &Query<(Entity, &Character, &Actor, &GrimName)>,
    outputs: &mut MessageWriter<ConnectionOutput>,
) {
    if let Ok((_, character, _, _)) = characters.get(char_entity) {
        if let Some(display) = character
            .game_state
            .get("equipment_display")
            .and_then(|v| v.as_str())
        {
            outputs.write(ConnectionOutput::new(conn, display));
        } else {
            answer_equipment(conn, outputs);
        }
    }
}

pub(super) fn answer_session_sockets(
    conn: Entity,
    char_entity: Entity,
    characters: &Query<(Entity, &Character, &Actor, &GrimName)>,
    snapshot: &[ClientSnapshot],
    connections: &Query<&Connection>,
    accounts: &Query<&Account>,
    outputs: &mut MessageWriter<ConnectionOutput>,
) {
    // Admin-gated + masked like shutdown/goto/gecho, but answered
    // session-locally (no engine round-trip): a non-admin gets the
    // exact unknown-command reply so the verb is not leaked.
    let is_admin = character_is_admin(characters, char_entity);
    if is_admin {
        outputs.write(ConnectionOutput {
            echo: None,
            ..ConnectionOutput::new(
                conn,
                format_sockets(snapshot, connections, characters, accounts),
            )
        });
    } else {
        outputs.write(ConnectionOutput {
            echo: None,
            ..ConnectionOutput::new(conn, tr!("error.unknown_command"))
        });
    }
}
