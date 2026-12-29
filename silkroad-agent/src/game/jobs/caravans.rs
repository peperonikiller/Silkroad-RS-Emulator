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
        damage::DamageReceiver,
        monster::{Monster, MonsterBundle, SpawnedBy},
        net::Client,
        pos::Position,
        status::ActiveStatusEffects,
        visibility::Visibility,
        Despawn, EntityReference, GameEntity, Health,
    },
    config::GameConfig,
    ext::{DbPool, EntityIdPool, Navmesh},
    game::{
        contest::{ContestKind, Contests, CONTESTS_OPEN},
        drop::SpawnDrop,
    },
    server_plugin::ServerId,
    tasks::TaskCreator,
    world::{monster_data::is_town, WorldData},
};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{Heading, Item, ItemTypeData};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[derive(Component)]
pub(crate) struct Convoy {
    id: i64,
    side: i16,
    slot: i16,
    load: i32,
    legacy: bool,
    protected: bool,
    departure: i64,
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
            && !self.protected
            && at.copy_number() == 0
            && !is_town(at.location().region())
            && teams.and_then(|s| s.side(ContestKind::Job, 0)) == Some((3 - self.side) as u64)
    }
}

#[derive(Clone, Copy)]
struct Checkpoint {
    id: i64,
    slot: i16,
    leg: i16,
    point: i16,
    hp: i32,
    cargo: i32,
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
    origin: i16,
    animals: i16,
    slot: i16,
    load: i32,
    leg: i16,
    waypoint: i16,
    hp: Option<i32>,
}
struct Report {
    trips: Vec<Trip>,
    spills: Vec<(Position, i32)>,
    completed: Vec<(i16, i32, i16)>,
}

// Round the remaining fraction up so the last box stays until the killing hit.
fn retained(load: i32, current: u32, maximum: u32) -> i32 {
    if maximum == 0 {
        return 0;
    }
    (load as u64 * u64::from(current.min(maximum))).div_ceil(u64::from(maximum)) as i32
}
fn protected(elapsed: i64, rates: super::Rates) -> bool {
    elapsed.rem_euclid(i64::from(rates.shield + rates.exposure)) < i64::from(rates.shield)
}
fn origin(id: i16) -> &'static str {
    match id {
        2 => "Donwhang",
        3 => "Constantinople",
        4 => "Samarkand",
        _ => "Jangan",
    }
}
fn arrival_name(id: i16) -> &'static str {
    if id == 0 {
        "Donwhang"
    } else {
        "Hotan"
    }
}

async fn sync(pool: sqlx::PgPool, server: i32, points: Vec<Checkpoint>) -> Result<Report, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let mut completed = vec![];
    let mut spills = vec![];
    for p in points {
        // Debit the persisted high-water mark before releasing ground loot. Replaying a
        // saved hit, or healing the cart, must never mint another copy of a box.
        let previous: Option<i32> = sqlx::query_scalar(
            "SELECT c.cargo FROM job_caravan_carts c JOIN job_caravans j ON j.id=c.trip
             WHERE c.trip=$1 AND c.slot=$2 AND j.server_id=$3 AND c.phase='moving' AND j.phase='moving'
             FOR UPDATE OF c,j",
        )
        .bind(p.id)
        .bind(p.slot)
        .bind(server)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(previous) = previous else { continue };
        let cargo = previous.min(p.cargo);
        sqlx::query(
            "UPDATE job_caravan_carts SET phase=$1,leg=$2,waypoint=$3,hp=$4,cargo=$5 WHERE trip=$6 AND slot=$7",
        )
        .bind(p.phase)
        .bind(p.leg)
        .bind(p.point)
        .bind(p.hp)
        .bind(cargo)
        .bind(p.id)
        .bind(p.slot)
        .execute(&mut *tx)
        .await?;
        if cargo < previous {
            spills.push((p.at, previous - cargo));
        }
        if p.phase == "moving" {
            continue;
        }
        let delivered: Option<i32> = sqlx::query_scalar(
            "SELECT sum(cargo)::int FROM job_caravan_carts WHERE trip=$1 HAVING bool_and(phase<>'moving')",
        )
        .bind(p.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(delivered) = delivered else { continue };
        let (side, boxes, route): (i16, i32, i16) = sqlx::query_as(
            "UPDATE job_caravans SET phase=CASE WHEN $1::int>0 THEN 'arrived' ELSE 'lost' END
             WHERE id=$2 RETURNING faction,boxes,origin",
        )
        .bind(delivered)
        .bind(p.id)
        .fetch_one(&mut *tx)
        .await?;
        // Allocate indivisible boxes by cumulative investment. The shares sum to
        // the delivered cargo even if every investor gave just one box.
        sqlx::query(
            "WITH shares AS (
               SELECT id,job_consign_count AS n,sum(job_consign_count) OVER (ORDER BY id) AS total
               FROM characters WHERE job_caravan_id=$1
             ), awards AS (
               SELECT id,(total*$2::int/$3::int - (total-n)*$2::int/$3::int)::integer AS earned FROM shares
             )
             UPDATE characters ch SET job_consign_count=a.earned,
               job_caravan_id=CASE WHEN a.earned>0 THEN $1 ELSE NULL END,
               job_consign_due=CASE WHEN a.earned>0 THEN 1 ELSE 0 END
             FROM awards a WHERE ch.id=a.id AND ch.job_caravan_id=$1",
        )
        .bind(p.id)
        .bind(delivered)
        .bind(boxes)
        .execute(&mut *tx)
        .await?;
        completed.push((side, delivered, route));
    }
    sqlx::query(
        "WITH launch AS (
          UPDATE job_caravans SET phase='moving' WHERE server_id=$1 AND phase='waiting'
          AND departure<=floor(extract(epoch FROM now())) RETURNING id,origin,boxes,animals,faction
        ), manifest AS (
          SELECT id,i,origin,faction, boxes/animals + CASE WHEN i<boxes%animals THEN 1 ELSE 0 END AS n
          FROM launch CROSS JOIN LATERAL generate_series(0,animals-1) i
        )
        INSERT INTO job_caravan_carts(trip,slot,leg,waypoint,load,cargo)
        SELECT id,i,CASE origin WHEN 2 THEN 2 WHEN 3 THEN 4 WHEN 4 THEN 6 ELSE 0 END,
          CASE WHEN origin<>0 AND faction=2 THEN $2::smallint ELSE 0 END,n,n FROM manifest",
    )
    .bind(server)
    .bind(route::SMUGGLER)
    .execute(&mut *tx)
    .await?;
    let trips = sqlx::query_as::<_, Trip>(
        "SELECT j.id,j.faction,j.phase,j.boxes,j.origin,j.animals,coalesce(c.slot,0::smallint) AS slot,
        coalesce(c.load,j.boxes) AS load,coalesce(c.leg,j.leg) AS leg,coalesce(c.waypoint,j.waypoint) AS waypoint,c.hp,
        j.departure-floor(extract(epoch FROM now()))::bigint AS remains
        FROM job_caravans j LEFT JOIN job_caravan_carts c ON j.id=c.trip
        WHERE j.server_id=$1 AND (j.phase='waiting' OR (j.phase='moving' AND c.phase='moving'))
        ORDER BY j.id,c.slot",
    )
    .bind(server)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Report {
        trips,
        spills,
        completed,
    })
}

#[derive(Default, Resource)]
struct Road {
    next: Duration,
    pending: Option<Receiver<Result<Report, sqlx::Error>>>,
    checkpoints: HashMap<(i64, i16), Checkpoint>,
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
    if job == 1 {
        "Hunter"
    } else {
        "Thief"
    }
}
fn spill(count: i32, place: Position, drops: &mut MessageWriter<SpawnDrop>) {
    let Some(reference) = WorldData::items().find_id(sack::SPECIAL_BOX) else {
        return;
    };
    for start in (0..count).step_by(5) {
        let amount = (count - start).min(5) as u16;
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

type Audience<'w, 's> = Query<'w, 's, (
    &'static Client,
    &'static crate::comp::player::Player,
    Option<&'static Visibility>,
    super::Dress,
)>;

fn announce(players: &Audience, text: &str, nearby: Option<&[EntityReference]>) {
    for (client, player, view, dress) in players {
        if let Some(carts) = nearby {
            let Some(view) = view else { continue };
            if dress.side().is_none() || !carts.iter().any(|cart| {
                view.entities_in_radius.contains(cart) && !view.unannounced.contains(cart)
            }) {
                continue;
            }
        }
        client.broadcast_notice(player, text);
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
    mut bodies: Query<(Entity, &mut Convoy, &Position, &Health, &mut GoalTracker, Has<Moving>, &GameEntity)>,
    players: Audience,
    mut drops: MessageWriter<SpawnDrop>,
    mut cmd: Commands,
) {
    let now = time.elapsed();
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let rates = super::rates();
    let mut changes = HashSet::new();
    let notice = |text: String| announce(&players, &text, None);
    // Check for death even while a previous checkpoint is saving. Keep a terminal
    // record after despawn so that a database retry never creates another cart.
    for (entity, mut c, pos, hp, mut goal, moving, _) in &mut bodies {
        if c.stopped {
            continue;
        }
        let shield = !c.legacy && protected(epoch - c.departure, rates);
        if shield != c.protected && !hp.is_dead() {
            changes.insert((c.id, c.side, shield));
        }
        c.protected = shield;
        let mut phase = "moving";
        if hp.is_dead() {
            phase = "lost";
        } else if !moving {
            if let Some((next, bend)) = route::destination(c.leg, c.point, c.passed_bend) {
                if pos.location().0.distance(next.0) < 2. {
                    c.passed_bend = bend;
                    if !bend {
                        c.point = route::next_point(c.leg, c.point).expect("validated route destination");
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
            } else if c.leg
                < (if c.legacy {
                    1
                } else if c.leg >= 4 {
                    7
                } else {
                    3
                })
            {
                c.leg += 1;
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
            (c.id, c.slot),
            Checkpoint {
                slot: c.slot,
                cargo: retained(c.load, hp.current_health, hp.max_health),
                id: c.id,
                leg: c.leg,
                point: c.point,
                hp: hp.current_health as i32,
                phase,
                at: *pos,
            },
        );
    }
    // A player may see only the tail of the convoy, or several animals at once.
    for (id, side, shield) in changes {
        let carts: Vec<_> = bodies.iter()
            .filter(|(_, c, ..)| c.id == id && !c.stopped)
            .map(|(entity, _, _, _, _, _, identity)| EntityReference(entity, *identity))
            .collect();
        let state = if shield { "shielded" } else { "vulnerable outside town" };
        announce(&players, &format!("The {} caravan is now {state}.", title(side)), Some(&carts));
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
        for (at, n) in report.spills {
            spill(n, at, &mut drops);
        }
        for (side, n, route) in report.completed {
            let name = title(side);
            if n == 0 {
                notice(format!("The {name} caravan was destroyed! No cargo survived."));
            } else {
                notice(format!(
                    "The {name} caravan delivered {n} boxes to {}. Settle at your job NPC.",
                    arrival_name(route)
                ));
            }
        }
        road.announced.retain(|id| report.trips.iter().any(|t| t.id == *id));
        road.checkpoints
            .retain(|key, _| report.trips.iter().any(|t| (t.id, t.slot) == *key));
        for t in report.trips {
            let side = title(t.faction);
            let start = origin(t.origin);
            let end = arrival_name(t.origin);
            if t.phase == "waiting" {
                if road.announced.insert(t.id) {
                    let warning = if t.remains >= 598 {
                        "10 minutes".to_owned()
                    } else {
                        format!("{} seconds", t.remains)
                    };
                    let manager = if t.faction == 1 { "Trader" } else { "Smuggler" };
                    notice(format!(
                        "{side} caravan leaves the {start} {manager} for {end} in {warning}. {} boxes on {} animals.",
                        t.boxes, t.animals
                    ));
                }
                continue;
            }
            if -t.remains < i64::from(t.slot) * 4
                || bodies.iter().any(|(_, c, ..)| c.id == t.id && c.slot == t.slot)
                || road
                    .checkpoints
                    .get(&(t.id, t.slot))
                    .is_some_and(|p| p.phase != "moving" || p.leg != t.leg)
            {
                continue;
            }
            let Some(at) = route::spawn_point(t.origin, t.leg, t.waypoint) else {
                continue;
            };
            let Some(y) = nav.walkable_height(at) else { continue };
            let ref_id = if t.faction == 1 { 35161 } else { 35748 };
            let Some(model) = WorldData::characters().find_id(ref_id) else {
                continue;
            };
            let Some(unique_id) = ids.request_id() else { continue };
            cmd.spawn(cart(&t, epoch, rates, model, unique_id, at.with_y(y)));
            if t.slot == 0 {
                let x = (at.0.x / 10. - 25920.).round() as i32;
                let z = (at.0.y / 10. - 17664.).round() as i32;
                notice(format!("{side} caravan at X {x}, Y {z}, bound for {end}!"));
            }
        }
    }
    if now >= road.next {
        road.next = now + Duration::from_secs(2);
        let points = road.checkpoints.values().copied().collect();
        road.pending = Some(tasks.create_task(sync((**pool).clone(), server.0.into(), points)));
    }
}

fn cart(t: &Trip, epoch: i64, rates: super::Rates, model: &silkroad_data::characterdata::RefCharacterData,
        unique_id: u32, place: silkroad_game_base::GlobalPosition) -> (Convoy, GoalTracker, MonsterBundle) {
    let ref_id = model.common.ref_id;
    let mut health = Health::new(model.hp);
    if let Some(hp) = t.hp {
        health.current_health = hp as u32;
    }
    (
        Convoy {
            id: t.id,
            side: t.faction,
            slot: t.slot,
            load: t.load,
            legacy: t.origin == 0,
            protected: t.origin != 0 && protected(-t.remains, rates),
            departure: epoch + t.remains,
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
            position: Position::new(place, Heading(0.)),
            entity: GameEntity { ref_id, unique_id },
            visibility: Visibility::with_radius(500.),
            spawner: SpawnedBy::Caravan,
            navigation: Agent::from_character_data(model),
            state_queue: AgentStateQueue::default(),
            movement_state: MovementState::default_monster(),
            damage_receiver: DamageReceiver::default(),
            status: ActiveStatusEffects::default(),
        },
    )
}

#[cfg(test)]
#[test]
fn phase_notices_require_a_visible_cart_and_a_job_outfit() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::comp::player::Player;
    use crate::game::companions::tests::main_bag;
    use silkroad_game_base::SpawningState;
    use silkroad_protocol::chat::ChatUpdate;
    use skrillax_server::Connection;

    let mut world = World::new();
    let carts = [11, 12, 13].map(|unique_id| {
        EntityReference(world.spawn_empty().id(), GameEntity { ref_id: 35161, unique_id })
    });
    let mut viewers = Vec::new();
    for (name, outfit, visible, pending, loading, local) in [
        ("Hunter", 3, &carts[..], false, false, true),
        ("Thief", 2, &carts[2..], false, false, true),
        ("Distant", 3, &carts[..0], false, false, false),
        ("Unsuited", 0, &carts[..], false, false, false),
        ("Hidden", 2, &carts[..], true, false, false),
        ("Loading", 3, &carts[..], false, true, false),
    ] {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(name);
        player.user.job = if outfit == 2 { 2 } else { 1 };
        player.character.state = if loading { SpawningState::Loading } else { SpawningState::Finished };
        let bag = if outfit == 0 { main_bag(&[]) } else { main_bag(&[(8, super::tests::outfit(outfit))]) };
        let mut view = Visibility::with_radius(500.);
        view.entities_in_radius.extend(visible.iter().copied());
        if pending {
            view.unannounced.extend(visible.iter().copied());
        }
        world.spawn((Client(connection), player, super::tests::career(Some(name)), bag, view));
        viewers.push((name, peer, loading, local));
    }
    world.run_system_once(move |players: Audience| {
        announce(&players, "departure", None);
        announce(&players, "vulnerable", Some(&carts));
        announce(&players, "shielded", Some(&carts));
        announce(&players, "arrival", None);
        announce(&players, "destruction", None);
    }).unwrap();
    for (name, peer, loading, local) in viewers {
        let mut received = Vec::new();
        while let Some(packet) = peer.sent() {
            received.push(packet.as_packet::<ChatUpdate>().unwrap().message.clone());
        }
        let expected = if loading {
            vec![]
        } else if local {
            vec!["departure", "vulnerable", "shielded", "arrival", "destruction"]
        } else {
            vec!["departure", "arrival", "destruction"]
        };
        assert_eq!(received, expected, "{name}");
    }
}

#[cfg(test)]
#[test]
#[ignore = "local Media.pk2 and Data.pk2"]
fn town_witness_receives_every_cart() {
    use crate::comp::player::Player;
    use crate::game::{player_activity::*, visibility::*};
    use silkroad_protocol::spawn::{EntityTypeSpawnData, GroupEntitySpawnData, GroupSpawnDataContent};
    use skrillax_server::Connection;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let positions = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap();
    let data = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_DATA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
    ).unwrap();
    let nav = Navmesh::from(silkroad_navmesh::builder::NavmeshBuilder::build_filtered(
        &data, |r| positions.iter().any(|n| (35148..=35156).contains(&n.npc_id) && n.region == u16::from(r))
    ).unwrap());
    for origin in 1..=4i16 {
        for faction in 1..=2 {
            let model = WorldData::characters().find_id(if faction == 1 { 35161 } else { 35748 }).unwrap();
            let npc = positions.iter().find(|n| n.npc_id == 35147 + origin as u32 + if faction == 2 { 5 } else { 0 }).unwrap();
            let loc = silkroad_game_base::GlobalLocation(cgmath::Vector2::new(
                f32::from(npc.region % 256) * 1920. + npc.x, f32::from(npc.region / 256) * 1920. + npc.z,
            ));
            let mut app = App::new();
            app.init_resource::<PlayerActivity>()
                .init_resource::<crate::chat::guild_extras::Plates>()
                .init_resource::<crate::chat::guild::Directory>()
                .init_resource::<crate::game::party::Parties>()
                .add_systems(Update, (update_player_activity, visibility_update, player_visibility_update).chain())
                .add_systems(Last, clear_visibility);
            let (connection, peer) = Connection::detached();
            let mut player = Player::for_test("Witness");
            player.character.state = silkroad_game_base::SpawningState::Finished;
            let watcher = app.world_mut().spawn((GameEntity { ref_id: 1907, unique_id: 50 },
                Position::new(loc.with_y(npc.y), Heading(0.)), Visibility::with_radius(500.),
                Client(connection), player)).id();
            let read = || {
                let mut ids = std::iter::from_fn(|| peer.sent())
                    .filter_map(|p| p.as_packet::<GroupEntitySpawnData>().cloned())
                    .flat_map(|group| group.content)
                    .filter_map(|entry| match entry {
                        GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Monster { unique_id, ref_id, .. } }
                            if ref_id == model.common.ref_id => Some(unique_id),
                        _ => None,
                    }).collect::<Vec<_>>();
                ids.sort_unstable();
                ids
            };
            for slot in 0..3 {
                let t = Trip {
                    id: 1, faction, phase: "moving".into(), remains: -4 * i64::from(slot),
                    boxes: 125, origin, animals: 3, slot, load: 42, leg: (origin - 1) * 2,
                    waypoint: if faction == 1 { 0 } else { route::SMUGGLER }, hp: None,
                };
                let start = route::spawn_point(origin, t.leg, t.waypoint).unwrap();
                assert!((35.0..60.0).contains(&loc.0.distance(start.0)));
                let p = start.with_y(nav.walkable_height(start).unwrap());
                let uid = 100 + slot as u32;
                app.world_mut().spawn(cart(&t, 100, super::rates(), model, uid, p));
                app.update();
                assert_eq!(read(), [uid], "origin {origin} side {faction}");
            }
            app.update();
            assert!(read().is_empty());
            let far = silkroad_game_base::GlobalLocation(loc.0 + cgmath::Vector2::new(800., 0.));
            app.world_mut().entity_mut(watcher).insert(Position::new(far.with_y(npc.y), Heading(0.)));
            app.update();
            assert!(read().is_empty());
            app.world_mut().entity_mut(watcher).insert(Position::new(loc.with_y(npc.y), Heading(0.)));
            app.update();
            assert_eq!(read(), [100, 101, 102]);
        }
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
    assert_eq!(moving.trips.len(), 3);
    for t in &moving.trips {
        assert_eq!(t.leg, (t.origin - 1) * 2);
        assert_eq!(t.waypoint, if t.faction == 1 { 0 } else { route::SMUGGLER });
    }
    let total = if lost { 1000 } else { 1001 };
    assert_eq!(moving.trips.iter().map(|t| t.load).sum::<i32>(), total);
    let at = Position::new(route::point(0, 0).unwrap().with_y(0.), Heading(0.));
    let mut marks: Vec<_> = moving
        .trips
        .iter()
        .map(|t| Checkpoint {
            id: key,
            slot: t.slot,
            leg: 1,
            point: 3,
            hp: 770,
            cargo: t.load,
            phase: "moving",
            at,
        })
        .collect();
    marks[0].cargo -= 4;
    let next = sync(pool.clone(), 1, marks.clone()).await?;
    assert_eq!(next.spills[0].1, 4);
    assert_eq!(
        (next.trips[0].leg, next.trips[0].waypoint, next.trips[0].hp),
        (1, 3, Some(770))
    );
    assert!(sync(pool.clone(), 1, marks.clone()).await?.spills.is_empty());
    for mark in &mut marks {
        if lost {
            mark.cargo = 0;
            mark.hp = 0;
            mark.phase = "lost";
        } else {
            mark.phase = "arrived";
        }
    }
    let first = sync(pool.clone(), 1, vec![marks[0]]).await?;
    assert!(first.completed.is_empty());
    let done = sync(pool.clone(), 1, marks.clone()).await?;
    assert_eq!(done.completed.len(), 1);
    assert_eq!(done.completed[0].1, if lost { 0 } else { total - 4 });
    assert_eq!(
        first.spills.iter().chain(&done.spills).map(|s| s.1).sum::<i32>(),
        if lost { total - 4 } else { 0 }
    );
    let repeated = sync(pool.clone(), 1, marks).await?;
    assert!(repeated.completed.is_empty() && repeated.spills.is_empty());
    Ok(())
}

#[test]
fn shield_and_loss_boundaries() {
    let r = super::Rates::default();
    assert_eq!(r.countdown, 600);
    assert_eq!(
        [0, 59, 60, 179, 180].map(|s| protected(s, r)),
        [true, true, false, false, true]
    );
    assert_eq!(
        [100, 99, 90, 51, 50, 1, 0].map(|h| retained(10, h, 100)),
        [10, 10, 9, 6, 5, 1, 0]
    );
}
