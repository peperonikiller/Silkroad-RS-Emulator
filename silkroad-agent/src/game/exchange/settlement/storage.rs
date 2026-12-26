//! All-or-nothing storage for a validated, mutually approved trade.
use super::{OfferedItem, Outcome, Plan, Snapshot};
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
pub(in crate::game) struct Stored {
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
    pub(in crate::game) fn id(&self) -> i32 {
        self.id
    }

    fn matches(&self, item: &OfferedItem) -> bool {
        // Older portal grants wrote zero even for consumables. Login has
        // no durability field for those. On gear zero means broken.
        let durability_matches = match item.data {
            silkroad_game_base::ItemTypeData::Consumable { .. } => matches!(self.durability, None | Some(0)),
            _ => self.durability.map(i64::from) == item.data.durability().map(i64::from),
        };
        self.slot == i16::from(item.raw())
            && u32::try_from(self.item_obj_id).ok() == Some(item.reference)
            && u32::try_from(self.amount).ok() == Some(item.data.amount())
            && self.upgrade_level == i16::from(item.data.upgrade_level().unwrap_or(0))
            && durability_matches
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
        // A save of a participant can end at the same moment. That must not cancel the
        // trade. Every attempt checks the live state against the stored one again.
        let mut refusals = 0;
        loop {
            let mut tx = pool.begin().await?;
            let applied = self.apply_locked(&mut tx).await;
            match finish(tx, applied).await {
                Err(CommitError::Database(error)) if refused(&error) && refusals < 2 => refusals += 1,
                result => return result.map(|()| self.after),
            }
        }
    }

    async fn apply_locked(&self, tx: &mut Transaction<'_, Postgres>) -> Result<(), CommitError> {
        serializable(tx).await?;
        let rows = lock(tx, &self.before.each_ref()).await?;
        for (before, after) in self.before.iter().zip(&self.after) {
            set_gold(tx, before, after.gold).await?;
        }
        for movement in &self.transfers {
            let i = movement.sender;
            let row = row_at(&rows[i], movement.from)?;
            move_row(tx, row, &self.before[i], &self.before[1 - i], movement.to).await?;
        }
        Ok(())
    }
}

/// PostgreSQL ended a transaction because of another one and undid all of it.
/// That is certain even when COMMIT reports it, and the same work can be repeated.
pub(in crate::game) fn refused(error: &sqlx::Error) -> bool {
    matches!(error.as_database_error().and_then(|error| error.code()).as_deref(), Some("40001" | "40P01"))
}

/// Undo everything after an error. A lost answer to COMMIT is not a rollback.
pub(in crate::game) async fn finish<T, E: From<CommitError>>(
    tx: Transaction<'_, Postgres>,
    applied: Result<T, E>,
) -> Result<T, E> {
    match applied {
        Ok(value) => {
            tx.commit()
                .await
                .map_err(|error| if refused(&error) { CommitError::Database(error) } else { CommitError::Uncertain(error) })?;
            Ok(value)
        },
        Err(error) => {
            tx.rollback().await.map_err(CommitError::Database)?;
            Err(error)
        },
    }
}

pub(in crate::game) async fn serializable(tx: &mut Transaction<'_, Postgres>) -> Result<(), CommitError> {
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Lock every character and bag and compare them with the live state. The
/// returned rows are in the order of `parties`.
pub(in crate::game) async fn lock(
    tx: &mut Transaction<'_, Postgres>,
    parties: &[&Snapshot],
) -> Result<Vec<Vec<Stored>>, CommitError> {
    let mut order: Vec<_> = (0..parties.len()).collect();
    order.sort_by_key(|&i| parties[i].character);
    // Lock in character ID order even when two requests reverse roles. Foreign
    // keys of others may still point here, see `block_list::insert`.
    let mut shard = None;
    for &i in &order {
        let before = parties[i];
        let (account, server, gold) = sqlx::query_as::<_, (i32, i32, i64)>(
            "SELECT user_id, server_id, gold FROM characters
             WHERE id=$1 AND deletion_end IS NULL FOR NO KEY UPDATE",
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
    let mut rows: Vec<_> = parties.iter().map(|_| Vec::new()).collect();
    for &i in &order {
        let before = parties[i];
        rows[i] = sqlx::query_as::<_, Stored>(
            "SELECT id, slot, item_obj_id, amount, upgrade_level, durability, variance, magic, advanced, sockets
             FROM character_items WHERE character_id=$1 AND slot BETWEEN 17 AND 252 ORDER BY slot FOR UPDATE",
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
    Ok(rows)
}

pub(in crate::game) fn row_at(rows: &[Stored], slot: u8) -> Result<&Stored, CommitError> {
    rows.iter()
        .find(|row| row.slot == i16::from(slot))
        .ok_or(CommitError::Stale)
}

pub(in crate::game) async fn set_gold(
    tx: &mut Transaction<'_, Postgres>,
    before: &Snapshot,
    gold: u64,
) -> Result<(), CommitError> {
    let saved = sqlx::query("UPDATE characters SET gold=$1 WHERE id=$2 AND gold=$3")
        .bind(i64::try_from(gold).map_err(|_| CommitError::Stale)?)
        .bind(before.character)
        .bind(before.gold)
        .execute(&mut **tx)
        .await?;
    exactly_one(saved.rows_affected())
}

/// Move the original row. The unique owner/slot constraint guards
/// against collision and all metadata stays on the same item ID.
pub(in crate::game) async fn move_row(
    tx: &mut Transaction<'_, Postgres>,
    row: &Stored,
    from: &Snapshot,
    to: &Snapshot,
    slot: u8,
) -> Result<(), CommitError> {
    let saved = sqlx::query(
        "UPDATE character_items SET character_id=$1, slot=$2
         WHERE id=$3 AND character_id=$4 AND slot=$5",
    )
    .bind(to.character)
    .bind(i16::from(slot))
    .bind(row.id)
    .bind(from.character)
    .bind(row.slot)
    .execute(&mut **tx)
    .await?;
    exactly_one(saved.rows_affected())
}

/// Leave a part of a stack where it is and hand over the rest as a new row.
pub(in crate::game) async fn split_row(
    tx: &mut Transaction<'_, Postgres>,
    row: &Stored,
    amount: u16,
    to: &Snapshot,
    slot: u8,
) -> Result<(), CommitError> {
    let amount = i16::try_from(amount).map_err(|_| CommitError::Stale)?;
    let saved = sqlx::query("UPDATE character_items SET amount=amount-$1 WHERE id=$2 AND amount=$3 AND amount>$1")
        .bind(amount)
        .bind(row.id)
        .bind(row.amount)
        .execute(&mut **tx)
        .await?;
    exactly_one(saved.rows_affected())?;
    let added = sqlx::query(
        "INSERT INTO character_items
         (character_id, item_obj_id, upgrade_level, slot, variance, amount, durability, magic, advanced, sockets)
         SELECT $1, item_obj_id, upgrade_level, $2, variance, $3, durability, magic, advanced, sockets
         FROM character_items WHERE id=$4",
    )
    .bind(to.character)
    .bind(i16::from(slot))
    .bind(amount)
    .bind(row.id)
    .execute(&mut **tx)
    .await?;
    exactly_one(added.rows_affected())
}

fn exactly_one(rows: u64) -> Result<(), CommitError> {
    if rows == 1 { Ok(()) } else { Err(CommitError::Stale) }
}
