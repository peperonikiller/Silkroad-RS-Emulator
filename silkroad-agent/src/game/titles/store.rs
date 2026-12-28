//! Stored titles and progress. Every change is one transaction, and a change
//! counts for the live character only after its COMMIT.
use super::catalog::{Achievement, Timed};
use silkroad_protocol::titles::OwnedTitle;
use sqlx::{PgConnection, PgPool};
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stored {
    pub owned: BTreeSet<u32>,
    pub worn: u32,
    /// Condition to amount.
    pub progress: HashMap<u32, u64>,
    /// When a title ends. The others stay.
    pub ends: HashMap<u32, Instant>,
}

pub(super) async fn load(pool: &PgPool, character: i32) -> Result<Stored, sqlx::Error> {
    // This also takes a worn title off.
    sqlx::query("DELETE FROM character_titles WHERE character_id=$1 AND expires_at<=now()")
        .bind(character)
        .execute(pool)
        .await?;
    let owned: Vec<(i32, Option<f64>)> = sqlx::query_as(
        "SELECT title_id,EXTRACT(EPOCH FROM expires_at-now())::float8 FROM character_titles WHERE character_id=$1",
    )
    .bind(character)
    .fetch_all(pool)
    .await?;
    let worn: Option<i32> = sqlx::query_scalar("SELECT title_id FROM character_worn_title WHERE character_id=$1")
        .bind(character)
        .fetch_optional(pool)
        .await?;
    let progress: Vec<(i32, i64)> =
        sqlx::query_as("SELECT condition_id,amount FROM character_title_progress WHERE character_id=$1")
            .bind(character)
            .fetch_all(pool)
            .await?;
    Ok(Stored {
        ends: owned
            .iter()
            .filter_map(|&(title, left)| Some((title as u32, Instant::now() + Duration::from_secs_f64(left?.max(0.0)))))
            .collect(),
        owned: owned.into_iter().map(|(title, _)| title as u32).collect(),
        worn: worn.unwrap_or(0) as u32,
        progress: progress
            .into_iter()
            .map(|(condition, amount)| (condition as u32, amount as u64))
            .collect(),
    })
}

/// Zero takes the title off. The foreign key refuses a title that the
/// character does not own.
pub(super) async fn wear(pool: &PgPool, character: i32, title: u32) -> Result<(), sqlx::Error> {
    let query = if title == 0 {
        sqlx::query("DELETE FROM character_worn_title WHERE character_id=$1").bind(character)
    } else {
        sqlx::query(
            "INSERT INTO character_worn_title(character_id,title_id) VALUES($1,$2)
             ON CONFLICT (character_id) DO UPDATE SET title_id=EXCLUDED.title_id",
        )
        .bind(character)
        .bind(title as i32)
    };
    query.execute(pool).await.map(drop)
}

/// Gives a title for its time. False if the character still has it.
pub(super) async fn lend(db: &mut PgConnection, character: i32, title: Timed) -> Result<bool, sqlx::Error> {
    // An ended title that nobody has cleared yet was worn at most until now.
    sqlx::query("DELETE FROM character_titles WHERE character_id=$1 AND title_id=$2 AND expires_at<=now()")
        .bind(character)
        .bind(title.id as i32)
        .execute(&mut *db)
        .await?;
    let given = sqlx::query(
        "INSERT INTO character_titles(character_id,title_id,expires_at) VALUES($1,$2,now()+make_interval(secs=>$3))
         ON CONFLICT DO NOTHING",
    )
    .bind(character)
    .bind(title.id as i32)
    .bind(title.lasts.as_secs_f64())
    .execute(db)
    .await?;
    Ok(given.rows_affected() == 1)
}

impl Stored {
    pub(super) fn shown(&self, title: u32) -> OwnedTitle {
        let left = |end: &Instant| end.saturating_duration_since(Instant::now()).as_secs().max(1) as u32;
        OwnedTitle { title, remaining: self.ends.get(&title).map(left) }
    }

    pub(super) fn completed(&self, achievement: &Achievement) -> bool {
        match achievement.title {
            Some(title) => self.owned.contains(&title),
            None => achievement
                .conditions
                .iter()
                .all(|c| self.progress.get(&c.id).copied().unwrap_or(0) >= c.amount),
        }
    }
}

/// What a confirmed deed has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Credit {
    pub amount: u64,
    pub gained: bool,
}

/// Cap each condition independently and grant a configured reward in the same commit.
pub(super) async fn credit(
    pool: &PgPool,
    character: i32,
    achievement: &Achievement,
    condition: u32,
    units: u64,
) -> Result<Credit, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let credit = count(&mut tx, character, achievement, condition, units).await?;
    tx.commit().await?;
    Ok(credit)
}

async fn count(
    db: &mut PgConnection,
    character: i32,
    achievement: &Achievement,
    condition: u32,
    units: u64,
) -> Result<Credit, sqlx::Error> {
    let needed = |id: u32| {
        achievement
            .conditions
            .iter()
            .find(|other| other.id == id)
            .map_or(0, |other| other.amount)
    };
    let limit = needed(condition);
    if units == 0 || limit == 0 || limit > i64::MAX as u64 {
        return Err(sqlx::Error::Protocol("Invalid achievement credit".into()));
    }
    let amount: i64 = sqlx::query_scalar(
        "INSERT INTO character_title_progress AS p (character_id,condition_id,amount) VALUES($1,$2,$4)
         ON CONFLICT (character_id,condition_id) DO UPDATE SET amount=GREATEST(p.amount,LEAST(p.amount,$3-EXCLUDED.amount)+EXCLUDED.amount)
         RETURNING amount",
    )
    .bind(character)
    .bind(condition as i32)
    .bind(limit as i64)
    .bind(units.min(limit) as i64)
    .fetch_one(&mut *db)
    .await?;
    let ids: Vec<i32> = achievement
        .conditions
        .iter()
        .map(|condition| condition.id as i32)
        .collect();
    let progress: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT condition_id,amount FROM character_title_progress WHERE character_id=$1 AND condition_id=ANY($2)",
    )
    .bind(character)
    .bind(&ids)
    .fetch_all(&mut *db)
    .await?;
    let complete =
        progress.len() == ids.len() && progress.iter().all(|&(id, amount)| amount as u64 >= needed(id as u32));
    if let Some(title) = achievement.title.filter(|_| complete) {
        sqlx::query("INSERT INTO character_titles(character_id,title_id) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(character)
            .bind(title as i32)
            .execute(&mut *db)
            .await?;
    }
    Ok(Credit {
        amount: amount as u64,
        gained: complete,
    })
}
