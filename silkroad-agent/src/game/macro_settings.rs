use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::ext::CharacterPersistenceResource;
use crate::input::PlayerInputEvent;
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use silkroad_agent_persistence::CharacterOwner;
use silkroad_game_base::SpawningState;
use silkroad_protocol::character::{MacroRequest, MacroResponse, MacroStatus, MACRO_HUNT, MACRO_POTION, MACRO_SKILL};
use silkroad_protocol::macro_settings::MacroSection;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const ALL_SECTIONS: u8 = MACRO_POTION | MACRO_SKILL | MACRO_HUNT;
const FAILED: u16 = 0x9806;

#[derive(Component, Default)]
pub(crate) struct MacroSession {
    saved: [Option<MacroSection>; 3],
    pending: [Option<PendingSave>; 3],
    enabled: u8,
}

struct PendingSave {
    config: MacroSection,
    result: Receiver<Result<bool, sqlx::Error>>,
}

impl MacroSession {
    pub fn restore(rows: Vec<(i16, Vec<u8>)>) -> Self {
        let mut session = Self::default();
        for (section, body) in rows {
            if let Some(config) = u8::try_from(section)
                .ok()
                .and_then(|section| MacroSection::from_saved(section, body))
            {
                let section = usize::from(config.section());
                session.saved[section] = Some(config);
            } else {
                tracing::warn!(section, "Invalid persisted macro settings");
            }
        }
        session
    }

    pub fn projection(&self) -> MacroStatus {
        MacroStatus::Possible(ALL_SECTIONS, self.saved.iter().flatten().cloned().collect())
    }

    pub fn hunt_active(&self) -> bool {
        self.enabled & MACRO_HUNT != 0
    }

    pub fn stop(&mut self) {
        self.enabled = 0;
    }
}

pub(crate) fn handle_input(
    mut players: Query<(&Client, &Player, &Position, &mut MacroSession)>,
    mut messages: MessageReader<PlayerInputEvent<MacroRequest>>,
    persistence: Res<CharacterPersistenceResource>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
) {
    for message in messages.read() {
        let Ok((client, player, position, mut settings)) = players.get_mut(message.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }

        match &message.input {
            MacroRequest::SwitchOnOff { section, enabled } => {
                let town_restriction = *section != 0 && *enabled != 0 && is_town(position.location().region());
                if *section <= 2 && *enabled <= 1 && !town_restriction {
                    let mask = 1u8 << *section;
                    settings.enabled = (settings.enabled & !mask) | (*enabled << *section);
                    client.send(MacroResponse::SwitchOnOff {
                        section: *section,
                        result: 1,
                        enabled: *enabled,
                    });
                } else {
                    client.send(MacroResponse::SwitchOnOff {
                        section: *section,
                        result: FAILED,
                        enabled: 0,
                    });
                }
            },
            MacroRequest::SaveConfig { section, config_bytes } => {
                let index = usize::from(*section);
                let config = settings
                    .pending
                    .get(index)
                    .filter(|pending| pending.is_none())
                    .and_then(|_| MacroSection::merge_update(*section, config_bytes, settings.saved[index].as_ref()));
                let Some(config) = config else {
                    client.send(MacroResponse::SaveConfig {
                        section: *section,
                        result: FAILED,
                    });
                    continue;
                };
                let owner = CharacterOwner {
                    user_id: player.user.id,
                    server_id: server.0,
                };
                let character = player.character.id;
                let persistence = (*persistence).clone();
                let body = config.body().to_vec();
                let section = *section;
                let header_option = (section != 1).then(|| config_bytes[2]);
                let result = tasks.create_task(async move {
                    persistence
                        .save_macro_settings(owner, character, section, header_option, &body)
                        .await
                });
                settings.pending[index] = Some(PendingSave { config, result });
            },
            MacroRequest::Other { action, .. } => {
                tracing::debug!(action, "Unhandled macro action");
            },
        }
    }
}

pub(crate) fn finish_writes(mut players: Query<(&Client, &Position, &mut MacroSession)>) {
    for (client, position, mut settings) in &mut players {
        if settings.enabled & (MACRO_SKILL | MACRO_HUNT) != 0 && is_town(position.location().region()) {
            for section in [1, 2] {
                if settings.enabled & (1 << section) != 0 {
                    client.send(MacroResponse::SwitchOnOff {
                        section,
                        result: 1,
                        enabled: 0,
                    });
                }
            }
            settings.enabled &= MACRO_POTION;
        }
        for section in 0..3 {
            let Some(pending) = settings.pending[section].as_mut() else {
                continue;
            };
            let result = match pending.result.try_recv() {
                Ok(Ok(true)) => 1,
                Err(TryRecvError::Empty) => continue,
                Ok(Err(error)) => {
                    tracing::warn!(%error, section, "Macro settings write failed");
                    FAILED
                },
                _ => FAILED,
            };
            let pending = settings.pending[section].take().unwrap();
            if result == 1 {
                settings.saved[section] = Some(pending.config);
            }
            client.send(MacroResponse::SaveConfig {
                section: section as u8,
                result,
            });
        }
    }
}
