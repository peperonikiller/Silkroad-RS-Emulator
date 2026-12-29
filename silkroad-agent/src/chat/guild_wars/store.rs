//! The guild war transactions.
use super::super::guild_extras::{lock_guilds, rules::*};
use crate::persistence::WriteOutcome;
use sqlx::{PgConnection, PgPool};
use std::collections::{BTreeMap, HashMap};

/// What a member did in a war.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Figures {
    pub points: u32,
    pub kills: u32,
    pub deaths: u32,
}

/// By guild and member, because somebody may change the side during a war.
pub(super) type Members = BTreeMap<(u32, u32), Figures>;

/// An open war as it is stored. `left` counts from the time of the query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stored {
    pub id: u32,
    pub guilds: [u32; 2],
    pub names: [String; 2],
    pub victory: u8,
    pub points: [u32; 2],
    pub left: u64,
    pub members: Members,
}

pub(super) async fn open(pool: PgPool) -> Result<Vec<Stored>, sqlx::Error> {
    let mut db = pool.acquire().await?;
    read_open(&mut db).await
}

pub(super) async fn read_open(db: &mut PgConnection) -> Result<Vec<Stored>, sqlx::Error> {
    type Row = (i32, i32, i32, String, String, i16, i32, i32, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT w.id, w.guild_a, w.guild_b, a.name::text, b.name::text, w.victory, w.points_a, w.points_b,
           greatest(ceil(extract(epoch FROM w.ends_at - now())), 0)::bigint
         FROM local_guild_war w JOIN local_guild a ON a.id = w.guild_a JOIN local_guild b ON b.id = w.guild_b
         WHERE w.ended_at IS NULL ORDER BY w.id",
    )
    .fetch_all(&mut *db)
    .await?;
    let figures: Vec<(i32, i32, i32, i32, i32, i32)> = sqlx::query_as(
        "SELECT f.war_id, f.guild_id, f.character_id, f.points, f.kills, f.deaths
         FROM local_guild_war_member f JOIN local_guild_war w ON w.id = f.war_id WHERE w.ended_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    let mut members: HashMap<i32, Members> = HashMap::new();
    for (war, guild, member, points, kills, deaths) in figures {
        let figures = Figures { points: points as u32, kills: kills as u32, deaths: deaths as u32 };
        members.entry(war).or_default().insert((guild as u32, member as u32), figures);
    }
    Ok(rows
        .into_iter()
        .map(|(id, a, b, first, second, victory, points_a, points_b, left)| Stored {
            id: id as u32,
            guilds: [a as u32, b as u32],
            names: [first, second],
            victory: victory as u8,
            points: [points_a as u32, points_b as u32],
            left: left as u64,
            members: members.remove(&id).unwrap_or_default(),
        })
        .collect())
}

/// What both masters agreed on. The first guild asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Agreement {
    pub guilds: [u32; 2],
    pub masters: [u32; 2],
    pub victory: u8,
    pub seconds: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Begun {
    Stored(u32),
    Refused(u16),
    /// The connection was lost at the commit.
    Unknown,
}

pub(super) async fn begin(pool: PgPool, agreement: Agreement) -> Begun {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let id = match try_begin(&mut tx, agreement).await? {
            Ok(id) => id,
            Err(error) => {
                tx.rollback().await?;
                return Ok(Begun::Refused(error));
            },
        };
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), agreement.masters[0], "guild war") {
            WriteOutcome::Stored => Begun::Stored(id),
            WriteOutcome::Rejected => Begun::Refused(NOT_DONE),
            WriteOutcome::Uncertain => Begun::Unknown,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Guild war rolled back");
        Begun::Refused(NOT_DONE)
    })
}

/// Only `Ok(Ok(_))` may be committed.
pub(super) async fn try_begin(db: &mut PgConnection, agreement: Agreement) -> Result<Result<u32, u16>, sqlx::Error> {
    lock_guilds(db).await?;
    let [a, b] = agreement.guilds.map(|guild| guild as i32);
    let [first, second] = agreement.masters.map(|master| master as i32);
    let (masters, allied, hostile): (i64, bool, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM local_guild_member m JOIN characters c ON c.id = m.character_id
             WHERE m.grade = 3 AND c.deletion_end IS NULL
               AND ((m.guild_id = $1 AND m.character_id = $3) OR (m.guild_id = $2 AND m.character_id = $4))),
           EXISTS (SELECT 1 FROM local_alliance_guild p JOIN local_alliance_guild o ON o.alliance_id = p.alliance_id
             WHERE p.guild_id = $1 AND o.guild_id = $2),
           EXISTS (SELECT 1 FROM local_guild_war WHERE ended_at IS NULL
             AND ((guild_a = $1 AND guild_b = $2) OR (guild_a = $2 AND guild_b = $1)))",
    )
    .bind(a)
    .bind(b)
    .bind(first)
    .bind(second)
    .fetch_one(&mut *db)
    .await?;
    if a == b || masters != 2 {
        return Ok(Err(DENIED));
    }
    if allied {
        return Ok(Err(super::ALLY));
    }
    if hostile {
        return Ok(Err(HOSTILE));
    }
    let id: i32 = sqlx::query_scalar(
        "INSERT INTO local_guild_war (guild_a, guild_b, victory, ends_at)
         VALUES ($1, $2, $3, now() + $4::integer * interval '1 second') RETURNING id",
    )
    .bind(a)
    .bind(b)
    .bind(i16::from(agreement.victory))
    .bind(agreement.seconds as i32)
    .fetch_one(db)
    .await?;
    Ok(Ok(id as u32))
}

/// The score of a war. `over` holds the winner, 0 for a draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Score {
    pub id: u32,
    pub points: [u32; 2],
    pub over: Option<u32>,
    pub members: Members,
}

pub(super) async fn save(pool: PgPool, scores: Vec<Score>) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    write_scores(&mut tx, &scores).await?;
    tx.commit().await
}

/// Writing the same scores twice changes nothing.
pub(super) async fn write_scores(db: &mut PgConnection, scores: &[Score]) -> Result<(), sqlx::Error> {
    for score in scores {
        let column = |value: fn(&((u32, u32), Figures)) -> u32| -> Vec<i32> {
            score.members.iter().map(|(key, figures)| value(&(*key, *figures)) as i32).collect()
        };
        // Before the war is closed. A character or guild that is gone must not hold up the score.
        sqlx::query(
            "INSERT INTO local_guild_war_member (war_id, guild_id, character_id, points, kills, deaths)
             SELECT w.id, f.guild_id, c.id, f.points, f.kills, f.deaths
             FROM unnest($2::int[], $3::int[], $4::int[], $5::int[], $6::int[])
               AS f(guild_id, character_id, points, kills, deaths)
             JOIN local_guild_war w ON w.id = $1 AND w.ended_at IS NULL
             JOIN characters c ON c.id = f.character_id
             ON CONFLICT (character_id, guild_id, war_id)
             DO UPDATE SET points = excluded.points, kills = excluded.kills, deaths = excluded.deaths",
        )
        .bind(score.id as i32)
        .bind(column(|(key, _)| key.0))
        .bind(column(|(key, _)| key.1))
        .bind(column(|(_, figures)| figures.points))
        .bind(column(|(_, figures)| figures.kills))
        .bind(column(|(_, figures)| figures.deaths))
        .execute(&mut *db)
        .await?;
        sqlx::query(
            "UPDATE local_guild_war SET points_a = $2, points_b = $3,
               ended_at = CASE WHEN $4 THEN now() END, winner = nullif($5, 0)
             WHERE id = $1 AND ended_at IS NULL",
        )
        .bind(score.id as i32)
        .bind(score.points[0] as i32)
        .bind(score.points[1] as i32)
        .bind(score.over.is_some())
        .bind(score.over.unwrap_or_default() as i32)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Those of these guilds that still exist.
pub(super) async fn existing(pool: PgPool, guilds: Vec<i32>) -> Result<Vec<i32>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM local_guild WHERE id = ANY($1)").bind(guilds).fetch_all(&pool).await
}
