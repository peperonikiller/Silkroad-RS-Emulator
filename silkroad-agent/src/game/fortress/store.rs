//! Owners, tax rates and tax income in the database.
use super::catalog::FORTRESSES;
use super::{Holding, Tax};
use crate::chat::guild_extras::lock_guilds;
use crate::config::FortressOwners;
use crate::persistence::WriteOutcome;
use silkroad_protocol::fortress::codes;
use sqlx::{PgConnection, PgPool};
use std::collections::{BTreeMap, HashSet};

type OwnerRow = (i16, i32, String, String, i16, String, Option<i32>, Vec<i32>);

/// `owners` only until the first success.
pub(super) async fn read(
    pool: &PgPool,
    server: u16,
    owners: Option<FortressOwners>,
) -> Result<BTreeMap<u32, Holding>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    if let Some(owners) = owners {
        claim(&mut tx, server, &owners).await?;
    }
    let owned = load(&mut tx, server).await?;
    tx.commit().await?;
    Ok(owned)
}

/// Only fortresses that have an owner.
pub(super) async fn load(db: &mut PgConnection, server: u16) -> Result<BTreeMap<u32, Holding>, sqlx::Error> {
    let rows: Vec<OwnerRow> = sqlx::query_as(
        "SELECT f.fortress_id, g.id, g.name::text, c.charname::text, f.tax_rate, f.introduction, a.alliance_id,
                ARRAY(SELECT o.guild_id FROM local_alliance_guild o WHERE o.alliance_id = a.alliance_id)
         FROM local_fortress f JOIN local_guild g ON g.id = f.guild_id
         JOIN local_guild_member m ON m.guild_id = g.id AND m.grade = 3
         JOIN characters c ON c.id = m.character_id
         LEFT JOIN local_alliance_guild a ON a.guild_id = g.id
         WHERE f.server_id = $1",
    )
    .bind(i32::from(server))
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(fortress, guild, name, master, rate, introduction, alliance, allies)| {
            let holding = Holding {
                guild: guild as u32,
                name,
                master,
                rate: rate.clamp(0, 20) as u8,
                introduction,
                alliance: alliance.unwrap_or_default() as u32,
                allies: allies.into_iter().map(|guild| guild as u32).collect::<HashSet<_>>(),
            };
            (fortress as u32, holding)
        })
        .collect())
}

/// Gives fortresses without an owner to the configured guilds.
pub(super) async fn claim(db: &mut PgConnection, server: u16, owners: &FortressOwners) -> Result<(), sqlx::Error> {
    lock_guilds(db).await?;
    for fortress in &FORTRESSES {
        let Some(name) = fortress.first_owner(owners) else { continue };
        let given = sqlx::query(
            "INSERT INTO local_fortress (server_id, fortress_id, guild_id)
             SELECT $1, $2, g.id FROM local_guild g WHERE g.server_id = $1 AND lower(g.name) = lower($3)
             AND NOT EXISTS (SELECT 1 FROM local_fortress o WHERE o.guild_id = g.id)
             ON CONFLICT (server_id, fortress_id) DO UPDATE
             SET guild_id = EXCLUDED.guild_id, tax_rate = 0, introduction = '' WHERE local_fortress.guild_id IS NULL",
        )
        .bind(i32::from(server))
        .bind(fortress.id as i16)
        .bind(name)
        .execute(&mut *db)
        .await?;
        if given.rows_affected() == 1 {
            tracing::info!(fortress = fortress.id, "Fortress given to the configured guild");
        }
    }
    Ok(())
}

impl Tax {
    /// Runs in the transaction of the purchase or sale. The lock on the owner
    /// is shared between customers. A guild that disbands waits for it, so its
    /// taxes are cleared with this one, or this one is not kept.
    pub(crate) async fn write(&self, db: &mut PgConnection) -> Result<(), sqlx::Error> {
        sqlx::query(
            "WITH owned AS (SELECT server_id, fortress_id FROM local_fortress
                            WHERE server_id = $1 AND fortress_id = $2 AND guild_id = $4 FOR KEY SHARE)
             INSERT INTO local_fortress_income (server_id, fortress_id, amount)
             SELECT server_id, fortress_id, $3 FROM owned",
        )
            .bind(i32::from(self.server))
            .bind(self.fortress as i16)
            .bind(self.amount as i64)
            .bind(self.guild as i32)
            .execute(db)
            .await
            .map(drop)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Look,
    Rate(u8),
    Introduction(Option<String>),
    /// `gold` is what the master carries now.
    Levy { amount: u64, gold: u64, account: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Settled {
    Taxes { rate: u8, income: u64 },
    Rate(u8),
    Introduction(String),
    IntroductionSaved(String),
    Levied(u64),
    Refused(u16),
    /// The database may or may not have the change.
    Unknown,
}

pub(super) async fn run(pool: PgPool, server: u16, fortress: u32, character: u32, order: Order) -> Settled {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let settled = apply(&mut tx, server, fortress, character as i32, &order).await?;
        if matches!(settled, Settled::Refused(_) | Settled::Unknown) {
            tx.rollback().await?;
            return Ok(settled);
        }
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), character, "fortress") {
            WriteOutcome::Stored => settled,
            WriteOutcome::Rejected => Settled::Refused(codes::WRONG_STATE),
            WriteOutcome::Uncertain => Settled::Unknown,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Fortress change rolled back");
        Settled::Refused(codes::WRONG_STATE)
    })
}

/// `Refused` and `Unknown` must not be committed.
pub(super) async fn apply(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    order: &Order,
) -> Result<Settled, sqlx::Error> {
    let (server, fortress) = (i32::from(server), fortress as i16);
    lock_guilds(db).await?;
    let owned: Option<(i16, String, i64)> = sqlx::query_as(
        "SELECT f.tax_rate, f.introduction, f.tax_income FROM local_fortress f
         JOIN local_guild_member m ON m.guild_id = f.guild_id AND m.character_id = $3 AND m.grade = 3
         JOIN characters c ON c.id = m.character_id AND c.deletion_end IS NULL
         WHERE f.server_id = $1 AND f.fortress_id = $2 FOR NO KEY UPDATE OF f",
    )
    .bind(server)
    .bind(fortress)
    .bind(character)
    .fetch_optional(&mut *db)
    .await?;
    let Some((rate, introduction, stored)) = owned else { return Ok(Settled::Refused(codes::NOT_MASTER)) };
    let settled = match order {
        Order::Look => {
            Settled::Taxes { rate: rate as u8, income: collect(db, server, fortress, stored, 0).await? as u64 }
        },
        Order::Rate(new) if i16::from(*new) == rate => Settled::Refused(codes::SAME_RATE),
        Order::Rate(new) => {
            sqlx::query("UPDATE local_fortress SET tax_rate = $3 WHERE server_id = $1 AND fortress_id = $2")
                .bind(server)
                .bind(fortress)
                .bind(i16::from(*new))
                .execute(&mut *db)
                .await?;
            Settled::Rate(*new)
        },
        Order::Introduction(None) => Settled::Introduction(introduction),
        Order::Introduction(Some(text)) => {
            sqlx::query("UPDATE local_fortress SET introduction = $3 WHERE server_id = $1 AND fortress_id = $2")
                .bind(server)
                .bind(fortress)
                .bind(text)
                .execute(&mut *db)
                .await?;
            Settled::IntroductionSaved(text.clone())
        },
        Order::Levy { amount, gold, account } => {
            let (Ok(taken), Ok(before)) = (i64::try_from(*amount), i64::try_from(*gold)) else {
                return Ok(Settled::Refused(codes::WRONG_STATE));
            };
            let Some(after) = before.checked_add(taken).filter(|_| taken > 0) else {
                return Ok(Settled::Refused(codes::WRONG_STATE));
            };
            if collect(db, server, fortress, stored, taken).await? < 0 {
                return Ok(Settled::Refused(codes::WRONG_STATE));
            }
            let paid = sqlx::query(
                "UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4 AND deletion_end IS NULL",
            )
            .bind(after)
            .bind(character)
            .bind(account)
            .bind(before)
            .execute(&mut *db)
            .await?;
            if paid.rows_affected() != 1 {
                return Ok(Settled::Unknown);
            }
            Settled::Levied(*amount)
        },
    };
    Ok(settled)
}

/// Adds the rows of single trades to the income and takes `taken` from it.
/// A negative result was not stored.
async fn collect(
    db: &mut PgConnection,
    server: i32,
    fortress: i16,
    stored: i64,
    taken: i64,
) -> Result<i64, sqlx::Error> {
    let gained: i64 = sqlx::query_scalar(
        "WITH gone AS (DELETE FROM local_fortress_income WHERE server_id = $1 AND fortress_id = $2 RETURNING amount)
         SELECT coalesce(sum(amount), 0)::bigint FROM gone",
    )
    .bind(server)
    .bind(fortress)
    .fetch_one(&mut *db)
    .await?;
    let left = stored.saturating_add(gained) - taken;
    if left >= 0 {
        sqlx::query("UPDATE local_fortress SET tax_income = $3 WHERE server_id = $1 AND fortress_id = $2")
            .bind(server)
            .bind(fortress)
            .bind(left)
            .execute(db)
            .await?;
    }
    Ok(left)
}
