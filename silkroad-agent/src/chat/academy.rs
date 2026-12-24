//! Opt-in local rules. The native mentor page stays independent of this channel.
use crate::{
    comp::{
        exp::Leveled, gold::GoldPouch, inventory::PlayerInventory, net::Client, npc::NPC, player::Player,
        pos::Position, Health,
    },
    ext::DbPool,
    game::target::{Target, MAX_TARGET_DISTANCE},
    input::PlayerInputEvent,
    tasks::TaskCreator,
};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_protocol::academy_roster::{AcademyUpdate, GraduateReply, GraduateRequest};
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use silkroad_protocol::{academy::*, world::NPC_MENU_BIT_STORAGE};
use std::collections::{HashMap, HashSet};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const GRADUATION_XP: u64 = 2_000_000;

#[derive(Message)]
pub(super) struct GraduationXp(Entity);

pub(super) fn grant_xp(
    mut events: MessageReader<GraduationXp>,
    mut players: Query<(
        &crate::comp::GameEntity,
        &mut Leveled,
        &mut crate::comp::exp::Experienced,
        &mut crate::comp::exp::SP,
        &mut crate::game::quest::QuestJournal,
    )>,
    config: Res<crate::config::GameConfig>,
    mut levels: MessageWriter<crate::game::exp::LevelUpEvent>,
) {
    for GraduationXp(entity) in events.read() {
        let Ok((actor, mut level, mut experience, mut sp, mut journal)) = players.get_mut(*entity) else {
            continue;
        };
        if journal.academy_xp_applied || level.current_level() >= config.max_level {
            continue;
        }
        let target = crate::comp::EntityReference(*entity, *actor);
        crate::game::exp::apply_gain(
            &mut level,
            &mut experience,
            &mut sp,
            config.max_level,
            GRADUATION_XP,
            0,
            None,
            |level| {
                levels.write(crate::game::exp::LevelUpEvent { target, level });
            },
        );
        journal.academy_xp_applied = true;
    }
}

async fn apply(
    pool: sqlx::PgPool,
    id: i32,
    level: u8,
    gold: u64,
    req: AcademyRequest,
) -> Result<AcademyState, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout='250ms'").execute(&mut *tx).await?;
    let mut state = AcademyState {
        valid: true,
        page: req.page,
        ..Default::default()
    };
    if req.op != REFRESH {
        state.status = sqlx::query_scalar("SELECT academy_command($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(i32::from(req.op))
            .bind(req.academy as i32)
            .bind(i32::from(level))
            .bind(gold as i64)
            .fetch_one(&mut *tx)
            .await?;
    }
    if req.op == GRADUATE && state.status.starts_with("Graduated.") {
        sqlx::query_scalar::<_, i32>(
            "UPDATE academy_graduation SET pending_xp=$2 WHERE apprentice=$1 RETURNING apprentice",
        )
        .bind(id)
        .bind(GRADUATION_XP as i32)
        .fetch_one(&mut *tx)
        .await?;
    }
    let (server, camp, role, open, honor, graduates) = sqlx::query_as::<_, (i32, i32, i16, bool, i64, i64)>(
        "SELECT c.server_id,coalesce(m.academy_id,0),coalesce(m.role,0)::smallint,
         coalesce(a.recruiting,false),
         (SELECT coalesce(sum(points),0) FROM academy_honor WHERE recipient=c.id),
         (SELECT count(*) FROM academy_graduation WHERE guardian=c.id)
         FROM characters c LEFT JOIN academy_member m ON m.character_id=c.id
         LEFT JOIN academy a ON a.id=m.academy_id WHERE c.id=$1 AND c.deletion_end IS NULL",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    state.academy = camp as u32;
    state.role = role as u8;
    state.recruiting = open;
    state.honor = honor as u32;
    state.graduates = graduates as u32;
    let rows = sqlx::query_as::<_, (String, i16, i16, i16, i32)>(
        "SELECT c.charname,c.level,m.entry_level,m.role,c.id
         FROM academy_member m JOIN characters c ON c.id=m.character_id
         WHERE m.academy_id=$1 ORDER BY m.role DESC,c.charname",
    )
    .bind(camp)
    .fetch_all(&mut *tx)
    .await?;
    for (name, saved, entry, role, member) in rows {
        state.roster.push(Student {
            name,
            level: if member == id { level } else { saved as u8 },
            entry: entry as u8,
            role: role as u8,
        });
    }
    let listings = sqlx::query_as::<_, (i32, String, i64, i64, i64, bool)>(
        "SELECT a.id,g.charname,
          (SELECT coalesce(sum(points),0) FROM academy_honor WHERE recipient=g.id) AS score,
          count(*) FILTER (WHERE role=1),count(*) FILTER (WHERE role=2),a.recruiting
         FROM academy a JOIN characters g ON g.id=a.guardian
         JOIN academy_member m ON m.academy_id=a.id
         WHERE g.server_id=$1 AND g.deletion_end IS NULL
         GROUP BY a.id,g.id ORDER BY score DESC,a.id LIMIT $2 OFFSET $3",
    )
    .bind(server)
    .bind((PAGE_SIZE + 1) as i64)
    .bind(i64::from(req.page) * PAGE_SIZE as i64)
    .fetch_all(&mut *tx)
    .await?;
    state.more = listings.len() > PAGE_SIZE && req.page < u8::MAX;
    for (camp, guardian, score, students, assistants, recruiting) in listings.into_iter().take(PAGE_SIZE) {
        state.listings.push(Listing {
            academy: camp as u32,
            guardian,
            honor: score as u32,
            apprentices: students as u8,
            assistants: assistants as u8,
            recruiting,
        });
    }
    tx.commit().await?;
    Ok(state)
}

// Only sessions which received a confirmed roster can exchange Academy chat.
#[derive(Resource, Default)]
pub(super) struct Directory(pub HashMap<Entity, u32>);

#[derive(Resource, Default)]
pub(super) struct Known {
    pub(super) rosters: HashMap<Entity, Vec<u32>>,
    // Only subscribers to the opt-in Rust protocol may receive private refreshes.
    rust: HashMap<Entity, u8>,
    dirty: HashSet<Entity>,
}

#[derive(Debug, PartialEq, Eq)]
enum GraduationDelivery {
    Native,
    Rust,
    NoticeOnly,
}

impl Known {
    fn graduated(&mut self, peer: Entity, apprentice: u32) -> GraduationDelivery {
        if self.rust.contains_key(&peer) {
            self.dirty.insert(peer);
            return GraduationDelivery::Rust;
        }
        // 1.696 dereferences the prior member record. Never remove an unseen ID.
        if let Some(roster) = self.rosters.get_mut(&peer) {
            if roster.contains(&apprentice) {
                roster.retain(|id| *id != apprentice);
                return GraduationDelivery::Native;
            }
        }
        GraduationDelivery::NoticeOnly
    }
}

fn graduation(req: GraduateRequest, camp: Option<u32>) -> Option<AcademyRequest> {
    let academy = camp.filter(|id| *id != 0)?;
    (req.evaluation <= 4).then_some(AcademyRequest {
        op: GRADUATE,
        academy,
        page: 0,
    })
}

fn reject(client: &Client, native: bool, msg: &str) {
    if native {
        // Unknown native error number. The notice supplies the actionable reason.
        client.send(GraduateReply::Failure { reason: 0 });
        client.send(ChatUpdate::new(ChatSource::Notice, msg.to_owned()));
    } else {
        failure(client, msg);
    }
}

type Job = (AcademyRequest, bool, Receiver<Result<AcademyState, sqlx::Error>>);
#[derive(Default)]
pub(super) struct Pending {
    jobs: HashMap<Entity, Job>,
    last: HashMap<Entity, std::time::Duration>,
}
fn failure(client: &Client, msg: &str) {
    client.send(AcademyState {
        status: msg.into(),
        ..Default::default()
    });
}
fn deliver(client: &Client, state: AcademyState, player: &Player, level: u8, online: &Query<(&Player, &Leveled)>) {
    let mut state = state;
    for m in &mut state.roster {
        if m.name == player.character.name {
            m.level = level;
        } else if let Some((_, l)) = online.iter().find(|(p, _)| p.character.name == m.name) {
            m.level = l.current_level();
        }
    }
    client.send(state);
}

pub(super) fn handle(
    mut directory: ResMut<Directory>,
    mut known: ResMut<Known>,
    mut rewards: MessageWriter<GraduationXp>,
    mut graduates: MessageReader<PlayerInputEvent<GraduateRequest>>,
    mut pending: Local<Pending>,
    mut input: MessageReader<PlayerInputEvent<AcademyRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &Health,
        &Leveled,
        &Position,
        &mut GoldPouch,
        &PlayerInventory,
        Option<&Target>,
    )>,
    npcs: Query<(&Position, &NPC)>,
    online: Query<(&Player, &Leveled)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    clock: Res<Time<Real>>,
) {
    if std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() != Ok("1") {
        return;
    }
    directory.0.retain(|e, _| players.contains(*e));
    pending.last.retain(|e, _| players.contains(*e));
    known.rosters.retain(|e, _| players.contains(*e));
    known.rust.retain(|e, _| players.contains(*e));
    known.dirty.retain(|e| players.contains(*e));
    pending.jobs.retain(|e, (req, native, job)| {
        let Ok((client, p, _, level, ..)) = players.get(*e) else {
            return false;
        };
        match job.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(state)) => {
                if state.role != 0 {
                    directory.0.insert(*e, state.academy);
                } else {
                    directory.0.remove(e);
                }
                let camp = match req.op {
                    JOIN if state.status == "Joined academy" => Some(state.academy),
                    LEAVE if state.status == "Left academy" => Some(req.academy),
                    GRADUATE if state.status.starts_with("Graduated.") => Some(req.academy),
                    _ => None,
                };
                let graduated = req.op == GRADUATE && camp.is_some();
                if *native {
                    if graduated {
                        client.send(GraduateReply::Success);
                    } else {
                        reject(client, true, &state.status);
                    }
                }
                if let Some(camp) = camp {
                    if graduated {
                        rewards.write(GraduationXp(*e));
                        let id = p.character.id as u32;
                        let update = AcademyUpdate::Graduated {
                            character_id: id,
                            kind: 0,
                        };
                        if *native {
                            client.send(update.clone());
                            client.send(ChatUpdate::new(ChatSource::Notice, state.status.clone()));
                        }
                        known.rosters.remove(e);
                        for (&other, &member) in &directory.0 {
                            if member != camp || other == *e {
                                continue;
                            }
                            if known.graduated(other, id) == GraduationDelivery::Native {
                                if let Ok((peer, ..)) = players.get(other) {
                                    peer.send(update.clone());
                                }
                            }
                        }
                        tracing::info!("Academy graduation committed, notifying participants");
                    }
                    let text = if graduated {
                        format!("{}: {}", p.character.name, state.status)
                    } else {
                        format!("{}: {} Refresh Academy (L).", p.character.name, state.status)
                    };
                    for (other, member) in &directory.0 {
                        if *member == camp && *other != *e {
                            if let Ok((peer, ..)) = players.get(*other) {
                                peer.send(ChatUpdate::new(ChatSource::Notice, text.clone()));
                            }
                        }
                    }
                }
                if !*native {
                    deliver(client, state, p, level.current_level(), &online);
                }
            },
            _ => reject(client, *native, "Academy unavailable. Refresh before retrying."),
        }
        false
    });
    let mut requests = Vec::new();
    for event in graduates.read() {
        let e = event.player;
        if let Some(req) = graduation(event.input, directory.0.get(&e).copied()) {
            requests.push((e, req, true));
        } else if !pending.jobs.contains_key(&e) {
            if let Ok((client, ..)) = players.get(e) {
                reject(client, true, "No eligible academy membership or invalid evaluation.");
            }
        }
    }
    requests.extend(input.read().map(|event| (event.player, event.input, false)));
    for (e, req, native) in requests {
        let Ok((client, p, hp, level, pos, mut gold, bag, target)) = players.get_mut(e) else {
            continue;
        };
        if pending.jobs.contains_key(&e) {
            continue;
        }
        if pending
            .last
            .get(&e)
            .is_some_and(|t| clock.elapsed().saturating_sub(*t).as_millis() < 150)
        {
            reject(client, native, "Please wait and refresh.");
            continue;
        }
        pending.last.insert(e, clock.elapsed());
        if !native {
            known.rust.insert(e, req.page);
        }
        if p.character.state != silkroad_game_base::SpawningState::Finished
            || hp.is_dead()
            || req.op > CLOSE
            || req.academy > i32::MAX as u32
        {
            reject(client, native, "Academy action unavailable.");
            continue;
        }
        if req.op == FOUND {
            let near = target
                .and_then(|t| npcs.get(t.entity()).ok())
                .is_some_and(|(loc, npc)| {
                    npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE) != 0
                        && loc.position().distance2(pos.position().0) < MAX_TARGET_DISTANCE
                });
            if !near || bag.busy() {
                failure(client, "Select a nearby storage keeper with inventory idle.");
                continue;
            }
        }
        // Stop routing private chat before a leave or graduation can commit.
        if matches!(req.op, LEAVE | GRADUATE | CLOSE) {
            directory.0.remove(&e);
        }
        let job = tasks.create_task(apply(
            (**pool).clone(),
            p.character.id as i32,
            level.current_level(),
            gold.amount(),
            req,
        ));
        if req.op == FOUND {
            // As for guild founding, keep the live wallet borrowed through commit.
            match job.blocking_recv() {
                Ok(Ok(state)) => {
                    if state.role != 0 {
                        directory.0.insert(e, state.academy);
                    }
                    if state.status == "Academy created" {
                        gold.spend(FEE);
                    }
                    client.send(state);
                },
                _ => failure(client, "Creation unavailable. Refresh before retrying."),
            }
        } else {
            pending.jobs.insert(e, (req, native, job));
        }
    }
    // Defer until the member's own action has settled, so a stale snapshot
    // cannot overwrite the result of an in-flight command.
    let refresh = std::mem::take(&mut known.dirty);
    for e in refresh {
        if pending.jobs.contains_key(&e) {
            known.dirty.insert(e);
            continue;
        }
        let Some(&page) = known.rust.get(&e) else { continue };
        let Ok((_, p, _, level, ..)) = players.get(e) else {
            continue;
        };
        let req = AcademyRequest {
            op: REFRESH,
            academy: 0,
            page,
        };
        let job = tasks.create_task(apply(
            (**pool).clone(),
            p.character.id as i32,
            level.current_level(),
            0,
            req,
        ));
        pending.jobs.insert(e, (req, false, job));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graduation_routes_both_directions_and_skips_unseen_native_ids() {
        let mut world = World::new();
        let guardian = world.spawn_empty().id();
        let mut peers = Known::default();
        assert_eq!(peers.graduated(guardian, 18), GraduationDelivery::NoticeOnly);
        peers.rosters.insert(guardian, vec![17, 18]);
        assert_eq!(peers.graduated(guardian, 18), GraduationDelivery::Native);
        assert_eq!(peers.rosters[&guardian], [17]);
        assert_eq!(peers.graduated(guardian, 18), GraduationDelivery::NoticeOnly);
        assert!(peers.dirty.is_empty());
        peers.rust.insert(guardian, 0);
        assert_eq!(peers.graduated(guardian, 19), GraduationDelivery::Rust);
        assert!(peers.dirty.contains(&guardian));
    }

    #[test]
    fn native_graduation_requires_verified_membership_and_rating() {
        for evaluation in 0..=4 {
            let req = GraduateRequest { evaluation };
            assert!(graduation(req, None).is_none());
            assert!(graduation(req, Some(0)).is_none());
            let command = graduation(req, Some(23)).unwrap();
            assert_eq!((command.op, command.academy, command.page), (GRADUATE, 23, 0));
        }
        assert!(graduation(GraduateRequest { evaluation: 5 }, Some(23)).is_none());
    }

    #[tokio::test]
    #[ignore = "Requires a disposable migrated Academy database"]
    async fn academy_lifecycle() -> Result<(), sqlx::Error> {
        let url = std::env::var("ACADEMY_TEST_DATABASE_URL").unwrap();
        assert!(url.contains("@127.0.0.1:"));
        let pool = sqlx::PgPool::connect(&url).await?;
        let mut ids = vec![];
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_micros();
        for i in 0..13 {
            let user: i32 = sqlx::query_scalar("INSERT INTO users(username,password) VALUES($1,'test') RETURNING id")
                .bind(format!("academy{seed}_{i}"))
                .fetch_one(&pool)
                .await?;
            let id: i32 = sqlx::query_scalar(
                "INSERT INTO characters(user_id,server_id,charname,character_type,scale,gold)
                VALUES($1,$2,$3,1,0,150000) RETURNING id",
            )
            .bind(user)
            .bind(if i == 12 { 2 } else { 1 })
            .bind(format!("Test{user}"))
            .fetch_one(&pool)
            .await?;
            ids.push(id);
        }
        let send = |i: usize, level, op, academy| {
            apply(
                pool.clone(),
                ids[i],
                level,
                150000,
                AcademyRequest { op, academy, page: 0 },
            )
        };
        assert_eq!(send(0, 59, FOUND, 0).await?.academy, 0);
        let poor = apply(
            pool.clone(),
            ids[0],
            60,
            FEE - 1,
            AcademyRequest {
                op: FOUND,
                academy: 0,
                page: 0,
            },
        )
        .await?;
        assert_eq!(poor.academy, 0);
        let found = send(0, 60, FOUND, 0).await?;
        let id = found.academy;
        assert_eq!(found.role, GUARDIAN);
        assert_ne!(send(0, 60, FOUND, 0).await?.status, "Academy created");
        let gold: i64 = sqlx::query_scalar("SELECT gold FROM characters WHERE id=$1")
            .bind(ids[0])
            .fetch_one(&pool)
            .await?;
        assert_eq!(gold, 50000);
        assert_eq!(send(12, 10, JOIN, id).await?.role, 0);
        assert_eq!(send(1, 10, JOIN, id).await?.role, APPRENTICE);
        assert_eq!(send(1, 39, GRADUATE, id).await?.role, APPRENTICE);
        assert!(send(1, 10, PAUSE, id).await?.recruiting);
        assert!(!send(0, 60, PAUSE, id).await?.recruiting);
        assert_eq!(send(2, 31, JOIN, id).await?.role, 0);
        assert!(send(0, 60, OPEN, id).await?.recruiting);
        for i in 2..5 {
            assert_eq!(send(i, 30, JOIN, id).await?.role, APPRENTICE);
        }
        let (a, b) = tokio::join!(send(5, 2, JOIN, id), send(6, 2, JOIN, id));
        assert_eq!(a?.role + b?.role, APPRENTICE);
        for i in 7..9 {
            assert_eq!(send(i, 45, JOIN, id).await?.role, ASSISTANT);
        }
        assert_eq!(send(9, 45, JOIN, id).await?.role, 0);
        assert_eq!(send(0, 60, CLOSE, id).await?.roster.len(), 8);
        let roster = super::super::native_academy::load(pool.clone(), ids[1]).await?.unwrap();
        assert_eq!(roster.academy_id, id);
        assert_eq!(
            roster.members.iter().map(|m| m.rank).collect::<Vec<_>>(),
            [0, 1, 1, 2, 2, 2, 2, 2]
        );
        assert_eq!(roster.members[3].entry_level, 10);
        assert!(super::super::native_academy::load(pool.clone(), ids[12])
            .await?
            .is_none());
        // Simulate a disconnect before commit. No payout or removal may survive.
        let mut interrupted = pool.begin().await?;
        let status: String = sqlx::query_scalar("SELECT academy_command($1,3,$2,40,0)")
            .bind(ids[1])
            .bind(id as i32)
            .fetch_one(&mut *interrupted)
            .await?;
        assert!(status.starts_with("Graduated"));
        interrupted.rollback().await?;
        assert_eq!(send(0, 60, REFRESH, id).await?.honor, 0);
        assert_eq!(send(1, 40, REFRESH, id).await?.role, APPRENTICE);
        let native = graduation(GraduateRequest { evaluation: 4 }, Some(id)).unwrap();
        assert_eq!(apply(pool.clone(), ids[7], 45, 0, native).await?.role, ASSISTANT);
        assert_eq!(apply(pool.clone(), ids[0], 60, 0, native).await?.role, GUARDIAN);
        let (a, b) = tokio::join!(apply(pool.clone(), ids[1], 40, 0, native), send(1, 40, GRADUATE, id));
        assert_ne!(a?.status.starts_with("Graduated"), b?.status.starts_with("Graduated"));
        assert_eq!(send(1, 10, JOIN, id).await?.role, 0);
        let xp: i32 = sqlx::query_scalar("SELECT pending_xp FROM academy_graduation WHERE apprentice=$1")
            .bind(ids[1])
            .fetch_one(&pool)
            .await?;
        assert_eq!(xp, 2_000_000);
        assert_eq!(send(2, 40, GRADUATE, id).await?.role, 0);
        assert_eq!(send(7, 45, REFRESH, id).await?.honor, 3);
        assert_eq!(send(8, 45, REFRESH, id).await?.honor, 3);
        let after = super::super::native_academy::load(pool.clone(), ids[0]).await?.unwrap();
        assert!(!after
            .members
            .iter()
            .any(|m| m.character_id == ids[1] as u32 || m.character_id == ids[2] as u32));
        assert!(super::super::native_academy::load(pool.clone(), ids[1])
            .await?
            .is_none());
        pool.close().await;
        let pool = sqlx::PgPool::connect(&url).await?;
        let guardian = apply(
            pool.clone(),
            ids[0],
            60,
            50000,
            AcademyRequest {
                op: REFRESH,
                academy: id,
                page: 0,
            },
        )
        .await?;
        assert_eq!((guardian.honor, guardian.graduates, guardian.roster.len()), (30, 2, 6));
        Ok(())
    }
}
