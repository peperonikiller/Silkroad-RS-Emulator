pub(crate) mod hunt;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::ext::CharacterPersistenceResource;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use silkroad_agent_persistence::CharacterOwner;
use silkroad_game_base::SpawningState;
use silkroad_protocol::character::{MacroRequest, MacroResponse, MacroStatus, MACRO_HUNT, MACRO_POTION, MACRO_SKILL};
use silkroad_protocol::macro_settings::{MacroSection, PotionConfig};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const ALL_SECTIONS: u8 = MACRO_POTION | MACRO_SKILL | MACRO_HUNT;
const FAILED: u16 = 0x9806;

#[derive(Component, Default)]
pub(crate) struct MacroSession {
    saved: [Option<MacroSection>; 3],
    pending: [Option<PendingSave>; 3],
    enabled: u8,
    switching: Option<(bool, Receiver<Result<bool, sqlx::Error>>)>,
}

struct PendingSave {
    config: MacroSection,
    result: Receiver<Result<bool, sqlx::Error>>,
}

impl MacroSession {
    pub fn restore(rows: Vec<(i16, Vec<u8>, bool)>) -> Self {
        let mut session = Self::default();
        for (section, body, enabled) in rows {
            if let Some(config) = u8::try_from(section)
                .ok()
                .and_then(|section| MacroSection::from_saved(section, body))
            {
                let section = usize::from(config.section());
                if section == 0 && enabled {
                    session.enabled |= MACRO_POTION;
                }
                session.saved[section] = Some(config);
            } else {
                tracing::warn!(section, "Invalid persisted macro settings");
            }
        }
        session
    }

    pub fn projection(&self) -> MacroStatus {
        let mut saved = self.saved.clone();
        if let Some(config) = saved[0].as_ref().and_then(MacroSection::potion_config) {
            saved[0] = Some(config.snapshot(self.enabled & MACRO_POTION != 0));
        }
        MacroStatus::Possible(ALL_SECTIONS, saved.into_iter().flatten().collect())
    }

    pub(super) fn uses_potion(&self, item: u32) -> bool {
        self.enabled & MACRO_POTION != 0
            && self.saved[0].as_ref().and_then(MacroSection::potion_config)
                .is_some_and(|config| config.rules().iter().any(|rule| rule.checked && rule.item == item))
    }

    pub fn hunt_active(&self) -> bool {
        self.enabled & MACRO_HUNT != 0
    }

    pub fn stop(&mut self) {
        self.enabled &= MACRO_POTION;
    }
}

pub(crate) fn handle_input(
    mut players: Query<(&Client, &Player, &Position, &mut MacroSession)>,
    mut messages: MessageReader<PlayerInputEvent<MacroRequest>>,
    persistence: Res<CharacterPersistenceResource>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    mut writes: ResMut<ProgressionWrites>,
) {
    for message in messages.read() {
        let Ok((client, player, position, mut settings)) = players.get_mut(message.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }

        match &message.input {
            MacroRequest::SwitchOnOff { section: 0, enabled } if *enabled <= 1 => {
                if settings.switching.is_some() {
                    client.send(MacroResponse::SwitchOnOff {
                        section: 0, result: FAILED, enabled: settings.enabled & MACRO_POTION,
                    });
                    continue;
                }
                let owner = CharacterOwner { user_id: player.user.id, server_id: server.0 };
                let character = player.character.id;
                let persistence = (*persistence).clone();
                let enabled = *enabled == 1;
                let result = writes.enqueue(&tasks, owner.user_id, async move {
                    let empty = PotionConfig::default().snapshot(false);
                    persistence.save_potion_switch(owner, character, enabled, empty.body()).await
                });
                settings.switching = Some((enabled, result));
            },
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
                let result = writes.enqueue(&tasks, owner.user_id, async move {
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
        if let Some((enabled, mut reply)) = settings.switching.take() {
            match reply.try_recv() {
                Err(TryRecvError::Empty) => settings.switching = Some((enabled, reply)),
                result => {
                    let ok = matches!(result, Ok(Ok(true)));
                    if ok {
                        settings.enabled = (settings.enabled & !MACRO_POTION) | u8::from(enabled);
                        settings.saved[0].get_or_insert_with(|| PotionConfig::default().snapshot(false));
                    } else {
                        tracing::warn!("Auto-potion switch write failed");
                    }
                    client.send(MacroResponse::SwitchOnOff {
                        section: 0, result: if ok { 1 } else { FAILED }, enabled: settings.enabled & MACRO_POTION,
                    });
                }
            }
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

#[test]
fn reconnect_and_world_reset_keep_only_potion_switch() {
    let config = PotionConfig::default().snapshot(false);
    let mut session = MacroSession::restore(vec![
        (0, config.body().to_vec(), true),
        (2, [vec![2, 0, 12, 0], vec![0; 12]].concat(), true),
    ]);
    session.enabled |= MACRO_HUNT;
    session.stop();
    assert!(!session.hunt_active());
    let MacroStatus::Possible(_, sections) = session.projection() else { panic!() };
    assert!(sections[0].enabled());
    assert!(!sections[1].enabled());
    assert_eq!(sections[0].body(), config.body());
}

#[tokio::test]
#[ignore = "requires local Postgres, uses temporary tables only"]
async fn potion_settings_database_round_trip() -> Result<(), sqlx::Error> {
    use silkroad_agent_persistence::CharacterPersistence;
    use silkroad_protocol::macro_settings::PotionRule;
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters (id integer, user_id integer, server_id integer, deletion_end timestamp);
        INSERT INTO characters VALUES (1, 10, 1, NULL), (2, 10, 1, NULL);
        CREATE TEMP TABLE character_macro_settings (LIKE public.character_macro_settings INCLUDING ALL);")
        .execute(&pool).await?;
    let db = CharacterPersistence::new(pool.clone());
    let owner = CharacterOwner { user_id: 10, server_id: 1 };
    let empty = PotionConfig::default().snapshot(false);
    let config = PotionConfig::default().update([
        PotionRule { item: 8, percent: 61, checked: true },
        PotionRule { item: 15, percent: 45, checked: true },
    ]);
    // Both native request orders must produce the same login snapshot.
    for id in [1, 2] {
        if id == 1 {
            assert!(db.save_potion_switch(owner, id, true, empty.body()).await?);
        }
        assert!(db.save_macro_settings(owner, id, 0, Some(0), config.snapshot(false).body()).await?);
        if id == 2 {
            assert!(db.save_potion_switch(owner, id, true, empty.body()).await?);
        }
    }
    assert!(db.save_potion_switch(owner, 2, false, empty.body()).await?);
    assert!(!db.save_potion_switch(CharacterOwner { user_id: 11, ..owner }, 1, false, empty.body()).await?);
    for id in [1, 2] {
        let rows = sqlx::query_as("SELECT section, config, potion_enabled FROM pg_temp.character_macro_settings WHERE character_id=$1")
            .bind(id).fetch_all(&pool).await?;
        let MacroStatus::Possible(_, sections) = MacroSession::restore(rows).projection() else { panic!() };
        assert_eq!(sections, [config.snapshot(id == 1)]);
    }
    Ok(())
}
