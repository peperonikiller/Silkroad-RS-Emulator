//! How often a character took part in an event in the current day or opening.
//! The count is stored in the transaction that gives the reward.
use super::schedule::Opening;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::ext::DbPool;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use chrono::{NaiveDateTime, NaiveTime};
use std::collections::HashMap;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// One use of an event that allows `limit` of them in a period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Claim {
    event: String,
    /// When the day or the opening began.
    period: NaiveDateTime,
    limit: u32,
}

impl Claim {
    pub(crate) fn daily(event: &str, limit: u32, now: NaiveDateTime) -> Self {
        Self { event: event.into(), period: now.date().and_time(NaiveTime::MIN), limit }
    }

    pub(crate) fn once(event: &str, opening: Opening) -> Self {
        Self { event: event.into(), period: opening.start, limit: 1 }
    }

    /// False when the limit is reached, or when the stored period is a later one
    /// because the clock was set back. The caller rolls back then.
    pub(crate) async fn write(&self, tx: &mut sqlx::PgConnection, character: i32) -> Result<bool, sqlx::Error> {
        let counted = sqlx::query(
            "INSERT INTO character_event_claims AS stored(character_id, event, period, uses) VALUES ($1, $2, $3, 1)
             ON CONFLICT(character_id, event) DO UPDATE
             SET uses = CASE WHEN stored.period = EXCLUDED.period THEN stored.uses + 1 ELSE 1 END, period = EXCLUDED.period
             WHERE stored.period < EXCLUDED.period OR (stored.period = EXCLUDED.period AND stored.uses < $4)",
        )
        .bind(character)
        .bind(&self.event)
        .bind(self.period)
        .bind(self.limit as i32)
        .execute(tx)
        .await?;
        Ok(counted.rows_affected() == 1)
    }
}

/// Present once the stored counts of the player are known. Without it the
/// player cannot take part.
#[derive(Component, Default, Debug)]
pub(crate) struct Claims(HashMap<String, (NaiveDateTime, u32)>);

impl Claims {
    pub(crate) fn allows(&self, claim: &Claim) -> bool {
        self.0.get(&claim.event).is_none_or(|&(period, uses)| {
            period < claim.period || (period == claim.period && uses < claim.limit)
        })
    }

    pub(in crate::game) fn record(&mut self, claim: Claim) {
        let entry = self.0.entry(claim.event).or_insert((claim.period, 0));
        if entry.0 < claim.period {
            *entry = (claim.period, 0);
        }
        entry.1 += 1;
    }
}

type Rows = Vec<(String, NaiveDateTime, i32)>;

#[derive(Component)]
pub(super) struct LoadingClaims(Option<Receiver<Result<Rows, sqlx::Error>>>);

pub(super) fn load(
    mut waiting: Query<(Entity, &Player, Option<&mut LoadingClaims>), (With<Client>, Without<Claims>)>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut cmd: Commands,
) {
    for (entity, player, loading) in &mut waiting {
        let Some(mut loading) = loading else {
            let (pool, character) = ((**pool).clone(), player.character.id as i32);
            // The queue puts it after a reward that an earlier session left behind.
            let result = writes.enqueue(&tasks, player.user.id, async move {
                sqlx::query_as("SELECT event, period, uses FROM character_event_claims WHERE character_id = $1")
                    .bind(character)
                    .fetch_all(&pool)
                    .await
            });
            cmd.entity(entity).try_insert(LoadingClaims(Some(result)));
            continue;
        };
        let Some(result) = loading.0.as_mut().map(Receiver::try_recv) else { continue };
        match result {
            Err(TryRecvError::Empty) => {},
            Ok(Ok(rows)) => {
                let claims = rows.into_iter().map(|(event, period, uses)| (event, (period, uses.max(0) as u32))).collect();
                cmd.entity(entity).try_remove::<LoadingClaims>().try_insert(Claims(claims));
            },
            failed => {
                tracing::warn!(character = player.character.id, ?failed, "Failed to load event counts");
                loading.0 = None;
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn a_count_starts_again_with_the_next_day_or_opening() {
        let mut claims = Claims::default();
        let today = Claim::daily("draw", 2, at("2026-12-23 10:00"));
        for _ in 0..2 {
            assert!(claims.allows(&today));
            claims.record(today.clone());
        }
        assert!(!claims.allows(&Claim::daily("draw", 2, at("2026-12-23 23:59"))));
        assert!(claims.allows(&Claim::daily("balloon", 2, at("2026-12-23 23:59"))));
        let tomorrow = Claim::daily("draw", 2, at("2026-12-24 00:00"));
        assert!(claims.allows(&tomorrow));
        claims.record(tomorrow.clone());
        assert!(claims.allows(&tomorrow));

        let opening = |hour: &str| Opening { start: at(hour), end: at("2026-12-23 23:00") };
        let gift = Claim::once("gift", opening("2026-12-23 10:00"));
        claims.record(gift.clone());
        assert!(!claims.allows(&gift));
        assert!(claims.allows(&Claim::once("gift", opening("2026-12-23 11:00"))));
    }

    #[test]
    fn a_clock_that_is_set_back_gives_no_new_count() {
        let mut claims = Claims::default();
        let today = Claim::daily("draw", 1, at("2026-12-23 10:00"));
        claims.record(today.clone());
        let yesterday = Claim::daily("draw", 1, at("2026-12-22 10:00"));
        assert!(!claims.allows(&yesterday));
        // Even a use that was on its way does not open an earlier day.
        claims.record(yesterday.clone());
        assert!(!claims.allows(&yesterday) && !claims.allows(&today));
        assert!(claims.allows(&Claim::daily("draw", 1, at("2026-12-24 10:00"))));
    }

    #[tokio::test]
    #[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
    async fn the_database_refuses_a_use_above_the_limit() -> Result<(), sqlx::Error> {
        let pool = sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE character_event_claims(character_id int, event varchar(64), period timestamp, uses int,
             PRIMARY KEY(character_id, event))",
        )
        .execute(&mut *tx)
        .await?;
        let today = Claim::daily("draw", 2, at("2026-12-23 10:00"));
        assert!(today.write(&mut tx, 1).await?);
        assert!(today.write(&mut tx, 1).await?);
        assert!(!today.write(&mut tx, 1).await?);
        assert!(today.write(&mut tx, 2).await?);
        assert!(Claim::daily("draw", 2, at("2026-12-24 10:00")).write(&mut tx, 1).await?);
        let uses: i32 = sqlx::query_scalar("SELECT uses FROM character_event_claims WHERE character_id = 1").fetch_one(&mut *tx).await?;
        assert_eq!(uses, 1);
        // The clock was set back.
        assert!(!today.write(&mut tx, 1).await?);
        tx.rollback().await
    }
}
