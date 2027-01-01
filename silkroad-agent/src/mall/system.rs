use crate::comp::{net::Client, player::Player};
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::mall::db::{delete_expired_mall_keys, insert_user_mall_key};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use rand::distr::Alphanumeric;
use rand::{rng, RngExt};
use silkroad_game_base::SpawningState;
use silkroad_protocol::inventory::{OpenItemMallResponse, OpenItemMallResult, OpenSecureMall};
use silkroad_protocol::{inventory::OpenItemMall, item_chest::ItemChestNotify};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(crate) fn clean_tokens(db: Res<DbPool>, task_creator: Res<TaskCreator>) {
    task_creator.spawn(delete_expired_mall_keys(PgPool::clone(&db)));
}

#[derive(Resource, Default)]
pub(super) struct Openings(Vec<(Entity, Receiver<Option<OpenItemMallResult>>)>);

pub(super) fn open_mall(
    mut legacy: MessageReader<PlayerInputEvent<OpenItemMall>>,
    mut events: MessageReader<PlayerInputEvent<OpenSecureMall>>,
    query: Query<(&Player, &Client)>,
    task_creator: Res<TaskCreator>,
    db: Res<DbPool>,
    server_id: Res<ServerId>,
    mut openings: ResMut<Openings>,
) {
    // A legacy redirect cannot prove the ticket avoided a plaintext hop.
    for event in legacy.read() {
        if let Ok((_, client)) = query.get(event.player) {
            client.send(OpenItemMallResponse(OpenItemMallResult::Failure));
        }
    }
    for event in events.read() {
        if openings.0.iter().any(|(e, _)| *e == event.player) {
            continue;
        }
        if let Ok((player, client)) = query.get(event.player) {
            if player.character.state != SpawningState::Finished {
                continue;
            }
            // The stock Media sends JID and key to a third party. Require operators
            // to confirm their client pack points at their own gate first.
            if std::env::var("SILKROAD_LOCAL_MALL").as_deref() != Ok("1")
                && !std::path::Path::new("configs/local-mall.enabled").is_file()
            {
                client.send(OpenItemMallResponse(OpenItemMallResult::Failure));
                continue;
            }
            let token: String = rng().sample_iter(&Alphanumeric).take(30).map(char::from).collect();
            let user_id = player.user.id as u32;
            let character = player.character.id;
            let server = server_id.0;
            let pool = PgPool::clone(&db);
            openings.0.push((
                event.player,
                task_creator.create_task(async move {
                    let jid = insert_user_mall_key(pool, user_id, server, token.clone(), character)
                        .await
                        .ok()?;
                    Some(OpenItemMallResult::Success { jid, token })
                }),
            ));
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct Shops(HashMap<Entity, (i32, std::time::Instant)>);

pub(super) fn finish(
    mut openings: ResMut<Openings>,
    clients: Query<&Client, With<Player>>,
    mut shops: ResMut<Shops>,
) {
    openings.0.retain_mut(|(entity, rx)| {
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Some(result)) => result,
            _ => OpenItemMallResult::Failure,
        };
        if let Ok(client) = clients.get(*entity) {
            if let OpenItemMallResult::Success { jid, .. } = &result {
                shops.0.insert(*entity, (*jid as i32, std::time::Instant::now()));
            }
            client.send(OpenItemMallResponse(result));
        }
        false
    });
}

// Only the entity that opened this exact shop can keep it alive. Never
// renew unredeemed tickets, resurrect expired sessions or extend on relog.
pub(super) fn renew(
    players: Query<(), (With<Player>, With<Client>)>,
    mut shops: ResMut<Shops>,
    db: Res<DbPool>,
    tasks: Res<TaskCreator>,
) {
    let mut expired = Vec::new();
    let mut active = Vec::new();
    shops.0.retain(|entity, (id, opened)| {
        let alive = players.contains(*entity) && opened.elapsed().as_secs() < 600;
        if alive { active.push(*id); } else { expired.push(*id); }
        alive
    });
    if active.is_empty() && expired.is_empty() {
        return;
    }
    let pool = PgPool::clone(&db);
    tasks.spawn(async move {
        if let Err(err) = sqlx::query(
            "WITH ended AS (DELETE FROM user_item_mall WHERE id=ANY($1))
             UPDATE user_item_mall SET expiry=now()+interval '15 seconds'
             WHERE id=ANY($2) AND key LIKE 'live:%' AND expiry>now()",
        )
        .bind(expired)
        .bind(active)
        .execute(&pool)
        .await
        {
            warn!(%err, "Could not refresh game shop sessions");
        }
    });
}

pub(super) fn credit(
    players: Query<(
        &Player, Option<&crate::comp::net::LastGameplayInput>,
        Has<crate::game::macro_settings::hunt::OfflineHunt>, Has<crate::game::stall::web::Detached>,
    ), With<Client>>,
    time: Res<Time<Real>>,
    db: Res<DbPool>,
    tasks: Res<TaskCreator>,
) {
    let now = time.elapsed();
    let (ids, idle): (Vec<i32>, Vec<i32>) = players
        .iter()
        .filter(|(p, ..)| p.character.state == SpawningState::Finished)
        .map(|(p, input, offline, detached)| {
            let seconds = input.filter(|_| !offline && !detached)
                .map(|last| now.saturating_sub(last.0).as_secs())
                .unwrap_or(u64::MAX);
            (p.user.id, i32::try_from(seconds).unwrap_or(i32::MAX))
        })
        .unzip();
    if ids.is_empty() {
        return;
    }
    let pool = PgPool::clone(&db);
    let tick = chrono::Utc::now().timestamp();
    tasks.spawn(async move {
        if let Err(err) = sqlx::query("SELECT silk_online($1,$2,$3)")
            .bind(ids)
            .bind(tick)
            .bind(idle)
            .execute(&pool)
            .await
        {
            warn!(%err,"Could not record Silk online time");
        }
    });
}

// Existing clients already receive a login notification. Refresh the envelope
// for new Web Mall orders while online, without spamming the same chest ID.
#[derive(Default)]
pub(super) struct Deliveries {
    pending: Option<Receiver<Result<Vec<(i32, i64)>, sqlx::Error>>>,
    latest: HashMap<i32, i64>,
}
pub(super) fn deliveries(
    players: Query<(&Player, &Client)>,
    db: Res<DbPool>,
    tasks: Res<TaskCreator>,
    mut state: Local<Deliveries>,
) {
    let active: HashSet<i32> = players
        .iter()
        .filter(|(p, _)| p.character.state == SpawningState::Finished)
        .map(|(p, _)| p.user.id)
        .collect();
    state.latest.retain(|id, _| active.contains(id));
    if let Some(rx) = &mut state.pending {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(rows)) => {
                let changed: HashSet<i32> = rows
                    .into_iter()
                    .filter_map(|(id, serial)| {
                        if !active.contains(&id) {
                            return None;
                        }
                        let last = state.latest.entry(id).or_default();
                        if serial <= *last {
                            return None;
                        }
                        *last = serial;
                        Some(id)
                    })
                    .collect();
                for (p, c) in &players {
                    if changed.contains(&p.user.id) {
                        c.send(ItemChestNotify);
                    }
                }
            },
            _ => warn!("Could not refresh Web Mall deliveries"),
        }
        state.pending = None;
    }
    if active.is_empty() {
        return;
    }
    let pool = PgPool::clone(&db);
    state.pending=Some(tasks.create_task(async move{
        sqlx::query_as("SELECT user_id,max(id) FROM account_item_chest WHERE user_id=ANY($1) AND source_type=1 AND claimed_at IS NULL GROUP BY user_id")
            .bind(active.into_iter().collect::<Vec<_>>()).fetch_all(&pool).await
    }));
}
