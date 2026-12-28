//! Faction investments travel on the world, independent of their owners' sessions.
mod route;
use super::sack;
use crate::{
    agent::{
        component::{Agent, MovementState},
        goal::{AgentGoal, GoalTracker},
        state::{AgentStateQueue, Moving},
    },
    comp::{
        Despawn, GameEntity, Health,
        damage::DamageReceiver,
        monster::{Monster, MonsterBundle, SpawnedBy},
        net::Client,
        pos::Position,
        status::ActiveStatusEffects,
        visibility::Visibility,
    },
    config::GameConfig,
    ext::{DbPool, EntityIdPool, Navmesh},
    game::{
        contest::{CONTESTS_OPEN, ContestKind, Contests},
        drop::SpawnDrop,
    },
    server_plugin::ServerId,
    tasks::TaskCreator,
    world::{WorldData, monster_data::is_town},
};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{Heading, Item, ItemTypeData};
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use tokio::sync::oneshot::{Receiver, error::TryRecvError};

#[derive(Component)]
pub(crate) struct Convoy {
    id: i64,
    side: i16,
    leg: i16,
    point: i16,
    stopped: bool,
    passed_bend: bool,
    retry_at: Duration,
}
impl Convoy {
    pub(crate) fn raidable(&self, at: &Position, teams: Option<&Contests>) -> bool {
        CONTESTS_OPEN
            && !self.stopped
            && at.copy_number() == 0
            && !is_town(at.location().region())
            && teams.and_then(|s| s.side(ContestKind::Job, 0)) == Some((3 - self.side) as u64)
    }
}

#[derive(Clone, Copy)]
struct Checkpoint {
    id: i64,
    leg: i16,
    point: i16,
    hp: i32,
    phase: &'static str,
    at: Position,
}
#[derive(sqlx::FromRow, Debug)]
struct Trip {
    id: i64,
    faction: i16,
    phase: String,
    remains: i64,
    boxes: i32,
    leg: i16,
    waypoint: i16,
    hp: Option<i32>,
}
struct Report {
    trips: Vec<Trip>,
    completed: Vec<(Checkpoint, i16, i32)>,
}

async fn sync(pool: sqlx::PgPool, server: i32, points: Vec<Checkpoint>) -> Result<Report, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let mut completed = vec![];
    for p in points {
        let result: Option<(i16, i32)> = sqlx::query_as(
            "UPDATE job_caravans SET phase=$1,leg=$2,waypoint=$3,hp=$4
             WHERE id=$5 AND server_id=$6 AND phase='moving' RETURNING faction,boxes",
        )
        .bind(p.phase)
        .bind(p.leg)
        .bind(p.point)
        .bind(p.hp)
        .bind(p.id)
        .bind(server)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((side, n)) = result {
            if p.phase == "lost" {
                sqlx::query(
                    "UPDATE characters SET job_caravan_id=NULL,job_consign_count=0,job_consign_due=0
                    WHERE job_caravan_id=$1",
                )
                .bind(p.id)
                .execute(&mut *tx)
                .await?;
            }
            if p.phase != "moving" {
                completed.push((p, side, n));
            }
        }
    }
    sqlx::query(
        "UPDATE job_caravans SET phase='moving' WHERE server_id=$1 AND phase='waiting'
        AND departure<=floor(extract(epoch FROM now()))",
    )
    .bind(server)
    .execute(&mut *tx)
    .await?;
    let trips = sqlx::query_as::<_, Trip>(
        "SELECT id,faction,phase,boxes,leg,waypoint,hp,
        departure-floor(extract(epoch FROM now()))::bigint AS remains
        FROM job_caravans WHERE server_id=$1 AND phase IN ('waiting','moving')",
    )
    .bind(server)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Report { trips, completed })
}

#[derive(Default, Resource)]
struct Road {
    next: Duration,
    pending: Option<Receiver<Result<Report, sqlx::Error>>>,
    checkpoints: HashMap<i64, Checkpoint>,
    announced: HashSet<i64>,
}
pub(super) fn install(app: &mut App) {
    app.init_resource::<Road>().add_systems(
        PostUpdate,
        travel.run_if(|c: Res<GameConfig>, id: Option<Res<ServerId>>| {
            id.is_some() && c.systems.jobs && c.systems.job_progress
        }),
    );
}
fn title(job: i16) -> &'static str {
    if job == 1 { "Hunter" } else { "Thief" }
}
fn spill(count: i32, place: Position, drops: &mut MessageWriter<SpawnDrop>) {
    let Some(reference) = WorldData::items().find_id(sack::SPECIAL_BOX) else {
        return;
    };
    for amount in sack::stacks(count as u16) {
        let item = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference,
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        };
        let near = crate::game::companions::raid::scattered(&place);
        drops.write(SpawnDrop {
            fallback_y: place.position().y,
            ..SpawnDrop::new(item, &near, None)
        });
    }
}

fn travel(
    time: Res<Time>,
    server: Res<ServerId>,
    pool: Res<DbPool>,
    tasks: Res<TaskCreator>,
    mut road: ResMut<Road>,
    nav: Res<Navmesh>,
    mut ids: ResMut<EntityIdPool>,
    mut bodies: Query<(Entity, &mut Convoy, &Position, &Health, &mut GoalTracker, Has<Moving>)>,
    players: Query<&Client>,
    mut drops: MessageWriter<SpawnDrop>,
    mut cmd: Commands,
) {
    let now = time.elapsed();
    let notice = |text: String| {
        for client in &players {
            client.send(ChatUpdate::new(ChatSource::Notice, text.clone()));
        }
    };
    // Check for death even while a previous checkpoint is saving. Keep a terminal
    // record after despawn so that a database retry never creates another cart.
    for (entity, mut c, pos, hp, mut goal, moving) in &mut bodies {
        if c.stopped {
            continue;
        }
        let mut phase = "moving";
        if hp.is_dead() {
            phase = "lost";
        } else if !moving {
            if let Some((next, bend)) = route::destination(c.leg, c.point, c.passed_bend) {
                if pos.location().0.distance(next.0) < 2. {
                    c.passed_bend = bend;
                    if !bend {
                        c.point += 1;
                    }
                    c.retry_at = Duration::ZERO;
                    goal.reset();
                } else if !goal.has_goal() && now >= c.retry_at {
                    // If a collision interrupted this segment, seek a reachable
                    // turn from the actual position. Never skip a checkpoint.
                    c.retry_at = now + Duration::from_secs(1);
                    if let Some(turn) = nav.raider_waypoint(pos.position(), next, |_| true) {
                        if let Some(y) = nav.raider_walk(pos.position(), turn, |_| true) {
                            goal.switch_goal(AgentGoal::moving_to(turn.with_y(y)));
                        }
                    }
                }
            } else if c.leg == 0 {
                c.leg = 1;
                c.point = 0;
                c.stopped = true;
            } else {
                phase = "arrived";
            }
        }
        if phase != "moving" || c.stopped {
            c.stopped = true;
            if phase != "lost" {
                cmd.entity(entity).try_insert(Despawn::despawn_after_seconds(1));
            }
            road.next = now;
        }
        road.checkpoints.insert(
            c.id,
            Checkpoint {
                id: c.id,
                leg: c.leg,
                point: c.point,
                hp: hp.current_health as i32,
                phase,
                at: *pos,
            },
        );
    }
    if let Some(rx) = &mut road.pending {
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(report)) => Some(report),
            failed => {
                tracing::warn!(closed = failed.is_err(), "Caravan persistence will retry");
                None
            },
        };
        road.pending = None;
        let Some(report) = result else {
            road.next = now + Duration::from_secs(2);
            return;
        };
        for (p, side, n) in report.completed {
            let name = title(side);
            if p.phase == "lost" {
                spill(n, p.at, &mut drops);
                notice(format!(
                    "The {name} caravan was destroyed! {n} Specialty Goods Boxes dropped."
                ));
            } else {
                notice(format!(
                    "The {name} caravan arrived in Donwhang. Settle your consignment at your job NPC."
                ));
            }
        }
        road.announced.retain(|id| report.trips.iter().any(|t| t.id == *id));
        road.checkpoints
            .retain(|id, _| report.trips.iter().any(|t| t.id == *id));
        for t in report.trips {
            let side = title(t.faction);
            if t.phase == "waiting" {
                if road.announced.insert(t.id) {
                    notice(format!(
                        "{side} caravan departs Jangan for Donwhang in {} seconds with {} boxes. Escort it via the eastern ferry!",
                        t.remains, t.boxes
                    ));
                }
                continue;
            }
            if bodies.iter().any(|(_, c, ..)| c.id == t.id)
                || road
                    .checkpoints
                    .get(&t.id)
                    .is_some_and(|p| p.phase != "moving" || p.leg != t.leg)
            {
                continue;
            }
            let Some(at) = route::point(t.leg, t.waypoint) else {
                continue;
            };
            let Some(y) = nav.walkable_height(at) else { continue };
            let ref_id = if t.faction == 1 { 35161 } else { 35748 };
            let Some(model) = WorldData::characters().find_id(ref_id) else {
                continue;
            };
            let Some(unique_id) = ids.request_id() else { continue };
            let mut health = Health::new(model.hp);
            if let Some(hp) = t.hp {
                health.current_health = hp as u32;
            }
            cmd.spawn((
                Convoy {
                    id: t.id,
                    side: t.faction,
                    leg: t.leg,
                    point: t.waypoint,
                    stopped: false,
                    passed_bend: false,
                    retry_at: Duration::ZERO,
                },
                GoalTracker::default(),
                MonsterBundle {
                    monster: Monster {
                        target: None,
                        rarity: EntityRarity::new(false, EntityRarityType::Normal),
                    },
                    health,
                    position: Position::new(at.with_y(y), Heading(0.)),
                    entity: GameEntity { ref_id, unique_id },
                    visibility: Visibility::with_radius(500.),
                    spawner: SpawnedBy::Caravan,
                    navigation: Agent::from_character_data(model),
                    state_queue: AgentStateQueue::default(),
                    movement_state: MovementState::default_monster(),
                    damage_receiver: DamageReceiver::default(),
                    status: ActiveStatusEffects::default(),
                },
            ));
            let place = if t.leg == 0 { "Jangan road" } else { "Donwhang ferry" };
            notice(format!("{side} caravan on the {place}, bound for Donwhang!"));
        }
    }
    if now >= road.next {
        road.next = now + Duration::from_secs(2);
        let points = road.checkpoints.values().copied().collect();
        road.pending = Some(tasks.create_task(sync((**pool).clone(), server.0.into(), points)));
    }
}

#[cfg(test)]
pub(super) async fn test_trip(pool: &sqlx::PgPool, key: i64, lost: bool) -> Result<(), sqlx::Error> {
    let first = sync(pool.clone(), 1, vec![]).await?;
    assert_eq!(first.trips[0].phase, "waiting");
    assert!(sync(pool.clone(), 2, vec![]).await?.trips.is_empty());
    sqlx::query("UPDATE job_caravans SET departure=1 WHERE id=$1")
        .bind(key)
        .execute(pool)
        .await?;
    let moving = sync(pool.clone(), 1, vec![]).await?;
    assert_eq!(moving.trips[0].phase, "moving");
    let at = Position::new(route::point(0, 0).unwrap().with_y(0.), Heading(0.));
    let mut mark = Checkpoint {
        id: key,
        leg: 1,
        point: 3,
        hp: 770,
        phase: "moving",
        at,
    };
    let next = sync(pool.clone(), 1, vec![mark]).await?;
    assert_eq!(
        (next.trips[0].leg, next.trips[0].waypoint, next.trips[0].hp),
        (1, 3, Some(770))
    );
    mark.phase = if lost { "lost" } else { "arrived" };
    assert_eq!(sync(pool.clone(), 1, vec![mark]).await?.completed.len(), 1);
    assert!(sync(pool.clone(), 1, vec![mark]).await?.completed.is_empty());
    Ok(())
}
