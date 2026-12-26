//! The war in the database: applications, who holds a fortress for the moment
//! and the final owner. Every function can run again after a lost answer.
use super::store::{load, Settled};
use super::{Applicant, Snapshot};
use crate::chat::guild_extras::lock_guilds;
use crate::game::events::schedule::Opening;
use chrono::NaiveDateTime;
use silkroad_protocol::fortress::{codes, WarSide};
use sqlx::{PgConnection, PgPool};

/// Help row 84.
const GUILD_LEVEL: i16 = 3;
const GUILD_MEMBERS: i64 = 7;

/// `Refused` and `Unknown` must not be committed.
#[allow(clippy::too_many_arguments)]
pub(super) async fn enrol(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    side: WarSide,
    fee: u64,
    seats: i64,
    gold: u64,
    account: i32,
) -> Result<Settled, sqlx::Error> {
    let (server, place) = (i32::from(server), fortress as i16);
    lock_guilds(db).await?;
    let led: Option<(i32, i16, i64, Option<i32>)> = sqlx::query_as(
        "SELECT g.id, g.level::smallint, (SELECT count(*) FROM local_guild_member o WHERE o.guild_id = g.id),
                a.alliance_id
         FROM local_guild_member m JOIN local_guild g ON g.id = m.guild_id
         JOIN characters c ON c.id = m.character_id AND c.deletion_end IS NULL
         LEFT JOIN local_alliance_guild a ON a.guild_id = g.id
         WHERE m.character_id = $1 AND m.grade = 3 AND g.server_id = $2",
    )
    .bind(character)
    .bind(server)
    .fetch_optional(&mut *db)
    .await?;
    let refused = |code| Ok(Settled::Refused(code));
    let Some((guild, level, members, alliance)) = led else { return refused(codes::NOT_MASTER) };
    if level < GUILD_LEVEL {
        return refused(codes::GUILD_LEVEL);
    }
    if members < GUILD_MEMBERS {
        return refused(codes::TOO_FEW_MEMBERS);
    }
    let (applied, owns, friendly, taken): (bool, bool, bool, i64) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM local_fortress_applicant WHERE guild_id = $1),
                EXISTS (SELECT 1 FROM local_fortress WHERE guild_id = $1),
                EXISTS (SELECT 1 FROM local_fortress f JOIN local_alliance_guild a ON a.guild_id = f.guild_id
                        WHERE f.server_id = $2 AND f.fortress_id = $3 AND a.alliance_id = $4),
                (SELECT count(*) FROM local_fortress_applicant WHERE server_id = $2 AND fortress_id = $3)",
    )
    .bind(guild)
    .bind(server)
    .bind(place)
    .bind(alliance)
    .fetch_one(&mut *db)
    .await?;
    if applied {
        return refused(codes::ALREADY_APPLIED);
    }
    if owns {
        return refused(codes::OWNS_FORTRESS);
    }
    // Allies of the owner may only defend, all others only attack.
    if friendly != (side == WarSide::Defence) {
        return refused(codes::ALLIANCE);
    }
    if taken >= seats {
        return refused(codes::WRONG_STATE);
    }
    let fee = if side == WarSide::Siege { fee } else { 0 };
    let (Ok(price), Ok(before)) = (i64::try_from(fee), i64::try_from(gold)) else {
        return refused(codes::WRONG_STATE);
    };
    if before < price {
        return refused(codes::GOLD);
    }
    sqlx::query("INSERT INTO local_fortress_applicant (guild_id, server_id, fortress_id, side, fee) VALUES ($1, $2, $3, $4, $5)")
        .bind(guild)
        .bind(server)
        .bind(place)
        .bind(side as i16)
        .bind(price)
        .execute(&mut *db)
        .await?;
    if price > 0 {
        let paid = sqlx::query(
            "UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4 AND deletion_end IS NULL",
        )
        .bind(before - price)
        .bind(character)
        .bind(account)
        .bind(before)
        .execute(&mut *db)
        .await?;
        if paid.rows_affected() != 1 {
            return Ok(Settled::Unknown);
        }
    }
    let applicant =
        Applicant { guild: guild as u32, fortress, side, alliance: alliance.unwrap_or_default() as u32 };
    Ok(Settled::Enrolled { applicant, paid: fee })
}

/// The fee stays paid, as the texts of the client say.
pub(super) async fn withdraw(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    side: WarSide,
) -> Result<Settled, sqlx::Error> {
    lock_guilds(db).await?;
    let led: Option<i32> = sqlx::query_scalar(
        "SELECT m.guild_id FROM local_guild_member m JOIN characters c ON c.id = m.character_id
         WHERE m.character_id = $1 AND m.grade = 3 AND c.deletion_end IS NULL",
    )
    .bind(character)
    .fetch_optional(&mut *db)
    .await?;
    let Some(guild) = led else { return Ok(Settled::Refused(codes::NOT_MASTER)) };
    let gone = sqlx::query(
        "DELETE FROM local_fortress_applicant WHERE guild_id = $1 AND server_id = $2 AND fortress_id = $3 AND side = $4",
    )
    .bind(guild)
    .bind(i32::from(server))
    .bind(fortress as i16)
    .bind(side as i16)
    .execute(db)
    .await?;
    Ok(if gone.rows_affected() == 1 {
        Settled::Withdrawn { guild: guild as u32, side }
    } else {
        Settled::Refused(codes::NO_APPLICATION)
    })
}

/// Stores that the war of this opening runs. After a restart the rows of the
/// same opening are still there and keep who holds the fortress.
pub(super) async fn begin(
    pool: PgPool,
    server: u16,
    fortresses: Vec<u32>,
    opening: Opening,
) -> Result<Snapshot, sqlx::Error> {
    let mut tx = pool.begin().await?;
    start(&mut tx, server, &fortresses, opening).await?;
    let snapshot = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok(snapshot)
}

pub(super) async fn start(
    db: &mut PgConnection,
    server: u16,
    fortresses: &[u32],
    opening: Opening,
) -> Result<(), sqlx::Error> {
    lock_guilds(db).await?;
    let others: Vec<i16> =
        sqlx::query_scalar("SELECT fortress_id FROM local_fortress_war WHERE server_id = $1 AND starts_at <> $2")
            .bind(i32::from(server))
            .bind(opening.start)
            .fetch_all(&mut *db)
            .await?;
    for fortress in others {
        close(db, server, fortress as u32).await?;
    }
    for fortress in fortresses {
        sqlx::query(
            "INSERT INTO local_fortress_war (server_id, fortress_id, starts_at, ends_at) VALUES ($1, $2, $3, $4)
             ON CONFLICT (server_id, fortress_id) DO UPDATE SET ends_at = EXCLUDED.ends_at",
        )
        .bind(i32::from(server))
        .bind(*fortress as i16)
        .bind(opening.start)
        .bind(opening.end)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// The heart fell. The first guild of the ranking that is still in this war
/// holds the fortress now.
pub(super) async fn conquer(
    pool: PgPool,
    server: u16,
    fortress: u32,
    ranking: Vec<u32>,
) -> Result<(Option<u32>, Snapshot), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let winner = take(&mut tx, server, fortress, &ranking).await?;
    let snapshot = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok((winner, snapshot))
}

pub(super) async fn take(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    ranking: &[u32],
) -> Result<Option<u32>, sqlx::Error> {
    let (server, fortress) = (i32::from(server), fortress as i16);
    lock_guilds(db).await?;
    for guild in ranking {
        let taken = sqlx::query(
            "UPDATE local_fortress_war SET taken = true, holder = $3 WHERE server_id = $1 AND fortress_id = $2
             AND EXISTS (SELECT 1 FROM local_guild WHERE id = $3)
             AND (EXISTS (SELECT 1 FROM local_fortress_applicant
                          WHERE guild_id = $3 AND server_id = $1 AND fortress_id = $2)
                  OR EXISTS (SELECT 1 FROM local_fortress
                             WHERE guild_id = $3 AND server_id = $1 AND fortress_id = $2))",
        )
        .bind(server)
        .bind(fortress)
        .bind(*guild as i32)
        .execute(&mut *db)
        .await?;
        if taken.rows_affected() == 1 {
            return Ok(Some(*guild));
        }
    }
    Ok(None)
}

/// Stores the final owners. The wars that are closed already are skipped.
pub(super) async fn finish(pool: PgPool, server: u16, fortresses: Vec<u32>) -> Result<Snapshot, sqlx::Error> {
    let mut tx = pool.begin().await?;
    lock_guilds(&mut tx).await?;
    for fortress in fortresses {
        close(&mut tx, server, fortress).await?;
    }
    let snapshot = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok(snapshot)
}

pub(super) async fn close_past(db: &mut PgConnection, server: u16, now: NaiveDateTime) -> Result<(), sqlx::Error> {
    lock_guilds(db).await?;
    let past: Vec<i16> =
        sqlx::query_scalar("SELECT fortress_id FROM local_fortress_war WHERE server_id = $1 AND ends_at <= $2")
            .bind(i32::from(server))
            .bind(now)
            .fetch_all(&mut *db)
            .await?;
    for fortress in past {
        close(db, server, fortress as u32).await?;
    }
    Ok(())
}

/// The guilds are locked. A new owner starts without a rate, an introduction
/// and the taxes of the old one, as after a disbanded guild.
pub(super) async fn close(db: &mut PgConnection, server: u16, fortress: u32) -> Result<(), sqlx::Error> {
    let (server, fortress) = (i32::from(server), fortress as i16);
    let war: Option<(bool, Option<i32>)> = sqlx::query_as(
        "DELETE FROM local_fortress_war WHERE server_id = $1 AND fortress_id = $2 RETURNING taken, holder",
    )
    .bind(server)
    .bind(fortress)
    .fetch_optional(&mut *db)
    .await?;
    let Some((taken, holder)) = war else { return Ok(()) };
    if taken {
        // The trigger clears the taxes when the owner goes.
        sqlx::query(
            "UPDATE local_fortress SET guild_id = NULL
             WHERE server_id = $1 AND fortress_id = $2 AND guild_id IS DISTINCT FROM $3",
        )
        .bind(server)
        .bind(fortress)
        .bind(holder)
        .execute(&mut *db)
        .await?;
        sqlx::query(
            "INSERT INTO local_fortress (server_id, fortress_id, guild_id)
             SELECT $1, $2, g.id FROM local_guild g WHERE g.id = $3
             AND NOT EXISTS (SELECT 1 FROM local_fortress o WHERE o.guild_id = g.id)
             ON CONFLICT (server_id, fortress_id) DO UPDATE
             SET guild_id = EXCLUDED.guild_id, tax_rate = 0, introduction = '' WHERE local_fortress.guild_id IS NULL",
        )
        .bind(server)
        .bind(fortress)
        .bind(holder)
        .execute(&mut *db)
        .await?;
    }
    sqlx::query("DELETE FROM local_fortress_applicant WHERE server_id = $1 AND fortress_id = $2")
        .bind(server)
        .bind(fortress)
        .execute(db)
        .await?;
    Ok(())
}
