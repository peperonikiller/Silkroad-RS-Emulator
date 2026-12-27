//! The points and the periods in the database. The points themselves are added by
//! the transaction of the quest that pays them.
use chrono::{Duration, NaiveDateTime};
use silkroad_protocol::egypt_temple::TempleUnion;
use sqlx::{PgConnection, PgPool};
use std::cmp::Ordering;

/// Merchants with hunters, and thieves.
pub(super) type Points = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decision {
    pub(super) start: NaiveDateTime,
    pub(super) entrants: TempleUnion,
}

/// By group of shrines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub(super) points: [Points; 2],
    pub(super) periods: [Option<Decision>; 2],
}

/// Unofficial: the union with more points enters. After a tie everybody enters
/// the shrines of Anubis and Isis, and nobody those of Haroeris and Seth. The last
/// part has a text in the client.
pub(super) fn winner(group: usize, (hunters, thieves): Points) -> TempleUnion {
    match hunters.cmp(&thieves) {
        Ordering::Greater => TempleUnion::Hunters,
        Ordering::Less => TempleUnion::Thieves,
        Ordering::Equal if group == 0 => TempleUnion::Everybody,
        Ordering::Equal => TempleUnion::Nobody,
    }
}

fn stored(entrants: i16) -> TempleUnion {
    match entrants {
        1 => TempleUnion::Hunters,
        2 => TempleUnion::Thieves,
        3 => TempleUnion::Everybody,
        _ => TempleUnion::Nobody,
    }
}

/// Decides the periods that began, then reads everything. `due` is by group.
pub(super) async fn read(
    pool: &PgPool,
    server: u16,
    due: [Option<NaiveDateTime>; 2],
) -> Result<Snapshot, sqlx::Error> {
    let mut tx = pool.begin().await?;
    for (group, start) in due.into_iter().enumerate() {
        if let Some(start) = start {
            decide(&mut tx, server, group, start).await?;
        }
    }
    let snapshot = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok(snapshot)
}

/// A clock that is set back by less than this does not decide an earlier period again. A clock
/// that was wrong by more does not close the shrines for as long.
const SET_BACK: Duration = Duration::days(1);

/// Compares and clears the points once for each beginning. A quest that is turned
/// in at the same time counts before or after that, never for both periods.
pub(super) async fn decide(db: &mut PgConnection, server: u16, group: usize, start: NaiveDateTime) -> Result<(), sqlx::Error> {
    let (server, shrines) = (i32::from(server), group as i16);
    sqlx::query(
        "INSERT INTO local_temple_points (server_id, shrine_group, union_id) VALUES ($1, $2, 1), ($1, $2, 2)
         ON CONFLICT DO NOTHING",
    )
    .bind(server)
    .bind(shrines)
    .execute(&mut *db)
    .await?;
    let points: Vec<i64> = sqlx::query_scalar(
        "SELECT points FROM local_temple_points WHERE server_id = $1 AND shrine_group = $2 ORDER BY union_id FOR UPDATE",
    )
    .bind(server)
    .bind(shrines)
    .fetch_all(&mut *db)
    .await?;
    let known: Option<NaiveDateTime> =
        sqlx::query_scalar("SELECT starts_at FROM local_temple_period WHERE server_id = $1 AND shrine_group = $2")
            .bind(server)
            .bind(shrines)
            .fetch_optional(&mut *db)
            .await?;
    if known.is_some_and(|known| start <= known && known - start < SET_BACK) {
        return Ok(());
    }
    let entrants = winner(group, (points[0] as u64, points[1] as u64));
    sqlx::query("UPDATE local_temple_points SET points = 0 WHERE server_id = $1 AND shrine_group = $2")
        .bind(server)
        .bind(shrines)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO local_temple_period (server_id, shrine_group, starts_at, entrants) VALUES ($1, $2, $3, $4)
         ON CONFLICT (server_id, shrine_group)
         DO UPDATE SET starts_at = EXCLUDED.starts_at, entrants = EXCLUDED.entrants",
    )
    .bind(server)
    .bind(shrines)
    .bind(start)
    .bind(entrants as i16)
    .execute(&mut *db)
    .await?;
    Ok(())
}

pub(super) async fn load(db: &mut PgConnection, server: u16) -> Result<Snapshot, sqlx::Error> {
    let mut snapshot = Snapshot::default();
    let points: Vec<(i16, i16, i64)> =
        sqlx::query_as("SELECT shrine_group, union_id, points FROM local_temple_points WHERE server_id = $1")
            .bind(i32::from(server))
            .fetch_all(&mut *db)
            .await?;
    for (group, union, amount) in points {
        let row = &mut snapshot.points[group as usize];
        *(if union == 1 { &mut row.0 } else { &mut row.1 }) = amount as u64;
    }
    let periods: Vec<(i16, NaiveDateTime, i16)> =
        sqlx::query_as("SELECT shrine_group, starts_at, entrants FROM local_temple_period WHERE server_id = $1")
            .bind(i32::from(server))
            .fetch_all(&mut *db)
            .await?;
    for (group, start, entrants) in periods {
        snapshot.periods[group as usize] = Some(Decision { start, entrants: stored(entrants) });
    }
    Ok(snapshot)
}
