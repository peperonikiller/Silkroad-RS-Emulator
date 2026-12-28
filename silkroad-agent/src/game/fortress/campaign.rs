//! The war in the database: applications, who holds a fortress for the moment
//! and the final owner. Every function can run again after a lost answer.
use super::store::{load, Purse, Settled};
use super::upgrades::{keep, raze, Remains};
use super::{guards, Applicant, Snapshot};
use super::war::SLIP;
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
    // The war began while the request was on its way.
    if fought(db, server, place).await? {
        return refused(codes::NOT_APPLICATION_PERIOD);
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

/// Whether a war for this fortress is stored.
pub(super) async fn fought(db: &mut PgConnection, server: i32, fortress: i16) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM local_fortress_war WHERE server_id = $1 AND fortress_id = $2)")
        .bind(server)
        .bind(fortress)
        .fetch_one(db)
        .await
}

/// A guild that cancels does not get the fee back, as the texts of the client
/// say. With `refund` the server gives up the application: the fortress takes
/// part in no war any more. Then the master gets the fee.
pub(super) async fn withdraw(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    side: WarSide,
    refund: Option<Purse>,
) -> Result<Settled, sqlx::Error> {
    lock_guilds(db).await?;
    if fought(db, server.into(), fortress as i16).await? {
        return Ok(Settled::Refused(codes::NOT_APPLICATION_PERIOD));
    }
    let led: Option<i32> = sqlx::query_scalar(
        "SELECT m.guild_id FROM local_guild_member m JOIN characters c ON c.id = m.character_id
         WHERE m.character_id = $1 AND m.grade = 3 AND c.deletion_end IS NULL",
    )
    .bind(character)
    .fetch_optional(&mut *db)
    .await?;
    let Some(guild) = led else { return Ok(Settled::Refused(codes::NOT_MASTER)) };
    let fee: Option<i64> = sqlx::query_scalar(
        "DELETE FROM local_fortress_applicant WHERE guild_id = $1 AND server_id = $2 AND fortress_id = $3 AND side = $4
         RETURNING fee",
    )
    .bind(guild)
    .bind(i32::from(server))
    .bind(fortress as i16)
    .bind(side as i16)
    .fetch_optional(&mut *db)
    .await?;
    let Some(fee) = fee else { return Ok(Settled::Refused(codes::NO_APPLICATION)) };
    let guild = guild as u32;
    let Some(purse) = refund else { return Ok(Settled::Withdrawn { guild, side }) };
    if fee > 0 {
        let before = i64::try_from(purse.gold).ok();
        let Some((before, after)) = before.and_then(|before| Some((before, before.checked_add(fee)?))) else {
            return Ok(Settled::Refused(codes::WRONG_STATE));
        };
        let paid = sqlx::query(
            "UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4 AND deletion_end IS NULL",
        )
        .bind(after)
        .bind(character)
        .bind(purse.account)
        .bind(before)
        .execute(db)
        .await?;
        if paid.rows_affected() != 1 {
            return Ok(Settled::Unknown);
        }
    }
    Ok(Settled::Refunded { guild, side, fee: fee as u64 })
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
    // Whatever is left of another war goes first.
    tidy(db, server, opening.start, fortresses, Some(opening)).await?;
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
        // From now on they belong to this war and end with it.
        sqlx::query("UPDATE local_fortress_applicant SET war = $3 WHERE server_id = $1 AND fortress_id = $2")
            .bind(i32::from(server))
            .bind(*fortress as i16)
            .bind(opening.start)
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
             AND NOT EXISTS (SELECT 1 FROM local_fortress WHERE guild_id = $3 AND (server_id, fortress_id) <> ($1, $2))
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
            raze(db, server, fortress).await?;
            return Ok(Some(*guild));
        }
    }
    Ok(None)
}

/// Stores the final owners and what is left of the structures. The wars that
/// are closed already are skipped.
pub(super) async fn finish(
    pool: PgPool,
    server: u16,
    fortresses: Vec<(u32, Vec<Remains>)>,
) -> Result<Snapshot, sqlx::Error> {
    let mut tx = pool.begin().await?;
    lock_guilds(&mut tx).await?;
    for (fortress, remains) in fortresses {
        if fought(&mut tx, server.into(), fortress as i16).await? {
            close(&mut tx, server, fortress).await?;
            keep(&mut tx, server, fortress, &remains).await?;
        }
    }
    let snapshot = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok(snapshot)
}

/// Takes back a war that did not take place. `ended` if its time is over.
pub(super) async fn abandon(
    pool: PgPool,
    server: u16,
    start: NaiveDateTime,
    ended: bool,
) -> Result<Snapshot, sqlx::Error> {
    let mut tx = pool.begin().await?;
    settle(&mut tx, server, start, ended).await?;
    let snapshot = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok(snapshot)
}

/// The guilds keep their applications, unless somebody took the fortress before
/// a restart and the time of the war is over. Then that counts.
pub(super) async fn settle(
    db: &mut PgConnection,
    server: u16,
    start: NaiveDateTime,
    ended: bool,
) -> Result<(), sqlx::Error> {
    lock_guilds(db).await?;
    if ended {
        let taken: Vec<i16> = sqlx::query_scalar(
            "SELECT fortress_id FROM local_fortress_war WHERE server_id = $1 AND starts_at = $2 AND taken",
        )
        .bind(i32::from(server))
        .bind(start)
        .fetch_all(&mut *db)
        .await?;
        for fortress in taken {
            close(db, server, fortress as u32).await?;
        }
    }
    release(db, server, start, None).await
}

/// Forgets the war with this beginning for one fortress or for all.
pub(super) async fn release(
    db: &mut PgConnection,
    server: u16,
    start: NaiveDateTime,
    fortress: Option<u32>,
) -> Result<(), sqlx::Error> {
    for sql in [
        "UPDATE local_fortress_applicant SET war = NULL
         WHERE server_id = $1 AND war = $2 AND ($3::smallint IS NULL OR fortress_id = $3)",
        "DELETE FROM local_fortress_war
         WHERE server_id = $1 AND starts_at = $2 AND ($3::smallint IS NULL OR fortress_id = $3)",
    ] {
        sqlx::query(sql)
            .bind(i32::from(server))
            .bind(start)
            .bind(fortress.map(|fortress| fortress as i16))
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}

/// Closes every war that is over.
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

/// Also ends the wars that cannot go on, because the schedule or the list of
/// fortresses changed or the clock went back. If somebody took the fortress,
/// that counts, but not if the war is still to come. Otherwise the applications
/// wait for the next war. Must not run next to a war.
pub(super) async fn tidy(
    db: &mut PgConnection,
    server: u16,
    now: NaiveDateTime,
    fortresses: &[u32],
    opening: Option<Opening>,
) -> Result<(), sqlx::Error> {
    close_past(db, server, now).await?;
    let rows: Vec<(i16, NaiveDateTime, bool)> =
        sqlx::query_as("SELECT fortress_id, starts_at, taken FROM local_fortress_war WHERE server_id = $1")
            .bind(i32::from(server))
            .fetch_all(&mut *db)
            .await?;
    for (fortress, start, taken) in rows {
        let fortress = fortress as u32;
        if opening.is_some_and(|opening| opening.start == start) && fortresses.contains(&fortress) {
            continue;
        }
        if taken && now + SLIP >= start {
            close(db, server, fortress).await?;
        } else {
            release(db, server, start, Some(fortress)).await?;
        }
    }
    Ok(())
}

/// The guilds are locked. A new owner starts without a rate, an introduction
/// and the taxes of the old one, as after a disbanded guild.
pub(super) async fn close(db: &mut PgConnection, server: u16, fortress: u32) -> Result<(), sqlx::Error> {
    let (server, fortress) = (i32::from(server), fortress as i16);
    let war: Option<(bool, Option<i32>, NaiveDateTime)> = sqlx::query_as(
        "DELETE FROM local_fortress_war WHERE server_id = $1 AND fortress_id = $2 RETURNING taken, holder, starts_at",
    )
    .bind(server)
    .bind(fortress)
    .fetch_optional(&mut *db)
    .await?;
    let Some((taken, holder, start)) = war else { return Ok(()) };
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
    // The guards were hired for this war.
    guards::dismiss_all(db, server, fortress).await?;
    // Who applied for the next war already keeps that.
    sqlx::query("DELETE FROM local_fortress_applicant WHERE server_id = $1 AND fortress_id = $2 AND war = $3")
        .bind(server)
        .bind(fortress)
        .bind(start)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO local_fortress_war_over (server_id, fortress_id, starts_at) VALUES ($1, $2, $3)
         ON CONFLICT (server_id, fortress_id) DO UPDATE SET starts_at = EXCLUDED.starts_at",
    )
    .bind(server)
    .bind(fortress)
    .bind(start)
    .execute(db)
    .await?;
    Ok(())
}
