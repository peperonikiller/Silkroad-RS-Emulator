use crate::agent::component::Agent;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::player::{Buffed, Player, SpeedDrugBuff, StatPoints};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::{ActionIdCounter, DbPool};
use crate::game::combat_stats::build_character_stats_message;
use crate::game::daylight::DaylightCycle;
use crate::game::inventory::current_unix_ms;
use crate::game::item_chest::{queue_login_notify_check, PendingItemChest};
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::sync::{SynchronizationCollector, Update};
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_game_base::{MovementSpeed, SpawningState};
use silkroad_protocol::character::FinishLoading;
use silkroad_protocol::chat::{ChatSource, ChatUpdate, TextCharacterInitialization};
use silkroad_protocol::movement::ChangeSpeed;
use silkroad_protocol::world::{AliveState, CelestialUpdate, CharacterFinished, EntityUpdateState, TimedItemBuffAdded};
use skrillax_packet::Packet;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};
use tracing::debug;

#[derive(Component)]
pub(crate) struct PendingSpeedDrugRestore {
    rx: Receiver<Option<(u32, u32, u32, i64)>>,
}

pub(crate) fn load_finished(
    mut reader: MessageReader<PlayerInputEvent<FinishLoading>>,
    settings: Res<GameConfig>,
    daycycle: Res<DaylightCycle>,
    time: Res<Time<Real>>,
    game_time: Res<Time>,
    mut query: Query<(
        &Client,
        &GameEntity,
        &mut Player,
        &Leveled,
        &StatPoints,
        &PlayerInventory,
        &MasteryKnowledge,
        &ActiveStatusEffects,
        &Health,
        &mut Agent,
        &Buffed,
        Option<&Recovery>,
    )>,
    mut commands: Commands,
    collector: Res<SynchronizationCollector>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut pending_item_chest: ResMut<PendingItemChest>,
    mut writes: ResMut<ProgressionWrites>,
) {
    for event in reader.read() {
        let (
            client,
            game_entity,
            mut player,
            level,
            stat_points,
            inventory,
            masteries,
            status,
            health,
            mut agent,
            buffs,
            recovery,
        ) = match query.get_mut(event.player) {
            Ok(data) => data,
            _ => continue,
        };

        if player.character.state != SpawningState::Loading
            || recovery.is_some_and(|recovery| !recovery.accepts(FinishLoading::ID, time.elapsed()))
        {
            continue;
        }
        if recovery.is_some() {
            commands.entity(event.player).remove::<Recovery>();
        }
        tracing::info!(uid = game_entity.unique_id, "Finished loading.");
        player.character.state = SpawningState::Finished;
        if std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() == Ok("1") {
            use crate::chat::native_academy::{load, InitialRoster};
            let rx = tasks.create_task(load((**pool).clone(), player.character.id as i32));
            commands.entity(event.player).try_insert(InitialRoster(rx));
        }
        client.send(build_character_stats_message(
            level.current_level(),
            stat_points,
            Some(inventory),
            Some(masteries),
            Some(status),
        ));
        send_text_initialization(client);
        let clock = daycycle.snapshot();
        client.send(CelestialUpdate {
            unique_id: game_entity.unique_id,
            moon_position: clock.day,
            hour: clock.hour,
            minute: clock.minute,
        });
        client.send(CharacterFinished::default());
        // 1.696 dispatches 3536 to 00DC6170 and answers with preference
        // byte 3537. Query once on first world entry, not on a gate reset.
        #[cfg(feature = "player-exchange")]
        if recovery.is_none() {
            client.send(silkroad_protocol::inventory::CheckTradesAllowed);
        }
        let life = if health.is_dead() { AliveState::Dead } else { AliveState::Alive };
        // The owner may still have the recovery marker until deferred commands
        // run. Its life state belongs to the bootstrap, ahead of nearby updates.
        let update = EntityUpdateState::life(game_entity.unique_id, life);
        client.send(update.clone());
        collector.send_update(Update::others_update(event.player, update));
        // The social system sends the persistent roster after this bootstrap.

        // A world reset clears the local timers. Reuse the live tokens and time left,
        // including any resurrection follow-up added after consent.
        for buff in &status.buffs {
            client.send(TimedItemBuffAdded {
                entity: game_entity.unique_id,
                skill_id: buff.skill_id,
                token: buff.token,
                timer_mode: 0,
                remaining_ms: buff.remaining_ms,
            });
        }
        if let Some(flower) = buffs.flower_buff.as_ref().filter(|b| b.expires_at > game_time.elapsed()) {
            client.send(TimedItemBuffAdded {
                entity: game_entity.unique_id,
                skill_id: flower.skill_id,
                token: flower.token,
                timer_mode: 0,
                remaining_ms: flower.expires_at.saturating_sub(game_time.elapsed())
                    .as_millis().clamp(1, u32::MAX as u128) as u32,
            });
        }
        // Re-sync active Speed Drug across teleports, or load persisted Speed Drug from PostgreSQL on relog.
        if let Some(sd) = buffs.speed_drug.as_ref() {
            let now = game_time.elapsed();
            if sd.expires_at > now {
                let remaining_ms = (sd.expires_at.saturating_sub(now).as_millis() as u32).clamp(1, sd.duration_ms);
                let running_speed = sd.base_run_speed * (1.0 + sd.bonus_percent as f32 / 100.0);
                agent.set_speed(MovementSpeed::Running, running_speed);
                client.send(TimedItemBuffAdded {
                    entity: game_entity.unique_id,
                    skill_id: sd.skill_id,
                    token: sd.token,
                    timer_mode: 0,
                    remaining_ms,
                });
                client.send(ChangeSpeed {
                    entity: game_entity.unique_id,
                    walk_speed: agent.get_speed_value(MovementSpeed::Walking),
                    running_speed,
                });
            }
        } else {
            let db = (**pool).clone();
            let char_id = player.character.id as i32;
            let now_unix = current_unix_ms();
            // Behind every queued change of this buff, from this session or the last.
            let rx = writes.enqueue(&tasks, player.user.id, async move {
                let row: Result<Option<(i32, i32, i32, i64)>, _> = sqlx::query_as(
                    "SELECT skill_id, bonus_percent, duration_ms, expires_at_ms \
                     FROM public.character_active_buffs WHERE character_id = $1",
                )
                .bind(char_id)
                .fetch_optional(&db)
                .await;
                let row = row.unwrap_or_else(|error| {
                    tracing::error!(%error, character_id = char_id, "Could not load the saved speed drug");
                    None
                });
                match row {
                    Some((skill_id, bonus_percent, duration_ms, expires_at_ms)) if expires_at_ms > now_unix => {
                        Some((skill_id as u32, bonus_percent as u32, duration_ms as u32, expires_at_ms))
                    },
                    Some(_) => {
                        let result = sqlx::query("DELETE FROM public.character_active_buffs WHERE character_id = $1")
                            .bind(char_id)
                            .execute(&db)
                            .await;
                        if let Err(error) = result {
                            tracing::error!(%error, character_id = char_id, "Could not remove the saved speed drug");
                        }
                        None
                    },
                    None => None,
                }
            });
            commands.entity(event.player).try_insert(PendingSpeedDrugRestore { rx });
        }

        if let Some(notice) = &settings.join_notice {
            client.send(ChatUpdate::new(ChatSource::Notice, notice.clone()));
        }

        queue_login_notify_check(event.player, player.user.id, &tasks, &pool, &mut pending_item_chest);
    }
}

pub(crate) fn finish_speed_drug_restore(
    mut cmd: Commands,
    time: Res<Time>,
    tokens: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
    mut query: Query<(
        Entity,
        &Client,
        &GameEntity,
        &mut Agent,
        &mut Buffed,
        &mut PendingSpeedDrugRestore,
    )>,
) {
    let now_game = time.elapsed();
    let now_unix = current_unix_ms();
    for (entity, client, game_entity, mut agent, mut buffs, mut pending) in &mut query {
        match pending.rx.try_recv() {
            Ok(Some((skill_id, bonus_percent, duration_ms, expires_at_unix_ms))) => {
                cmd.entity(entity).try_remove::<PendingSpeedDrugRestore>();
                if buffs.speed_drug.is_some() || expires_at_unix_ms <= now_unix {
                    continue;
                }
                let remaining_ms = (expires_at_unix_ms - now_unix).clamp(1, i64::from(duration_ms)) as u32;
                let base_run_speed = agent.base_run_speed;
                let running_speed = base_run_speed * (1.0 + bonus_percent as f32 / 100.0);
                let token = match tokens.next() {
                    0 => tokens.next(),
                    t => t,
                };
                buffs.speed_drug = Some(SpeedDrugBuff {
                    skill_id,
                    token,
                    bonus_percent,
                    duration_ms,
                    expires_at: now_game + Duration::from_millis(u64::from(remaining_ms)),
                    expires_at_unix_ms,
                    base_run_speed,
                });
                agent.set_speed(MovementSpeed::Running, running_speed);
                collector.send_update(Update::update_all(
                    entity,
                    TimedItemBuffAdded {
                        entity: game_entity.unique_id,
                        skill_id,
                        token,
                        timer_mode: 0,
                        remaining_ms,
                    },
                ));
                client.send(ChangeSpeed {
                    entity: game_entity.unique_id,
                    walk_speed: agent.get_speed_value(MovementSpeed::Walking),
                    running_speed,
                });
            },
            Ok(None) | Err(TryRecvError::Closed) => {
                cmd.entity(entity).try_remove::<PendingSpeedDrugRestore>();
            },
            Err(TryRecvError::Empty) => {},
        }
    }
}

fn send_text_initialization(client: &Client) {
    let mut characters = Vec::new();
    for i in 0x1d..0x8cu64 {
        if !(0x85..0x89).contains(&i) {
            characters.push(i << 56);
        }
    }

    client.send(TextCharacterInitialization::new(characters));
}
