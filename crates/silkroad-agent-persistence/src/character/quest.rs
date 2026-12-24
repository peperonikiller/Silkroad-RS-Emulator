use super::{invalid_value, CharacterOwner, CharacterReadError};
use sqlx::{PgPool, Postgres, Transaction};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i16)]
pub enum QuestState {
    Hunting = 1,
    Ready = 2,
    Completed = 3,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredQuest {
    pub id: u32,
    pub state: QuestState,
    pub reward_pending: bool,
    pub objective_counts: Vec<u16>,
}

#[derive(Clone, Copy, Debug)]
pub enum QuestTransition {
    Accept,
    CreditKill { index: u8, needed: u16, total: u16 },
    AcceptDelivery,
    ClaimGift,
    Collect { index: u8, needed: u16, total: u16 },
    Complete,
    CompletePaid { balance: u64, price: u64 },
    CompleteReward { balance: u64, gold: u64 },
    Abandon,
}

#[derive(Debug)]
pub enum QuestWriteResult {
    Saved(StoredQuest),
    Abandoned,
    Rejected,
    /// The connection was lost at COMMIT, so the change may be stored or not.
    /// Only a reload can tell.
    Uncertain,
}

#[derive(Clone, Copy, Debug)]
pub struct QuestInventorySlot {
    pub slot: u8,
    pub before: Option<(u32, u16)>,
    pub after: Option<(u32, u16)>,
}

type QuestRow = (i32, i16, bool, Vec<i16>);

/// The skill points of a saved snapshot.
#[derive(Clone, Debug)]
pub enum SavedPoints {
    Known(u32),
    /// Another transaction was changing the stored points. Its result may be
    /// unknown, but it is over when this save runs. These points came on top.
    /// `stored` is shared by all saves and retries of one hold. It keeps the
    /// first balance that was read, so that none of them can add twice.
    Gained { amount: u32, stored: Arc<OnceLock<i32>> },
}

impl SavedPoints {
    /// The balance to write, unless it does not fit. `read` is the stored one.
    fn balance(&self, read: i32) -> Result<i32, u32> {
        match self {
            Self::Known(points) => i32::try_from(*points).map_err(|_| *points),
            Self::Gained { amount, stored } => {
                let amount = i32::try_from(*amount).unwrap_or(i32::MAX);
                Ok(stored.get_or_init(|| read).saturating_add(amount))
            },
        }
    }
}

#[test]
fn gained_points_are_added_once_whatever_is_repeated() {
    let stored = Arc::new(OnceLock::new());
    let save = |amount| SavedPoints::Gained { amount, stored: stored.clone() };
    // The transaction left 40 points. The first save rolls back or loses its
    // acknowledgement, so the next attempt reads the old or the new balance.
    let first = save(30);
    assert_eq!([40, 40, 70].map(|read| first.balance(read)), [Ok(70); 3]);
    // A later snapshot contains the same points and more.
    assert_eq!(save(35).balance(70), Ok(75));
    assert_eq!(save(u32::MAX).balance(75), Ok(i32::MAX));
    assert_eq!(SavedPoints::Known(5).balance(70), Ok(5));
    assert_eq!(SavedPoints::Known(u32::MAX).balance(70), Err(u32::MAX));
}

#[derive(Clone, Debug)]
pub struct SavedProgression {
    pub level: u8,
    pub max_level: u8,
    pub exp: u64,
    pub sp_exp: u64,
    pub sp: SavedPoints,
    /// Level-ups award stat points. They are stored with the level and the
    /// settled rewards so that a crash cannot keep one without the other.
    pub stats: Option<SavedStats>,
    pub settled_quests: Vec<u32>,
    pub academy_xp_applied: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct SavedStats {
    pub strength: u16,
    pub intelligence: u16,
    pub points: u16,
}

pub(super) async fn load(
    transaction: &mut Transaction<'_, Postgres>,
    character_id: i32,
) -> Result<Vec<StoredQuest>, CharacterReadError> {
    let rows: Vec<QuestRow> = sqlx::query_as(
        "SELECT quest_id, state, reward_pending, objective_counts FROM character_quests
         WHERE character_id = $1 ORDER BY quest_id",
    )
    .bind(character_id)
    .fetch_all(&mut **transaction)
    .await?;
    rows.into_iter().map(|row| decode(character_id, row)).collect()
}

pub(super) async fn transition(
    pool: &PgPool,
    owner: CharacterOwner,
    character: u32,
    quest: u32,
    action: QuestTransition,
    inventory: Vec<QuestInventorySlot>,
) -> Result<QuestWriteResult, CharacterReadError> {
    let character_id = character as i32;
    let mut tx = pool.begin().await?;
    let owned: Option<i32> = sqlx::query_scalar(
        "SELECT id FROM characters
         WHERE id = $1 AND user_id = $2 AND server_id = $3 AND deletion_end IS NULL FOR UPDATE",
    )
    .bind(character_id)
    .bind(owner.user_id)
    .bind(i32::from(owner.server_id))
    .fetch_optional(&mut *tx)
    .await?;
    if owned.is_none() {
        return Ok(QuestWriteResult::Rejected);
    }

    match action {
        QuestTransition::Accept | QuestTransition::AcceptDelivery => {
            let delivery = matches!(action, QuestTransition::AcceptDelivery);
            let inserted = sqlx::query(
                "INSERT INTO character_quests (character_id, quest_id, state) VALUES ($1, $2, $3)
                 ON CONFLICT (character_id, quest_id) DO NOTHING",
            )
            .bind(character_id)
            .bind(quest as i32)
            .bind(if delivery { QuestState::Ready } else { QuestState::Hunting } as i16)
            .execute(&mut *tx)
            .await?;
            if inserted.rows_affected() != 1 || !apply_inventory(&mut tx, character_id, &inventory).await? {
                return Ok(QuestWriteResult::Rejected);
            }
        },
        QuestTransition::ClaimGift => {
            // Supplier gear and the one-time claim are inseparable, even on
            // disconnect or if the last free bag slot changed while saving.
            if !(1052..=1115).contains(&quest)
                || !(1..=6).contains(&inventory.len())
                || inventory.iter().any(|slot| slot.before.is_some() || !matches!(slot.after, Some((_, 1))))
            {
                return Ok(QuestWriteResult::Rejected);
            }
            let inserted = sqlx::query(
                "INSERT INTO character_quests (character_id, quest_id, state, reward_pending)
                 VALUES ($1, $2, 3, false) ON CONFLICT (character_id, quest_id) DO NOTHING",
            )
            .bind(character_id)
            .bind(quest as i32)
            .execute(&mut *tx)
            .await?;
            if inserted.rows_affected() != 1 || !apply_inventory(&mut tx, character_id, &inventory).await? {
                return Ok(QuestWriteResult::Rejected);
            }
        },
        QuestTransition::Complete | QuestTransition::CompletePaid { .. } | QuestTransition::CompleteReward { .. } => {
            let updated = sqlx::query(
                "UPDATE character_quests SET state = 3, reward_pending = true
                 WHERE character_id = $1 AND quest_id = $2 AND state = 2",
            )
            .bind(character_id)
            .bind(quest as i32)
            .execute(&mut *tx)
            .await?;
            if updated.rows_affected() != 1 || !apply_inventory(&mut tx, character_id, &inventory).await? {
                return Ok(QuestWriteResult::Rejected);
            }
            if let Some(updated) = settled_balance(action) {
                let Some(remaining) = updated else {
                    return Ok(QuestWriteResult::Rejected);
                };
                sqlx::query("UPDATE characters SET gold = $2 WHERE id = $1")
                    .bind(character_id)
                    .bind(remaining)
                    .execute(&mut *tx)
                    .await?;
            }
        },
        QuestTransition::Collect { index, needed, total } => {
            let Some(mut row) = load_one(&mut tx, character_id, quest).await? else {
                return Ok(QuestWriteResult::Rejected);
            };
            if row.state != QuestState::Hunting || !credit(&mut row, index, needed, total)
                || inventory.is_empty() || !apply_inventory(&mut tx, character_id, &inventory).await?
            {
                return Ok(QuestWriteResult::Rejected);
            }
            update_counts(&mut tx, character_id, quest, &row).await?;
            return Ok(committed(tx, QuestWriteResult::Saved(row)).await);
        },
        QuestTransition::CreditKill { index, needed, total } => {
            let Some(mut row) = load_one(&mut tx, character_id, quest).await? else {
                return Ok(QuestWriteResult::Rejected);
            };
            if row.state == QuestState::Hunting && credit(&mut row, index, needed, total) {
                update_counts(&mut tx, character_id, quest, &row).await?;
            }
            return Ok(committed(tx, QuestWriteResult::Saved(row)).await);
        },
        QuestTransition::Abandon => {
            let deleted = sqlx::query(
                "DELETE FROM character_quests WHERE character_id = $1 AND quest_id = $2 AND state IN (1, 2)",
            )
            .bind(character_id)
            .bind(quest as i32)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1;
            if !deleted || !apply_inventory(&mut tx, character_id, &inventory).await? {
                return Ok(QuestWriteResult::Rejected);
            }
            return Ok(committed(tx, QuestWriteResult::Abandoned).await);
        },
    }
    let row = load_one(&mut tx, character_id, quest).await?;
    Ok(committed(tx, row.map_or(QuestWriteResult::Rejected, QuestWriteResult::Saved)).await)
}

/// The wallet after a turn-in that moves gold. `Some(None)` means that it
/// cannot be paid or does not fit the bigint column.
fn settled_balance(action: QuestTransition) -> Option<Option<i64>> {
    let updated = match action {
        QuestTransition::CompletePaid { balance, price } => balance.checked_sub(price),
        QuestTransition::CompleteReward { balance, gold } => balance.checked_add(gold),
        _ => return None,
    };
    Some(updated.and_then(|value| i64::try_from(value).ok()))
}

#[test]
fn quest_gold_uses_the_whole_range_of_the_stored_wallet() {
    let reward = |balance, gold| settled_balance(QuestTransition::CompleteReward { balance, gold });
    let paid = |balance, price| settled_balance(QuestTransition::CompletePaid { balance, price });
    assert_eq!(reward(i32::MAX as u64, 2340), Some(Some(2_147_485_987)));
    assert_eq!(paid(5_000_000_000, 10_000), Some(Some(4_999_990_000)));
    assert_eq!(reward(i64::MAX as u64 - 1, 1), Some(Some(i64::MAX)));
    assert_eq!(reward(i64::MAX as u64, 1), Some(None));
    assert_eq!(reward(u64::MAX, 1), Some(None));
    assert_eq!(paid(9_999, 10_000), Some(None));
    assert_eq!(settled_balance(QuestTransition::Complete), None);
}

/// Everything before COMMIT rolls back on an error. COMMIT itself may not.
async fn committed(tx: Transaction<'_, Postgres>, result: QuestWriteResult) -> QuestWriteResult {
    match tx.commit().await {
        Ok(()) => result,
        Err(_) => QuestWriteResult::Uncertain,
    }
}

async fn update_counts(
    tx: &mut Transaction<'_, Postgres>,
    character_id: i32,
    quest: u32,
    row: &StoredQuest,
) -> Result<(), sqlx::Error> {
    let counts: Vec<i16> = row.objective_counts.iter().map(|&count| count as i16).collect();
    sqlx::query(
        "UPDATE character_quests SET objective_counts = $3, state = $4
         WHERE character_id = $1 AND quest_id = $2",
    )
    .bind(character_id)
    .bind(quest as i32)
    .bind(counts)
    .bind(row.state as i16)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn apply_inventory(
    tx: &mut Transaction<'_, Postgres>,
    character_id: i32,
    changes: &[QuestInventorySlot],
) -> Result<bool, sqlx::Error> {
    for change in changes {
        let slot = i16::from(crate::storage_slot(change.slot));
        let previous: Option<(i32, i16)> = sqlx::query_as(
            "SELECT item_obj_id, amount FROM character_items WHERE character_id = $1 AND slot = $2 FOR UPDATE",
        )
        .bind(character_id).bind(slot).fetch_optional(&mut **tx).await?;
        if previous != change.before.map(|(id, amount)| (id as i32, amount as i16)) {
            return Ok(false);
        }

        if let Some((id, amount)) = change.after {
            sqlx::query(
                "INSERT INTO character_items (character_id, slot, item_obj_id, amount, upgrade_level)
                 VALUES ($1, $2, $3, $4, 0) ON CONFLICT (character_id, slot)
                 DO UPDATE SET item_obj_id = EXCLUDED.item_obj_id, amount = EXCLUDED.amount,
                               upgrade_level = 0, variance = NULL",
            )
            .bind(character_id).bind(slot).bind(id as i32).bind(amount as i16)
            .execute(&mut **tx).await?;
        } else {
            sqlx::query("DELETE FROM character_items WHERE character_id = $1 AND slot = $2")
                .bind(character_id).bind(slot).execute(&mut **tx).await?;
        }
    }
    Ok(true)
}

fn credit(row: &mut StoredQuest, index: u8, needed: u16, total: u16) -> bool {
    let index = usize::from(index);
    if index >= row.objective_counts.len() {
        row.objective_counts.resize(index + 1, 0);
    }
    let count = &mut row.objective_counts[index];
    if *count >= needed {
        return false;
    }
    *count += 1;
    if row.objective_counts.iter().map(|&count| u32::from(count)).sum::<u32>() >= u32::from(total) {
        row.state = QuestState::Ready;
    }
    true
}

async fn load_one(
    tx: &mut Transaction<'_, Postgres>,
    character_id: i32,
    quest: u32,
) -> Result<Option<StoredQuest>, CharacterReadError> {
    let row: Option<QuestRow> = sqlx::query_as(
        "SELECT quest_id, state, reward_pending, objective_counts FROM character_quests
         WHERE character_id = $1 AND quest_id = $2",
    )
    .bind(character_id)
    .bind(quest as i32)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| decode(character_id, row)).transpose()
}

pub(super) async fn save_progression(
    pool: &PgPool,
    character: u32,
    progress: SavedProgression,
) -> Result<(), CharacterReadError> {
    let character_id = character as i32;
    let mut tx = pool.begin().await?;
    // The lock also waits for a commit whose acknowledgement was lost.
    let stored: Option<i32> = sqlx::query_scalar("SELECT sp FROM characters WHERE id = $1 FOR UPDATE")
        .bind(character_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
    let points = progress.sp.balance(stored.unwrap_or(0)).map_err(|sp| invalid_value(character_id, "sp", sp))?;
    sqlx::query("UPDATE characters SET level = $2, max_level = $3, exp = $4, sp_exp = $5, sp = $6 WHERE id = $1")
        .bind(character_id)
        .bind(i16::from(progress.level))
        .bind(i16::from(progress.max_level))
        .bind(i64::try_from(progress.exp).map_err(|_| invalid_value(character_id, "exp", progress.exp))?)
        .bind(i32::try_from(progress.sp_exp).map_err(|_| invalid_value(character_id, "sp_exp", progress.sp_exp))?)
        .bind(points)
        .execute(&mut *tx)
        .await?;
    if let Some(stats) = progress.stats {
        sqlx::query("UPDATE characters SET strength = $2, intelligence = $3, stat_points = $4 WHERE id = $1")
            .bind(character_id)
            .bind(stats.strength as i16)
            .bind(stats.intelligence as i16)
            .bind(stats.points as i16)
            .execute(&mut *tx)
            .await?;
    }
    if progress.academy_xp_applied {
        sqlx::query("UPDATE local_academy_graduation SET pending_xp=0 WHERE apprentice=$1 AND pending_xp>0")
            .bind(character_id)
            .execute(&mut *tx)
            .await?;
    }
    if !progress.settled_quests.is_empty() {
        let ids: Vec<i32> = progress.settled_quests.into_iter().map(|id| id as i32).collect();
        sqlx::query(
            "UPDATE character_quests SET reward_pending = false
             WHERE character_id = $1 AND quest_id = ANY($2) AND reward_pending",
        )
        .bind(character_id)
        .bind(ids)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

fn decode(character_id: i32, (id, state, reward_pending, counts): QuestRow) -> Result<StoredQuest, CharacterReadError> {
    let state = match state {
        1 => QuestState::Hunting,
        2 => QuestState::Ready,
        3 => QuestState::Completed,
        _ => return Err(invalid_value(character_id, "quest state", state)),
    };
    Ok(StoredQuest {
        id: id as u32,
        state,
        reward_pending,
        objective_counts: counts.into_iter().map(|count| count as u16).collect(),
    })
}
