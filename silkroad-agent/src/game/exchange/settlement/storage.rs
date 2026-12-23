//! All-or-nothing storage for a validated, mutually approved trade.
use super::{OfferedItem, Outcome, Plan};
use crate::persistence::{PairedWrite, ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use sqlx::{PgPool, Postgres, Transaction};

#[derive(Debug, thiserror::Error)]
pub(crate) enum CommitError {
    #[error("trade no longer matches the stored characters, balances or bags")]
    Stale,
    #[error("could not save trade")]
    Database(#[from] sqlx::Error),
    #[error("trade commit was not acknowledged, reload both players before resuming")]
    Uncertain(#[source] sqlx::Error),
}

#[derive(sqlx::FromRow)]
struct Stored {
    id: i32,
    slot: i16,
    item_obj_id: i32,
    amount: i16,
    upgrade_level: i16,
    durability: Option<i32>,
    magic: Vec<i64>,
    advanced: i16,
    sockets: Vec<i64>,
    variance: Option<i64>,
}

impl Stored {
    fn matches(&self, item: &OfferedItem) -> bool {
        self.slot == i16::from(item.raw())
            && u32::try_from(self.item_obj_id).ok() == Some(item.reference)
            && u32::try_from(self.amount).ok() == Some(item.data.amount())
            && self.upgrade_level == i16::from(item.data.upgrade_level().unwrap_or(0))
            && self.durability.map(i64::from) == item.data.durability().map(i64::from)
            && self.advanced == i16::from(item.advanced)
            && self.sockets == item.sockets
            && self.magic.iter().copied().eq(item.magic.into_iter().take_while(|&v| v != 0).map(|v| v as i64))
            && self.variance.map(|n| n as u64) == item.variance
    }
}

impl Plan {
    pub(crate) fn enqueue(
        self,
        pool: &PgPool,
        tasks: &TaskCreator,
        writes: &mut ProgressionWrites,
        vitals: &mut VitalWrites,
    ) -> Option<PairedWrite<Result<[Outcome; 2], CommitError>>> {
        let accounts = self.before.each_ref().map(|party| party.account);
        let characters = self.before.each_ref().map(|party| party.character as u32);
        let pool = pool.clone();
        writes.enqueue_pair(
            vitals,
            tasks,
            accounts,
            characters,
            async move { self.commit(&pool).await },
        )
    }

    /// The caller must first drain older writes for *both* participants and
    /// prevent new snapshots or actions until the result is applied. Returning
    /// the new state before COMMIT would allow a second writer to duplicate it.
    pub(crate) async fn commit(self, pool: &PgPool) -> Result<[Outcome; 2], CommitError> {
        let mut tx = pool.begin().await?;
        if let Err(error) = self.apply_locked(&mut tx).await {
            tx.rollback().await?;
            return Err(error);
        }
        tx.commit().await.map_err(CommitError::Uncertain)?;
        Ok(self.after)
    }

    async fn apply_locked(&self, tx: &mut Transaction<'_, Postgres>) -> Result<(), CommitError> {
        sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
            .execute(&mut **tx)
            .await?;
        let mut order = [0usize, 1];
        order.sort_by_key(|&i| self.before[i].character);
        // Lock in character ID order even when two requests reverse roles.
        let mut shard = None;
        for i in order {
            let before = &self.before[i];
            let (account, server, gold) = sqlx::query_as::<_, (i32, i32, i64)>(
                "SELECT user_id, server_id, gold FROM characters
                 WHERE id=$1 AND deletion_end IS NULL FOR UPDATE",
            )
            .bind(before.character)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or(CommitError::Stale)?;
            if account != before.account || gold != before.gold || *shard.get_or_insert(server) != server {
                return Err(CommitError::Stale);
            }
        }

        // The destination is implicit in the client's empty-cell walk. A
        // change to an unrelated slot can therefore invalidate placement.
        let mut rows = [Vec::new(), Vec::new()];
        for i in order {
            let before = &self.before[i];
            rows[i] = sqlx::query_as::<_, Stored>(
                "SELECT id, slot, item_obj_id, amount, upgrade_level, durability, variance, magic, advanced, sockets
                 FROM character_items WHERE character_id=$1 AND slot >= 17 ORDER BY slot FOR UPDATE",
            )
            .bind(before.character)
            .fetch_all(&mut **tx)
            .await?;
            if rows[i].len() != before.bag.len()
                || !rows[i]
                    .iter()
                    .zip(&before.bag)
                    .all(|(actual, expected)| actual.matches(expected))
            {
                return Err(CommitError::Stale);
            }
        }

        for i in order {
            let before = &self.before[i];
            let saved = sqlx::query("UPDATE characters SET gold=$1 WHERE id=$2 AND gold=$3")
                .bind(i64::try_from(self.after[i].gold).map_err(|_| CommitError::Stale)?)
                .bind(before.character)
                .bind(before.gold)
                .execute(&mut **tx)
                .await?;
            if saved.rows_affected() != 1 {
                return Err(CommitError::Stale);
            }
        }

        for movement in &self.transfers {
            let i = movement.sender;
            let row = rows[i]
                .iter()
                .find(|row| row.slot == i16::from(movement.from))
                .ok_or(CommitError::Stale)?;
            // Move the original row. The unique owner/slot constraint guards
            // against collision and all metadata stays on the same item ID.
            let saved = sqlx::query(
                "UPDATE character_items SET character_id=$1, slot=$2
                 WHERE id=$3 AND character_id=$4 AND slot=$5",
            )
            .bind(self.before[1 - i].character)
            .bind(i16::from(movement.to))
            .bind(row.id)
            .bind(self.before[i].character)
            .bind(row.slot)
            .execute(&mut **tx)
            .await?;
            if saved.rows_affected() != 1 {
                return Err(CommitError::Stale);
            }
        }
        Ok(())
    }
}
