//! The crest transactions.
use super::{Kind, Order};
use crate::chat::guild_extras::lock_guilds;
use crate::game::spend_item::Spend;
use crate::persistence::WriteOutcome;
use silkroad_protocol::guild_crest::{CrestReply, CREST_BYTES};
use sqlx::{PgConnection, PgPool};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    /// The player may not do this. Nothing changed.
    Refused,
    /// The stored bag differs or the commit was not acknowledged.
    Reload,
}

pub(super) async fn change(pool: PgPool, actor: u32, guild: u32, order: Order, item: Spend) -> Outcome {
    let attempt = async {
        let mut tx = pool.begin().await?;
        let outcome = write(&mut tx, actor as i32, guild as i32, &order, item).await?;
        if outcome != Outcome::Done {
            tx.rollback().await?;
            return Ok(outcome);
        }
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), actor, "guild crest") {
            WriteOutcome::Stored => Outcome::Done,
            WriteOutcome::Rejected => Outcome::Refused,
            WriteOutcome::Uncertain => Outcome::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, actor, "Crest change rolled back");
        Outcome::Refused
    })
}

/// The lowest level of the guild whose master registers a crest
/// (SRO_GGW_GDG_CREST). A crest from before this rule stays and can be deleted.
fn lowest_level(kind: Kind) -> i16 {
    match kind {
        Kind::Guild => 4,
        Kind::Alliance => 5,
    }
}

/// Only `Done` may be committed.
pub(super) async fn write(
    db: &mut PgConnection,
    actor: i32,
    guild: i32,
    order: &Order,
    item: Spend,
) -> Result<Outcome, sqlx::Error> {
    sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *db).await?;
    lock_guilds(db).await?;
    // The guild of a master, or the alliance that this guild leads.
    let owner: Option<i32> = sqlx::query_scalar(match order.kind {
        Kind::Guild => {
            "SELECT guild_id FROM local_guild_member WHERE character_id = $1 AND guild_id = $2 AND grade = 3"
        },
        Kind::Alliance => {
            "SELECT a.id FROM local_guild_member m JOIN local_alliance a ON a.leader = m.guild_id
             WHERE m.character_id = $1 AND m.guild_id = $2 AND m.grade = 3
               AND (SELECT count(*) FROM local_alliance_guild g WHERE g.alliance_id = a.id) > 1"
        },
    })
    .bind(actor)
    .bind(guild)
    .fetch_optional(&mut *db)
    .await?;
    let Some(owner) = owner else { return Ok(Outcome::Refused) };
    if order.picture.is_some() {
        let level: i16 = sqlx::query_scalar("SELECT level FROM local_guild WHERE id = $1")
            .bind(guild)
            .fetch_one(&mut *db)
            .await?;
        if level < lowest_level(order.kind) {
            return Ok(Outcome::Refused);
        }
    }
    let changed = match (&order.picture, order.kind) {
        // The client asks the player to delete the old crest first.
        (Some(pixels), Kind::Guild) => {
            sqlx::query("INSERT INTO local_guild_crest (guild_id, pixels) VALUES ($1, $2) ON CONFLICT (guild_id) DO NOTHING")
                .bind(owner)
                .bind(&pixels[..])
        },
        (Some(pixels), Kind::Alliance) => sqlx::query(
            "INSERT INTO local_alliance_crest (alliance_id, pixels) VALUES ($1, $2) ON CONFLICT (alliance_id) DO NOTHING",
        )
        .bind(owner)
        .bind(&pixels[..]),
        (None, Kind::Guild) => sqlx::query("DELETE FROM local_guild_crest WHERE guild_id = $1").bind(owner),
        (None, Kind::Alliance) => sqlx::query("DELETE FROM local_alliance_crest WHERE alliance_id = $1").bind(owner),
    }
    .execute(&mut *db)
    .await?;
    if changed.rows_affected() != 1 {
        return Ok(Outcome::Refused);
    }
    Ok(if item.write(db, actor).await? { Outcome::Done } else { Outcome::Reload })
}

/// The answer to 766C, if there is such a crest.
pub(super) async fn picture(pool: PgPool, kind: Kind, guild: i32) -> Result<Option<CrestReply>, sqlx::Error> {
    read(&mut *pool.acquire().await?, kind, guild).await
}

pub(super) async fn read(db: &mut PgConnection, kind: Kind, guild: i32) -> Result<Option<CrestReply>, sqlx::Error> {
    // The client files the picture under the name of the guild that it asked for.
    let row: Option<(i32, Vec<u8>, String)> = sqlx::query_as(match kind {
        Kind::Guild => {
            "SELECT c.number, c.pixels, g.name::text FROM local_guild_crest c JOIN local_guild g ON g.id = c.guild_id
             WHERE c.guild_id = $1"
        },
        Kind::Alliance => {
            "SELECT c.number, c.pixels, g.name::text FROM local_alliance_crest c
             JOIN local_alliance_guild p ON p.alliance_id = c.alliance_id JOIN local_guild g ON g.id = p.guild_id
             WHERE p.guild_id = $1"
        },
    })
    .bind(guild)
    .fetch_optional(db)
    .await?;
    Ok(row.and_then(|(number, pixels, guild)| {
        let pixels = <[u8; CREST_BYTES]>::try_from(pixels).ok()?;
        Some(CrestReply::Success { kind: kind.wire(), number: number as u32, pixels, guild })
    }))
}
