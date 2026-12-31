//! Reverse Return uses server positions, never client-provided coordinates.
use crate::{
    comp::{
        net::Client,
        player::{PendingReturnScroll, Player},
        pos::Position,
        Health,
    },
    ext::{DbPool, Navmesh},
    input::PlayerInputEvent,
    persistence::ProgressionWrites,
    tasks::TaskCreator,
};
use bevy::prelude::*;
use silkroad_agent_persistence::WorldJoinCharacter;
use silkroad_game_base::{Heading, LocalPosition};
use silkroad_protocol::inventory::{
    ReverseList, ReverseListResult, ReversePoint, ReverseSave, ReverseSaveResult, ReverseTarget,
};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[derive(Default)]
pub(crate) struct Points {
    slots: [Option<Position>; 5],
    dirty: [bool; 5],
}

impl Points {
    pub(crate) fn load(character: &WorldJoinCharacter) -> Self {
        Self {
            slots: character.reverse_points.map(|point| {
                point.map(|p| {
                    let pos = LocalPosition(p.region.into(), cgmath::Vector3::new(p.x, p.y, p.z));
                    Position::new(pos.to_global(), Heading::from(p.heading))
                })
            }),
            ..Default::default()
        }
    }

    pub(crate) fn recall(&mut self, pos: Position) {
        self.remember(3, pos);
    }

    pub(crate) fn death(&mut self, pos: Position) {
        self.remember(4, pos);
    }

    /// Keep the last usable origin when a scroll cannot enter the new map.
    fn remember(&mut self, slot: usize, pos: Position) {
        if pos.copy_number() == 0 && !closed(pos.location().region()) {
            self.slots[slot] = Some(pos);
            self.dirty[slot] = true;
        }
    }

    pub(crate) fn destination(&self, target: ReverseTarget) -> Option<Position> {
        match target {
            ReverseTarget::Recall => self.slots[3],
            ReverseTarget::Death => self.slots[4],
            ReverseTarget::Saved(i @ 0..=2) => self.slots[i as usize],
            _ => None,
        }
    }

    fn list(&self) -> Vec<ReversePoint> {
        self.slots[..3]
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.map(|pos| encode(i as u8, pos)))
            .collect()
    }
}

fn encode(index: u8, pos: Position) -> ReversePoint {
    let p = pos.as_protocol();
    ReversePoint {
        index,
        region: p.region,
        x: p.pos_x,
        y: p.pos_y,
        z: p.pos_z,
    }
}

pub(crate) fn allowed(pos: &Position, navmesh: &Navmesh) -> bool {
    let region = pos.position().region();
    pos.copy_number() == 0 && !closed(region) && navmesh.has_region(region)
        // Somebody can only have been in a dungeon that a gate leads to.
        && (!region.is_dungeon() || super::caves::ways_in(navmesh).contains_key(&region) && navmesh.dungeon_floor(pos.position()).is_some())
}

/// A fortress is entered through its gates or with the return of its own guild.
/// Both check the guild, which a scroll does not.
fn closed(region: silkroad_definitions::Region) -> bool {
    super::arena::contains(region) || super::fortress::catalog::at(region).is_some()
}

async fn save(db: sqlx::PgPool, character: u32, p: ReversePoint) -> bool {
    let result = sqlx::query(
        "INSERT INTO character_reverse_points(character_id,point,region,x,y,z) VALUES($1,$2,$3,$4,$5,$6)
         ON CONFLICT(character_id,point) DO UPDATE SET region=EXCLUDED.region,x=EXCLUDED.x,y=EXCLUDED.y,z=EXCLUDED.z",
    )
    .bind(character as i32)
    .bind(i16::from(p.index))
    .bind(i32::from(p.region))
    .bind(p.x)
    .bind(p.y)
    .bind(p.z)
    .execute(&db)
    .await;
    if let Err(error) = result {
        tracing::error!(%error, "Saving reverse location failed");
        return false;
    }
    true
}

#[derive(Default)]
pub(crate) struct Pending(Vec<(Entity, u32, u8, Position, Receiver<bool>)>);

pub(crate) fn handle(
    mut saves: MessageReader<PlayerInputEvent<ReverseSave>>,
    mut lists: MessageReader<PlayerInputEvent<ReverseList>>,
    mut players: Query<(
        &Client,
        &mut Player,
        &Position,
        &Health,
        Has<PendingReturnScroll>,
        Has<super::recovery::Recovery>,
    )>,
    navmesh: Res<Navmesh>,
    mut pending: Local<Pending>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    let failure = ReverseSaveResult::Failure { error_code: 0x1803 };
    pending.0.retain_mut(|(entity, id, index, pos, rx)| {
        let ok = match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            result => result.unwrap_or(false),
        };
        if let Ok((client, mut player, ..)) = players.get_mut(*entity) {
            if player.character.id == *id {
                if ok {
                    player.reverse.slots[*index as usize] = Some(*pos);
                    client.send(ReverseSaveResult::Success {
                        point: encode(*index, *pos),
                    });
                } else {
                    client.send(failure);
                }
            }
        }
        false
    });
    for request in lists.read() {
        if let Ok((client, player, ..)) = players.get(request.player) {
            client.send(ReverseListResult::Success {
                points: player.reverse.list(),
            });
        }
    }
    for request in saves.read() {
        let Ok((client, player, pos, hp, casting, loading)) = players.get(request.player) else {
            continue;
        };
        let index = request.input.index;
        if index >= 3
            || player.character.state != silkroad_game_base::SpawningState::Finished
            || hp.is_dead()
            || casting
            || loading
            || !allowed(pos, &navmesh)
            || pending.0.iter().any(|v| v.0 == request.player)
        {
            client.send(failure);
            continue;
        }
        let id = player.character.id;
        let work = save((**pool).clone(), id, encode(index, *pos));
        pending.0.push((
            request.player,
            id,
            index,
            *pos,
            writes.enqueue(&tasks, player.user.id, work),
        ));
    }
    for (_, mut player, ..) in &mut players {
        for index in [3, 4] {
            if player.reverse.dirty[index] {
                player.reverse.dirty[index] = false;
                if let Some(pos) = player.reverse.slots[index] {
                    let work = save((**pool).clone(), player.character.id, encode(index as u8, pos));
                    let _ = writes.enqueue(&tasks, player.user.id, work);
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires local Postgres, uses temporary tables only"]
async fn public_drop_database_reverse_points() -> Result<(), sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters(id INTEGER PRIMARY KEY);
        SET search_path TO pg_temp; INSERT INTO pg_temp.characters VALUES(1),(2);")
        .execute(&pool).await?;
    let schema = include_str!("../../../migrations/20261223000001_reverse_points.sql")
        .replace("CREATE TABLE", "CREATE TEMP TABLE");
    sqlx::raw_sql(&schema).execute(&pool).await?;
    for (character, index, x) in [(1, 0, 1.), (2, 0, 2.), (1, 0, 3.), (1, 4, 4.)] {
        assert!(save(pool.clone(), character, ReversePoint { index, region: 25000, x, y: 0., z: 2. }).await);
    }
    let rows: Vec<(i32, i16, f32)> = sqlx::query_as(
        "SELECT character_id, point, x FROM pg_temp.character_reverse_points ORDER BY 1, 2"
    ).fetch_all(&pool).await?;
    assert_eq!(rows, [(1, 0, 3.), (1, 4, 4.), (2, 0, 2.)]);
    Ok(())
}

#[test]
fn no_scroll_leads_into_a_fortress() {
    super::fortress::catalog::set_regions_for_test();
    for inside in [17221u16, 17990, 14661] {
        assert!(closed(inside.into()));
        // A guild recall only starts in a town.
        assert!(!crate::world::monster_data::is_town(inside.into()));
    }
    assert!(!closed(25000u16.into()));
}

#[test]
fn closed_maps_preserve_both_saved_origins_without_queuing_writes() {
    super::fortress::catalog::set_regions_for_test();
    let place = |region: u16| Position::new(
        LocalPosition(region.into(), cgmath::Vector3::new(150., 10., 300.)).to_global(),
        Heading::from(0u16),
    );
    let mut points = Points::default();
    points.recall(place(25000));
    points.death(place(25001));
    assert!(points.dirty[3] && points.dirty[4]);
    points.dirty.fill(false);
    for region in [17221, 17990, 14661, 29910] {
        points.death(place(region));
        points.recall(place(region));
        assert_eq!(points.destination(ReverseTarget::Recall).unwrap().location().region().id(), 25000);
        assert_eq!(points.destination(ReverseTarget::Death).unwrap().location().region().id(), 25001);
        assert_eq!(points.dirty, [false; 5]);
    }
}

#[test]
fn personal_slots_never_alias_last_recall_or_death() {
    let mut points = Points::default();
    assert!(points.destination(ReverseTarget::Recall).is_none());
    let origin = Position::new(
        LocalPosition(25000u16.into(), cgmath::Vector3::new(150., 10., 300.)).to_global(),
        Heading::from(0u16),
    );
    points.recall(origin);
    assert!(points.destination(ReverseTarget::Death).is_none());
    points.death(origin);
    // A death in an arena must not replace a point that a scroll can reach.
    let arena = LocalPosition(29910u16.into(), cgmath::Vector3::new(400., 0., 100.)).to_global();
    points.death(Position::new(arena, Heading::from(0u16)));
    let kept = points.destination(ReverseTarget::Death).unwrap();
    assert_eq!(kept.location().region().id(), 25000);
    assert!(points.destination(ReverseTarget::Saved(3)).is_none());
    assert!(points.list().is_empty());
    points.slots[1] = Some(origin);
    assert_eq!(points.list(), vec![encode(1, origin)]);
}
