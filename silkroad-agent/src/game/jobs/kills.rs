//! Local PvP reward. A confirmed opposing player death is worth a fixed
//! amount. A revived opponent can be defeated again, including on the same day.
use super::{side_of, Career, Gain, TABLES};
use crate::comp::{
    exp::Leveled, inventory::PlayerInventory, net::Client, player::Player, pos::Position, GameEntity, Health,
};
use crate::event::{ClientDisconnectedEvent, EntityDeath};
use crate::ext::DbPool;
use crate::game::contest::{ContestKind, Contests};
use crate::game::recovery::Recovery;
use crate::persistence::{retry_rolled_back, ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use std::collections::{HashMap, HashSet};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const KILL_EXP: u64 = 160;

struct Pending {
    character: u32,
    gain: Gain,
    result: Receiver<WriteOutcome>,
}

#[derive(Resource, Default)]
pub(super) struct Rewards {
    dead: HashSet<Entity>,
    queued: HashMap<Entity, u64>,
    writing: HashMap<Entity, Pending>,
}

pub(super) fn credit(
    mut deaths: MessageReader<EntityDeath>,
    mut rewards: ResMut<Rewards>,
    players: Query<(
        &GameEntity,
        &Player,
        &Position,
        &Contests,
        &PlayerInventory,
        &Career,
        &Health,
    )>,
) {
    rewards
        .dead
        .retain(|e| players.get(*e).is_ok_and(|(.., hp)| hp.is_dead()));
    for death in deaths.read() {
        let Some(source) = death.killer else { continue };
        let Ok((a, killer, from, side_a, bag_a, job_a, _)) = players.get(source.0) else {
            continue;
        };
        let Ok((b, victim, to, side_b, bag_b, job_b, hp)) = players.get(death.died.0) else {
            continue;
        };
        if a.unique_id != source.1.unique_id
            || b.unique_id != death.died.1.unique_id
            || !hp.is_dead()
            || killer.user.id == victim.user.id
            || from.copy_number() != 0
            || to.copy_number() != 0
            || is_town(from.location().region())
            || is_town(to.location().region())
            || !side_a.opposes_in(ContestKind::Job, side_b)
            || job_a.alias().is_none()
            || job_b.alias().is_none()
            || side_of(bag_a) != Some(super::job_type(killer.user.job))
            || side_of(bag_b) != Some(super::job_type(victim.user.job))
            || killer.user.job == victim.user.job
            || !rewards.dead.insert(death.died.0)
        {
            continue;
        }
        let xp = rewards.queued.entry(source.0).or_default();
        *xp = xp.saturating_add(KILL_EXP);
    }
}

async fn save(pool: &sqlx::PgPool, character: u32, gain: Gain) -> WriteOutcome {
    let result = retry_rolled_back(|| async {
        sqlx::query("UPDATE character_jobs SET level=$1, exp=$2 WHERE character_id=$3 AND level=$4 AND exp=$5")
            .bind(i16::from(gain.after.0))
            .bind(gain.after.1 as i64)
            .bind(character as i32)
            .bind(i16::from(gain.before.0))
            .bind(gain.before.1 as i64)
            .execute(pool)
            .await
            .map(|r| r.rows_affected())
    })
    .await;
    WriteOutcome::of(result, character, "job kill")
}

// Serialise with sales, quests and job changes. Do not publish speculative XP.
pub(super) fn flush(
    mut rewards: ResMut<Rewards>,
    mut players: Query<(
        &Client,
        &Player,
        &Leveled,
        &mut Career,
        &mut PlayerInventory,
        Has<Recovery>,
    )>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    rewards.writing.retain(|&entity, pending| {
        let result = match pending.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            result => result.unwrap_or(WriteOutcome::Uncertain),
        };
        let Ok((client, player, _, mut career, mut bag, recovering)) = players.get_mut(entity) else {
            return false;
        };
        if player.character.id != pending.character {
            return false;
        }
        if result != WriteOutcome::Stored || recovering || player.character.state != SpawningState::Finished {
            tracing::warn!(character = pending.character, "Reload needed after job kill write");
            disconnect.write(ClientDisconnectedEvent(entity));
        } else {
            bag.quest_pending = false;
            client.send(career.grown(pending.gain));
        }
        false
    });
    for (entity, xp) in std::mem::take(&mut rewards.queued) {
        let Ok((_, player, level, career, mut bag, _)) = players.get_mut(entity) else {
            continue;
        };
        if bag.busy() {
            rewards.queued.insert(entity, xp);
            continue;
        }
        let Some(gain) = TABLES
            .get()
            .and_then(|table| table.grow(&career, xp, level.current_level()))
        else {
            continue;
        };
        let character = player.character.id;
        let db = (**pool).clone();
        let result = writes.enqueue(&tasks, player.user.id, async move { save(&db, character, gain).await });
        bag.quest_pending = true;
        rewards.writing.insert(
            entity,
            Pending {
                character,
                gain,
                result,
            },
        );
    }
}
