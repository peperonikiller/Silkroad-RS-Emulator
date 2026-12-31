use super::Career;
use crate::comp::inventory::apply_inventory_tx;
use crate::persistence::{retry_rolled_back, WriteOutcome};
use silkroad_agent_persistence::storage_slot;
use silkroad_definitions::inventory::EquipmentSlot;
use silkroad_game_base::InventoryChange;
use silkroad_protocol::jobs::JobError;
use sqlx::{PgPool, Postgres, Transaction};
use std::sync::Arc;

pub(crate) async fn load(pool: &PgPool, character: u32) -> Result<Career, sqlx::Error> {
    let row: (Option<String>, i16, i64, i16, i16, bool) =
        sqlx::query_as("SELECT j.alias, COALESCE(j.level,1)::smallint, COALESCE(j.exp,0), COALESCE(j.rank,0)::smallint,
                               c.specialty_boxes, c.job_target_trade FROM characters c LEFT JOIN character_jobs j ON j.character_id = c.id
                        WHERE c.id = $1")
            .bind(character as i32)
            .fetch_one(pool)
            .await?;
    let (alias, level, exp, rank, boxes, target_trade) = row;
    let invalid = |_| sqlx::Error::Decode(format!("invalid job data of character {character}").into());
    Ok(Career {
        alias,
        target_trade,
        boxes: boxes.try_into().map_err(invalid)?,
        level: level.try_into().map_err(invalid)?,
        exp: exp.try_into().map_err(invalid)?,
        rank: rank.try_into().map_err(invalid)?,
        ..Career::default()
    })
}

/// The character that asks, as the live world knows it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Actor {
    pub account: i32,
    pub character: u32,
    pub job: i16,
    pub gold: u64,
}

#[derive(Clone)]
pub(super) enum Write {
    Leave { fee: u64, outfits: Arc<[i32]>, goods: Arc<[i32]> },
    Alias(String),
    Trade(super::runs::Trade),
    Promote { level: u8, from: u8, to: u8, fee: u64, bag: Arc<[InventoryChange]> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Paid(super::Gain),
    Stored,
    /// Nothing was changed.
    Refused(JobError),
    /// Live and stored values differ, or the commit was not acknowledged.
    Reload,
}

pub(super) async fn commit(pool: &PgPool, actor: Actor, write: &Write) -> Outcome {
    let result = retry_rolled_back(|| async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let outcome = apply(&mut tx, actor, write).await?;
        if !matches!(outcome, Outcome::Stored | Outcome::Paid(_)) {
            tx.rollback().await?;
            return Ok(outcome);
        }
        let committed = tx.commit().await.map(|()| 1);
        Ok::<_, sqlx::Error>(match WriteOutcome::of(committed, actor.character, "job") {
            WriteOutcome::Stored => outcome,
            WriteOutcome::Rejected => Outcome::Refused(JobError::InvalidOperation),
            WriteOutcome::Uncertain => Outcome::Reload,
        })
    });
    result.await.unwrap_or_else(|error| {
        // Two players can ask for the same alias at the same time.
        if error.as_database_error().is_some_and(|error| error.is_unique_violation()) {
            return Outcome::Refused(JobError::AliasTaken);
        }
        tracing::error!(%error, character = actor.character, "Job change was rolled back");
        Outcome::Refused(JobError::InvalidOperation)
    })
}

/// Only `Stored` may be committed.
async fn apply(tx: &mut Transaction<'_, Postgres>, actor: Actor, write: &Write) -> Result<Outcome, sqlx::Error> {
    // The account row comes first, so that two requests of one account wait.
    let server: Option<i32> = sqlx::query_scalar(
        "SELECT s.server_id FROM user_servers s JOIN characters c ON c.user_id = s.user_id AND c.server_id = s.server_id
         WHERE c.id = $1 AND s.user_id = $2 AND s.job = $3 AND c.deletion_end IS NULL FOR UPDATE OF s",
    )
    .bind(actor.character as i32)
    .bind(actor.account)
    .bind(actor.job)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(server) = server else { return Ok(Outcome::Reload) };
    match write {
        Write::Trade(order) => return order.apply(tx, actor).await,
        Write::Alias(alias) => {
            // Name changes hold the same lock while they check names.
            sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(crate::game::renaming::LOCK).execute(&mut **tx).await?;
            // Nobody may hide behind the name of another character.
            let used: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM characters WHERE server_id = $1 AND lower(charname) = lower($2) AND id <> $3)",
            )
            .bind(server)
            .bind(alias)
            .bind(actor.character as i32)
            .fetch_one(&mut **tx)
            .await?;
            if used {
                return Ok(Outcome::Refused(JobError::AliasTaken));
            }
            let first = sqlx::query(
                "INSERT INTO character_jobs (character_id, server_id, alias) VALUES ($1, $2, $3)
                 ON CONFLICT (character_id) DO NOTHING",
            )
            .bind(actor.character as i32)
            .bind(server)
            .bind(alias)
            .execute(&mut **tx)
            .await?;
            if first.rows_affected() != 1 {
                return Ok(Outcome::Reload);
            }
        },
        Write::Leave { fee, outfits, goods } => {
            let active: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM characters WHERE user_id = $1 AND server_id = $2
                 AND (job_target_trade OR job_consign_count > 0))",
            ).bind(actor.account).bind(server).fetch_one(&mut **tx).await?;
            if active {
                return Ok(Outcome::Refused(JobError::TradeUnfinished));
            }
            let worn: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM character_items i JOIN characters c ON c.id = i.character_id
                 WHERE c.user_id = $1 AND c.server_id = $2 AND i.slot = $3 AND i.item_obj_id = ANY($4))",
            )
            .bind(actor.account)
            .bind(server)
            .bind(i16::from(storage_slot(EquipmentSlot::Special as u8)))
            .bind(&outfits[..])
            .fetch_one(&mut **tx)
            .await?;
            if worn {
                return Ok(Outcome::Refused(JobError::LeaveWithOutfit));
            }
            let equipped: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM character_items i JOIN characters c ON c.id = i.character_id
                 WHERE c.user_id = $1 AND c.server_id = $2 AND i.slot BETWEEN $3 AND $4)",
            )
            .bind(actor.account)
            .bind(server)
            .bind(EquipmentSlot::JobHead as i16)
            .bind(EquipmentSlot::JobRightRing as i16)
            .fetch_one(&mut **tx)
            .await?;
            if equipped {
                return Ok(Outcome::Refused(JobError::LeaveWithEquipment));
            }
            if !goods.is_empty() {
                let loaded: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM character_pet_items i JOIN character_pets p ON p.id = i.pet_id
                     JOIN characters c ON c.id = p.character_id
                     WHERE c.user_id = $1 AND c.server_id = $2 AND i.item_obj_id = ANY($3))",
                )
                .bind(actor.account)
                .bind(server)
                .bind(&goods[..])
                .fetch_one(&mut **tx)
                .await?;
                if loaded {
                    return Ok(Outcome::Refused(JobError::TradeUnfinished));
                }
            }
            if !pay(tx, actor, *fee).await? {
                return Ok(Outcome::Reload);
            }
            sqlx::query(
                "DELETE FROM character_jobs j USING characters c
                 WHERE c.id = j.character_id AND c.user_id = $1 AND c.server_id = $2",
            )
            .bind(actor.account)
            .bind(server)
            .execute(&mut **tx)
            .await?;
            sqlx::query("UPDATE user_servers SET job = 0 WHERE user_id = $1 AND server_id = $2")
                .bind(actor.account)
                .bind(server)
                .execute(&mut **tx)
                .await?;
        },
        Write::Promote { level, from, to, fee, bag } => {
            if !pay(tx, actor, *fee).await? {
                return Ok(Outcome::Reload);
            }
            let promoted = sqlx::query(
                "UPDATE character_jobs SET rank = $1 WHERE character_id = $2 AND level = $3 AND rank = $4",
            )
            .bind(i16::from(*to))
            .bind(actor.character as i32)
            .bind(i16::from(*level))
            .bind(i16::from(*from))
            .execute(&mut **tx)
            .await?;
            if promoted.rows_affected() != 1 {
                return Ok(Outcome::Reload);
            }
            apply_inventory_tx(tx, actor.character, bag, None).await?;
        },
    }
    Ok(Outcome::Stored)
}

/// False if the stored wallet is not the one that the live check has seen.
async fn pay(tx: &mut Transaction<'_, Postgres>, actor: Actor, fee: u64) -> Result<bool, sqlx::Error> {
    let (Some(after), Ok(before)) = (actor.gold.checked_sub(fee), i64::try_from(actor.gold)) else { return Ok(false) };
    let paid = sqlx::query("UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4")
        .bind(after as i64)
        .bind(actor.character as i32)
        .bind(actor.account)
        .bind(before)
        .execute(&mut **tx)
        .await?;
    Ok(paid.rows_affected() == 1)
}
