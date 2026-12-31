use super::{invalid_value, CharacterOwner, CharacterReadError};
use chrono::{Days, NaiveDate, NaiveDateTime, NaiveTime};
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
    /// How often the quest was finished. The row of a quest that is done again
    /// keeps the number, so quests that need this one stay open.
    pub completions: u32,
    /// UTC day of the last completion, counted from 1970-01-01.
    pub completed_day: Option<i32>,
    /// The job quest was taken in the client's Safe Mode.
    pub safe_mode: bool,
    /// When the time of the quest is over, in seconds since 1970. It runs on while the player is away.
    pub due_at: Option<i64>,
    /// UTC day of the last new tools from the giver.
    pub supplied_day: Option<i32>,
}

impl StoredQuest {
    pub fn new(id: u32, state: QuestState) -> Self {
        Self {
            id,
            state,
            reward_pending: false,
            objective_counts: vec![],
            completions: u32::from(state == QuestState::Completed),
            completed_day: None,
            safe_mode: false,
            due_at: None,
            supplied_day: None,
        }
    }

    pub fn overdue(&self) -> bool {
        self.active() && self.due_at.is_some_and(|due| due <= quest_now())
    }

    pub fn active(&self) -> bool {
        self.state != QuestState::Completed
    }
}

/// How often a quest can be finished.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuestLimit {
    #[default]
    Once,
    Times(u16),
    Unlimited,
    /// Once per UTC day.
    Daily,
}

impl QuestLimit {
    /// Whether a quest in this state can be taken. `row` is None before the first time.
    pub fn open(self, row: Option<&StoredQuest>, today: i32) -> bool {
        let Some(row) = row else { return true };
        !row.active()
            && match self {
                Self::Once => false,
                Self::Times(limit) => row.completions < u32::from(limit),
                Self::Unlimited => true,
                Self::Daily => row.completed_day.is_none_or(|day| day < today),
            }
    }
}

/// Days since 1970-01-01, UTC. The attendance calendar uses the same day.
pub fn quest_day() -> i32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (now.as_secs() / 86_400) as i32
}

/// Seconds since 1970.
pub fn quest_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

/// Job level and experience before and after a turn-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuestJobGain {
    pub before: (u8, u64),
    pub after: (u8, u64),
}

/// What a turn-in adds for a union of jobs in the Egypt temple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplePoints {
    pub shrine_group: u8,
    pub union: u8,
    pub amount: u32,
}

/// The rules of a quest that the database has to enforce.
#[derive(Clone, Debug, Default)]
pub struct QuestTerms {
    pub limit: QuestLimit,
    /// Quests that count as the same daily quest. Only one of them can be taken a day.
    pub same_day: &'static [u32],
    pub safe_mode: bool,
    /// The turn-in pays no EXP or skill points, so nothing is left to settle.
    pub settled: bool,
    pub job: Option<QuestJobGain>,
    /// The berserk level that the turn-in gives, or 0. A higher one is kept.
    pub berserk_level: u8,
    pub temple: Option<TemplePoints>,
    /// When the time of a quest that is taken now is over.
    pub due_at: Option<i64>,
    /// The counts decide the reward. They have to stay until the last one is settled.
    pub settle_first: bool,
    /// The day that counts for a quest with fixed hours, instead of the UTC day. Such a quest
    /// cannot be finished after its time.
    pub day: Option<i32>,
    /// The turn-in counts once a day for all characters of the account together.
    pub per_account: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestTransition {
    Accept,
    CreditKill { index: u8, needed: u16, total: u16 },
    AcceptDelivery,
    ClaimGift,
    Collect { index: u8, needed: u16, total: u16 },
    /// Fulfils the objectives of this bit mask at once. Each of them needs one.
    Visit { done: u8, total: u16 },
    /// Moves items during the hunt, without progress.
    Exchange,
    /// The same for new tools from the giver, once per UTC day.
    Supply,
    /// What the player had to bring is gone. The hunt starts again.
    Lose,
    /// Staff can restart the counters of an active hunt, never its reward history.
    ResetHunt,
    /// The time that the player had to wait is over. Fulfils the quest.
    Waited { index: u8 },
    /// The time limit is over. Ends the quest like `Abandon`.
    Expire,
    Complete,
    /// Turns in what has been collected so far.
    CompletePart,
    CompletePaid { balance: u64, price: u64 },
    CompleteReward { balance: u64, gold: u64 },
    Abandon,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestWriteResult {
    Saved(StoredQuest),
    /// The row that is left if the quest had been finished before.
    Abandoned(Option<StoredQuest>),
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

type QuestRow = (i32, i16, bool, Vec<i16>, i32, Option<i32>, bool, Option<i64>, Option<i32>);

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
    /// Quest and number of the completion whose EXP and skill points are included.
    pub settled_quests: Vec<(u32, u32)>,
    pub academy_xp_applied: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        "SELECT quest_id, state, reward_pending, objective_counts, completions, completed_day, safe_mode,
                due_at, supplied_day
         FROM character_quests WHERE character_id = $1 ORDER BY quest_id",
    )
    .bind(character_id)
    .fetch_all(&mut **transaction)
    .await?;
    rows.into_iter().map(|row| decode(character_id, row)).collect()
}

/// The name under which `account_event_claims` counts a quest of the whole account.
const ACCOUNT_QUEST: &str = "quest-";

/// Quests that count for the account, each with the day of its last turn-in.
pub(super) async fn load_account(
    transaction: &mut Transaction<'_, Postgres>,
    account: i32,
) -> Result<Vec<(u32, i32)>, CharacterReadError> {
    let rows: Vec<(String, NaiveDateTime)> =
        sqlx::query_as("SELECT event, period FROM account_event_claims WHERE user_id = $1 AND starts_with(event, $2)")
            .bind(account)
            .bind(ACCOUNT_QUEST)
            .fetch_all(&mut **transaction)
            .await?;
    let day = |period: NaiveDateTime| period.date().signed_duration_since(NaiveDate::default()).num_days() as i32;
    Ok(rows
        .into_iter()
        .filter_map(|(event, period)| Some((event.strip_prefix(ACCOUNT_QUEST)?.parse().ok()?, day(period))))
        .collect())
}

/// False if the account had this quest on that day or a later one. Two characters that finish at
/// the same moment wait for each other at this row.
async fn count_for_account(
    tx: &mut Transaction<'_, Postgres>, account: i32, quest: u32, day: i32,
) -> Result<bool, sqlx::Error> {
    let period = (NaiveDate::default() + Days::new(day.max(0) as u64)).and_time(NaiveTime::MIN);
    let counted = sqlx::query(
        "INSERT INTO account_event_claims AS stored (user_id, event, period, uses) VALUES ($1, $2, $3, 1)
         ON CONFLICT (user_id, event) DO UPDATE SET period = EXCLUDED.period, uses = 1
         WHERE stored.period < EXCLUDED.period",
    )
    .bind(account)
    .bind(format!("{ACCOUNT_QUEST}{quest}"))
    .bind(period)
    .execute(&mut **tx)
    .await?;
    Ok(counted.rows_affected() == 1)
}

pub(super) async fn transition(
    pool: &PgPool,
    owner: CharacterOwner,
    character: u32,
    quest: u32,
    action: QuestTransition,
    inventory: Vec<QuestInventorySlot>,
    terms: QuestTerms,
) -> Result<QuestWriteResult, CharacterReadError> {
    let character_id = character as i32;
    let today = quest_day();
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

    if matches!(action, QuestTransition::Accept | QuestTransition::AcceptDelivery) && !terms.same_day.is_empty() {
        let others: Vec<i32> = terms.same_day.iter().map(|&id| id as i32).filter(|&id| id != quest as i32).collect();
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM character_quests
             WHERE character_id = $1 AND quest_id = ANY($2) AND (state <> 3 OR completed_day >= $3))",
        )
        .bind(character_id)
        .bind(others)
        .bind(today)
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Ok(QuestWriteResult::Rejected);
        }
    }
    let row = load_one(&mut tx, character_id, quest).await?;
    let result = match advance(quest, row.as_ref(), action, &terms, today, &inventory) {
        Next::Rejected => return Ok(QuestWriteResult::Rejected),
        // A kill after the last one that counts. The client is already up to date.
        Next::Unchanged => return Ok(row.map_or(QuestWriteResult::Rejected, QuestWriteResult::Saved)),
        Next::Removed => {
            sqlx::query("DELETE FROM character_quests WHERE character_id = $1 AND quest_id = $2")
                .bind(character_id)
                .bind(quest as i32)
                .execute(&mut *tx)
                .await?;
            QuestWriteResult::Abandoned(None)
        },
        Next::Stored(next) => {
            store(&mut tx, character_id, &next).await?;
            if matches!(action, QuestTransition::Abandon | QuestTransition::Expire) {
                QuestWriteResult::Abandoned(Some(next))
            } else {
                QuestWriteResult::Saved(next)
            }
        },
    };
    if !apply_inventory(&mut tx, character_id, &inventory).await? {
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
    let finished = matches!(&result, QuestWriteResult::Saved(row) if row.state == QuestState::Completed);
    if terms.per_account && finished
        && !count_for_account(&mut tx, owner.user_id, quest, terms.day.unwrap_or(today)).await?
    {
        return Ok(QuestWriteResult::Rejected);
    }
    if terms.berserk_level > 0 && finished {
        sqlx::query("UPDATE characters SET berserk_level = GREATEST(berserk_level, $2) WHERE id = $1")
            .bind(character_id)
            .bind(i16::from(terms.berserk_level))
            .execute(&mut *tx)
            .await?;
    }
    if let Some(points) = terms.temple.filter(|_| finished) {
        sqlx::query(
            "INSERT INTO local_temple_points (server_id, shrine_group, union_id, points) VALUES ($1, $2, $3, $4)
             ON CONFLICT (server_id, shrine_group, union_id)
             DO UPDATE SET points = local_temple_points.points + EXCLUDED.points",
        )
        .bind(i32::from(owner.server_id))
        .bind(i16::from(points.shrine_group))
        .bind(i16::from(points.union))
        .bind(i64::from(points.amount))
        .execute(&mut *tx)
        .await?;
    }
    if let Some(QuestJobGain { before, after }) = terms.job {
        let grown = sqlx::query(
            "UPDATE character_jobs SET level = $1, exp = $2 WHERE character_id = $3 AND level = $4 AND exp = $5",
        )
        .bind(i16::from(after.0))
        .bind(after.1 as i64)
        .bind(character_id)
        .bind(i16::from(before.0))
        .bind(before.1 as i64)
        .execute(&mut *tx)
        .await?;
        if grown.rows_affected() != 1 {
            return Ok(QuestWriteResult::Rejected);
        }
    }
    Ok(committed(tx, result).await)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Stored(StoredQuest),
    Removed,
    Unchanged,
    Rejected,
}

/// What a request makes of the stored row. This alone decides; the caller only
/// writes the result, in one transaction with the items, the gold and the job.
pub fn advance(
    id: u32, row: Option<&StoredQuest>, action: QuestTransition, terms: &QuestTerms, today: i32,
    inventory: &[QuestInventorySlot],
) -> Next {
    use QuestTransition as T;
    let late = terms.day.is_some() && row.is_some_and(StoredQuest::overdue);
    let today = terms.day.unwrap_or(today);
    match action {
        T::Complete if late => Next::Rejected,
        T::Accept | T::AcceptDelivery => {
            if !terms.limit.open(row, today) || terms.settle_first && row.is_some_and(|row| row.reward_pending) {
                return Next::Rejected;
            }
            let state = if matches!(action, T::Accept) { QuestState::Hunting } else { QuestState::Ready };
            // A reward that is still to be settled stays noted.
            let kept = row.cloned().unwrap_or_else(|| StoredQuest::new(id, state));
            Next::Stored(StoredQuest {
                state, objective_counts: vec![], safe_mode: terms.safe_mode, due_at: terms.due_at, supplied_day: None, ..kept
            })
        },
        T::ClaimGift => {
            // Supplier gear and the one-time claim are inseparable, even on
            // disconnect or if the last free bag slot changed while saving.
            if row.is_some()
                || !(1052..=1115).contains(&id)
                || !(1..=6).contains(&inventory.len())
                || inventory.iter().any(|slot| slot.before.is_some() || !matches!(slot.after, Some((_, 1))))
            {
                return Next::Rejected;
            }
            Next::Stored(StoredQuest { completed_day: Some(today), ..StoredQuest::new(id, QuestState::Completed) })
        },
        T::Complete | T::CompletePart | T::CompletePaid { .. } | T::CompleteReward { .. } => {
            let wanted = if matches!(action, T::CompletePart) { QuestState::Hunting } else { QuestState::Ready };
            // Two rewards of one quest cannot wait at the same time.
            let Some(row) = row.filter(|row| row.state == wanted && !row.reward_pending) else {
                return Next::Rejected;
            };
            if wanted == QuestState::Hunting && row.objective_counts.iter().all(|&count| count == 0) {
                return Next::Rejected;
            }
            Next::Stored(StoredQuest {
                state: QuestState::Completed,
                reward_pending: !terms.settled,
                completions: row.completions.saturating_add(1),
                completed_day: Some(today),
                safe_mode: false,
                due_at: None,
                ..row.clone()
            })
        },
        T::Supply => match row.filter(|row| row.state == QuestState::Hunting && !inventory.is_empty()) {
            Some(row) if row.supplied_day.is_none_or(|day| day < today) => {
                Next::Stored(StoredQuest { supplied_day: Some(today), ..row.clone() })
            },
            _ => Next::Rejected,
        },
        T::ResetHunt => match row.filter(|row| {
            row.active() && !row.reward_pending && row.due_at.is_none() && inventory.is_empty()
        }) {
            Some(row) => Next::Stored(StoredQuest { state: QuestState::Hunting, objective_counts: vec![], ..row.clone() }),
            None => Next::Rejected,
        },
        T::Lose => match row.filter(|row| row.state == QuestState::Ready) {
            Some(row) => Next::Stored(StoredQuest { state: QuestState::Hunting, objective_counts: vec![], ..row.clone() }),
            None => Next::Rejected,
        },
        T::Waited { index } => {
            let Some(mut row) = row.filter(|row| row.state == QuestState::Hunting && row.overdue()).cloned() else {
                return Next::Rejected;
            };
            if credit(&mut row, index, 1, 1) { Next::Stored(row) } else { Next::Rejected }
        },
        T::Collect { index, needed, total } => {
            let Some(mut row) = row.filter(|row| row.state == QuestState::Hunting && !inventory.is_empty()).cloned() else {
                return Next::Rejected;
            };
            if credit(&mut row, index, needed, total) { Next::Stored(row) } else { Next::Rejected }
        },
        T::Visit { done, total } => {
            let Some(mut row) = row.filter(|row| row.state == QuestState::Hunting && done != 0).cloned() else {
                return Next::Rejected;
            };
            let every = (0..8).filter(|index| done & (1 << index) != 0).all(|index| credit(&mut row, index, 1, total));
            if every { Next::Stored(row) } else { Next::Rejected }
        },
        T::Exchange => match row.filter(|row| row.state == QuestState::Hunting && !inventory.is_empty()) {
            Some(row) => Next::Stored(row.clone()),
            None => Next::Rejected,
        },
        T::CreditKill { index, needed, total } => {
            let Some(mut row) = row.cloned() else { return Next::Rejected };
            if row.state == QuestState::Hunting && credit(&mut row, index, needed, total) {
                Next::Stored(row)
            } else {
                Next::Unchanged
            }
        },
        T::Expire if !row.is_some_and(StoredQuest::overdue) => Next::Rejected,
        T::Abandon | T::Expire => match row.filter(|row| row.active()) {
            None => Next::Rejected,
            Some(row) if row.completions == 0 => Next::Removed,
            Some(row) => Next::Stored(StoredQuest {
                state: QuestState::Completed,
                objective_counts: vec![],
                safe_mode: false,
                due_at: None,
                ..row.clone()
            }),
        },
    }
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

/// Every quest transaction holds the character row, so nothing changes in between.
async fn store(tx: &mut Transaction<'_, Postgres>, character_id: i32, row: &StoredQuest) -> Result<(), sqlx::Error> {
    let counts: Vec<i16> = row.objective_counts.iter().map(|&count| count as i16).collect();
    sqlx::query(
        "INSERT INTO character_quests
            (character_id, quest_id, state, reward_pending, objective_counts, completions, completed_day, safe_mode,
             due_at, supplied_day)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (character_id, quest_id) DO UPDATE SET state = EXCLUDED.state,
            reward_pending = EXCLUDED.reward_pending, objective_counts = EXCLUDED.objective_counts,
            completions = EXCLUDED.completions, completed_day = EXCLUDED.completed_day,
            safe_mode = EXCLUDED.safe_mode, due_at = EXCLUDED.due_at, supplied_day = EXCLUDED.supplied_day",
    )
    .bind(character_id)
    .bind(row.id as i32)
    .bind(row.state as i16)
    .bind(row.reward_pending)
    .bind(counts)
    .bind(row.completions as i32)
    .bind(row.completed_day)
    .bind(row.safe_mode)
    .bind(row.due_at)
    .bind(row.supplied_day)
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
        "SELECT quest_id, state, reward_pending, objective_counts, completions, completed_day, safe_mode,
                due_at, supplied_day
         FROM character_quests WHERE character_id = $1 AND quest_id = $2",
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
        // An older save must not settle a later completion of the same quest.
        let (ids, times): (Vec<i32>, Vec<i32>) =
            progress.settled_quests.into_iter().map(|(id, time)| (id as i32, time as i32)).unzip();
        sqlx::query(
            "UPDATE character_quests q SET reward_pending = false
             FROM unnest($2::integer[], $3::integer[]) AS paid (quest_id, completions)
             WHERE q.character_id = $1 AND q.quest_id = paid.quest_id AND q.completions = paid.completions
               AND q.reward_pending",
        )
        .bind(character_id)
        .bind(ids)
        .bind(times)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

fn decode(
    character_id: i32,
    (id, state, reward_pending, counts, completions, completed_day, safe_mode, due_at, supplied_day): QuestRow,
) -> Result<StoredQuest, CharacterReadError> {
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
        completions: completions as u32,
        completed_day,
        safe_mode,
        due_at,
        supplied_day,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use QuestTransition as T;

    const TODAY: i32 = 20_000;

    fn stored(row: Option<&StoredQuest>, action: T, terms: &QuestTerms, today: i32) -> StoredQuest {
        match advance(700, row, action, terms, today, &[]) {
            Next::Stored(row) => row,
            other => panic!("{action:?}: {other:?}"),
        }
    }

    #[test]
    fn gm_controls_reset_only_active_hunts_and_keep_lockouts() {
        let reset = |row: Option<&StoredQuest>| advance(700, row, T::ResetHunt, &QuestTerms::default(), TODAY, &[]);
        assert_eq!(reset(None), Next::Rejected);
        let mut row = StoredQuest::new(700, QuestState::Ready);
        row.completions = 3;
        row.completed_day = Some(TODAY - 1);
        row.objective_counts = vec![3, 7];
        let Next::Stored(after) = reset(Some(&row)) else { panic!() };
        assert_eq!(after.state, QuestState::Hunting);
        assert!(after.objective_counts.is_empty());
        assert_eq!((after.completions, after.completed_day), (3, Some(TODAY - 1)));
        assert_eq!(reset(Some(&after)), Next::Stored(after.clone()));
        row.due_at = Some(i64::MAX);
        assert_eq!(reset(Some(&row)), Next::Rejected);
        row.due_at = None;
        row.reward_pending = true;
        assert_eq!(reset(Some(&row)), Next::Rejected);
        row.reward_pending = false;
        row.state = QuestState::Completed;
        assert_eq!(reset(Some(&row)), Next::Rejected);
    }

    /// Accept, one kill, turn in.
    fn finish(row: Option<&StoredQuest>, terms: &QuestTerms, today: i32) -> StoredQuest {
        let row = stored(row, T::Accept, terms, today);
        let row = stored(Some(&row), T::CreditKill { index: 0, needed: 1, total: 1 }, terms, today);
        assert_eq!(row.state, QuestState::Ready);
        stored(Some(&row), T::Complete, terms, today)
    }

    fn settle(mut row: StoredQuest) -> StoredQuest {
        row.reward_pending = false;
        row
    }

    #[test]
    fn repeat_limits_hold() {
        let limited = |limit| QuestTerms { limit, ..QuestTerms::default() };
        let accept = |row: &StoredQuest, terms: &QuestTerms, today| advance(700, Some(row), T::Accept, terms, today, &[]);
        let once = finish(None, &limited(QuestLimit::Once), TODAY);
        assert_eq!((once.completions, once.completed_day, once.reward_pending), (1, Some(TODAY), true));
        assert_eq!(accept(&once, &limited(QuestLimit::Once), TODAY + 9), Next::Rejected);

        let three = limited(QuestLimit::Times(3));
        let mut row = settle(finish(None, &three, TODAY));
        for time in 2..=3 {
            row = settle(finish(Some(&row), &three, TODAY));
            assert_eq!(row.completions, time);
        }
        assert_eq!(accept(&row, &three, TODAY), Next::Rejected);
        assert!(matches!(accept(&row, &limited(QuestLimit::Unlimited), TODAY), Next::Stored(_)));

        let daily = limited(QuestLimit::Daily);
        let row = settle(finish(None, &daily, TODAY));
        assert_eq!(accept(&row, &daily, TODAY), Next::Rejected);
        assert_eq!(accept(&row, &daily, TODAY - 1), Next::Rejected);
        assert!(matches!(accept(&row, &daily, TODAY + 1), Next::Stored(_)));
        // A quest with fixed hours counts the day on which its hour began.
        let hour = QuestTerms { day: Some(TODAY - 1), ..daily.clone() };
        assert_eq!(accept(&row, &hour, TODAY + 9), Next::Rejected);
        let hour = QuestTerms { day: Some(TODAY + 1), due_at: Some(i64::MAX), ..daily.clone() };
        let Next::Stored(taken) = advance(700, Some(&row), T::AcceptDelivery, &hour, TODAY, &[]) else { panic!() };
        let Next::Stored(done) = advance(700, Some(&taken), T::Complete, &hour, TODAY, &[]) else { panic!() };
        assert_eq!((done.completed_day, done.due_at), (Some(TODAY + 1), None));
        assert_eq!(accept(&settle(done), &hour, TODAY), Next::Rejected);
        let late = StoredQuest { due_at: Some(1), ..taken };
        assert_eq!(advance(700, Some(&late), T::Complete, &hour, TODAY, &[]), Next::Rejected);
        // Rows from before the migration have no day.
        let old = StoredQuest::new(700, QuestState::Completed);
        assert!(matches!(accept(&old, &daily, TODAY), Next::Stored(_)));
    }

    #[test]
    fn requests_out_of_order_change_nothing() {
        let terms = QuestTerms { limit: QuestLimit::Unlimited, ..QuestTerms::default() };
        let kill = T::CreditKill { index: 0, needed: 2, total: 2 };
        let hunting = stored(None, T::Accept, &terms, TODAY);
        let part = stored(Some(&hunting), kill, &terms, TODAY);
        let ready = stored(Some(&part), kill, &terms, TODAY);
        let next = |row: Option<&StoredQuest>, action| advance(700, row, action, &terms, TODAY, &[]);
        for action in [T::Complete, T::CompletePart, T::Abandon, kill, T::Visit { done: 1, total: 1 }] {
            assert_eq!(next(None, action), Next::Rejected, "{action:?}");
        }
        for row in [&hunting, &part, &ready] {
            assert_eq!(next(Some(row), T::Accept), Next::Rejected);
            assert_eq!(next(Some(row), T::AcceptDelivery), Next::Rejected);
        }
        assert_eq!(next(Some(&hunting), T::Complete), Next::Rejected);
        assert_eq!(next(Some(&hunting), T::CompletePart), Next::Rejected);
        assert!(matches!(next(Some(&part), T::CompletePart), Next::Stored(row) if row.completions == 1));
        assert_eq!(next(Some(&ready), kill), Next::Unchanged);
        // Without the item that comes with it, nothing was collected.
        assert_eq!(next(Some(&part), T::Collect { index: 0, needed: 2, total: 2 }), Next::Rejected);
        let done = stored(Some(&ready), T::Complete, &terms, TODAY);
        assert_eq!(next(Some(&done), T::Complete), Next::Rejected);
        assert_eq!(next(Some(&done), T::Abandon), Next::Rejected);
    }

    #[test]
    fn the_clock_of_a_quest_runs_on_its_own() {
        let next = |row: &StoredQuest, action| advance(700, Some(row), action, &QuestTerms::default(), TODAY, &[]);
        let limited = |due| QuestTerms { due_at: Some(due), ..QuestTerms::default() };
        let open = stored(None, T::Accept, &limited(quest_now() + 600), TODAY);
        assert!(!open.overdue());
        assert_eq!((next(&open, T::Expire), next(&open, T::Waited { index: 1 })), (Next::Rejected, Next::Rejected));
        let over = StoredQuest { due_at: Some(quest_now() - 1), ..open.clone() };
        assert_eq!(next(&over, T::Expire), Next::Removed);
        let waited = stored(Some(&over), T::Waited { index: 1 }, &QuestTerms::default(), TODAY);
        assert_eq!((waited.state, waited.objective_counts.as_slice()), (QuestState::Ready, &[0, 1][..]));
        // One that was finished before keeps its number, and a finished one never expires.
        let again = StoredQuest { completions: 2, ..over };
        assert!(matches!(next(&again, T::Expire), Next::Stored(row) if row.completions == 2 && !row.active() && row.due_at.is_none()));
        assert_eq!(next(&StoredQuest { state: QuestState::Completed, ..again }, T::Expire), Next::Rejected);
    }

    #[test]
    fn a_lost_captive_starts_the_hunt_again_and_tools_come_once_a_day() {
        let slot = [QuestInventorySlot { slot: 20, before: None, after: Some((1, 1)) }];
        let terms = QuestTerms::default();
        let next = |row: &StoredQuest, action, today| advance(700, Some(row), action, &terms, today, &slot);
        let hunting = stored(None, T::Accept, &terms, TODAY);
        let Next::Stored(supplied) = next(&hunting, T::Supply, TODAY) else { panic!() };
        assert_eq!(supplied.supplied_day, Some(TODAY));
        assert_eq!(next(&supplied, T::Supply, TODAY), Next::Rejected);
        assert!(matches!(next(&supplied, T::Supply, TODAY + 1), Next::Stored(_)));
        assert_eq!(next(&supplied, T::Lose, TODAY), Next::Rejected);
        let Next::Stored(ready) = next(&supplied, T::Collect { index: 0, needed: 1, total: 1 }, TODAY) else { panic!() };
        assert_eq!((ready.state, next(&ready, T::Supply, TODAY + 1)), (QuestState::Ready, Next::Rejected));
        let Next::Stored(lost) = next(&ready, T::Lose, TODAY) else { panic!() };
        assert_eq!((lost.state, lost.objective_counts.len(), lost.supplied_day), (QuestState::Hunting, 0, Some(TODAY)));
    }

    #[test]
    fn a_second_reward_waits_for_the_first() {
        let terms = QuestTerms { limit: QuestLimit::Unlimited, ..QuestTerms::default() };
        let first = finish(None, &terms, TODAY);
        let again = stored(Some(&first), T::AcceptDelivery, &terms, TODAY);
        assert!(again.reward_pending && again.state == QuestState::Ready && again.objective_counts.is_empty());
        assert_eq!(advance(700, Some(&again), T::Complete, &terms, TODAY, &[]), Next::Rejected);
        let paid = settle(again);
        assert_eq!(stored(Some(&paid), T::Complete, &terms, TODAY).completions, 2);
        // Nothing to settle, so nothing to wait for.
        let job = QuestTerms { settled: true, ..terms };
        assert!(!finish(None, &job, TODAY).reward_pending);
    }

    #[test]
    fn abandoning_a_repeat_keeps_what_was_finished() {
        let terms = QuestTerms { limit: QuestLimit::Times(3), safe_mode: true, ..QuestTerms::default() };
        let first = stored(None, T::Accept, &terms, TODAY);
        assert!(first.safe_mode);
        assert_eq!(advance(700, Some(&first), T::Abandon, &terms, TODAY, &[]), Next::Removed);
        let done = finish(None, &terms, TODAY);
        assert!(!done.safe_mode);
        let again = stored(Some(&done), T::Accept, &terms, TODAY + 1);
        let left = stored(Some(&again), T::Abandon, &terms, TODAY + 1);
        assert_eq!((left.state, left.completions, left.completed_day), (QuestState::Completed, 1, Some(TODAY)));
        assert!(left.reward_pending && !left.safe_mode && left.objective_counts.is_empty());
    }

    #[test]
    fn items_can_change_hands_only_during_the_hunt() {
        let items = [QuestInventorySlot { slot: 17, before: Some((23342, 2)), after: Some((23342, 1)) }];
        let exchange = |row: Option<&StoredQuest>, items| {
            advance(357, row, T::Exchange, &QuestTerms::default(), TODAY, items)
        };
        let mut row = StoredQuest { objective_counts: vec![0], ..StoredQuest::new(357, QuestState::Hunting) };
        assert_eq!(exchange(Some(&row), &items), Next::Stored(row.clone()));
        assert_eq!(exchange(Some(&row), &[]), Next::Rejected);
        assert_eq!(exchange(None, &items), Next::Rejected);
        for state in [QuestState::Ready, QuestState::Completed] {
            row.state = state;
            assert_eq!(exchange(Some(&row), &items), Next::Rejected);
        }
    }

    #[test]
    fn a_visit_fulfils_its_objectives_together_and_once() {
        let terms = QuestTerms::default();
        let row = stored(None, T::Accept, &terms, TODAY);
        let one = stored(Some(&row), T::Visit { done: 0b1100, total: 4 }, &terms, TODAY);
        assert_eq!((one.state, &one.objective_counts[..]), (QuestState::Hunting, &[0, 0, 1, 1][..]));
        assert_eq!(advance(700, Some(&one), T::Visit { done: 0b0110, total: 4 }, &terms, TODAY, &[]), Next::Rejected);
        assert_eq!(advance(700, Some(&one), T::Visit { done: 0, total: 4 }, &terms, TODAY, &[]), Next::Rejected);
        assert_eq!(stored(Some(&one), T::Visit { done: 0b0011, total: 4 }, &terms, TODAY).state, QuestState::Ready);
    }
}
