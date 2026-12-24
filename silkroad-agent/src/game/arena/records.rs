//! Results in the database: survival records and the daily rewards.
use super::config::Reward;
use super::matches::Outcome;
use crate::comp::net::Client;
use crate::world::WorldData;
use bevy::prelude::*;
use chrono::NaiveDate;
use silkroad_data::DataEntry;
use silkroad_protocol::item_chest::{ItemChestNotify, ITEM_CHEST_SOURCE_EVENT};
use silkroad_protocol::survival_arena::{
    codes, MatchingTally, OwnRanking, OwnRow, RankingReply, RankingRow, RankingRows, SurvivalEvent, SurvivalResult,
    Tally,
};
use sqlx::PgPool;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Local choice. The window scrolls, so it needs no more.
const RANKS: i64 = 50;
/// "x / 40" in the window. More games are not shown.
const COUNTED_GAMES: u32 = 40;

/// One reward item: ID, code and amount.
type Item = (i32, String, i32);

pub(super) struct Entry {
    pub account: i32,
    pub character: i32,
    /// Kind and matching type of a survival match.
    pub game: Option<(u8, u8)>,
    pub outcome: Outcome,
    pub rewards: Vec<Item>,
    pub daily_limit: i32,
    pub day: NaiveDate,
}

impl Entry {
    fn rewarded(&self) -> bool {
        !self.rewards.is_empty() && self.daily_limit > 0
    }

    pub(super) fn changes_nothing(&self) -> bool {
        self.game.is_none() && !self.rewarded()
    }
}

/// Unknown items of the config are left out.
pub(super) fn items(list: &[Reward]) -> Vec<Item> {
    list.iter()
        .filter(|reward| reward.amount > 0)
        .filter_map(|reward| {
            let Some(item) = WorldData::items().find_code(&reward.item) else {
                tracing::warn!(item = reward.item, "Unknown arena reward");
                return None;
            };
            let amount = i32::from(reward.amount.min(item.max_stack_size.max(1)));
            Some((item.common.ref_id as i32, item.code().to_owned(), amount))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stored {
    pub tally: Tally,
    pub rewarded: bool,
}

/// What the result window shows once the tally is known.
pub(super) struct Shown {
    pub solo: bool,
    pub outcome: Outcome,
    pub rounds: [u8; 2],
    pub place: u8,
}

type Ranking = [RankingReply; 2];

#[derive(Resource, Default)]
pub(super) struct Results {
    pub stored: Vec<(Entity, Receiver<Result<Stored, sqlx::Error>>)>,
    pub shown: Vec<(Entity, Shown)>,
    pub rankings: Vec<(Entity, u8, Receiver<Result<Ranking, sqlx::Error>>)>,
}

impl Results {
    /// One question at a time.
    pub(super) fn asks(&self, player: Entity) -> bool {
        self.rankings.iter().any(|(asking, ..)| *asking == player)
    }
}

/// Runs once and is never repeated, so a reward cannot be paid twice.
pub(super) async fn store(pool: PgPool, entry: Entry) -> Result<Stored, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let mut stored = Stored::default();
    if let Some((kind, matching)) = entry.game {
        let count = |outcome| i32::from(entry.outcome == outcome);
        sqlx::query(
            "INSERT INTO character_survival_records AS r (character_id, kind, matching, wins, draws, losses)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (character_id, kind, matching) DO UPDATE
             SET wins = r.wins + EXCLUDED.wins, draws = r.draws + EXCLUDED.draws, losses = r.losses + EXCLUDED.losses",
        )
        .bind(entry.character)
        .bind(i16::from(kind))
        .bind(i16::from(matching))
        .bind(count(Outcome::Win))
        .bind(count(Outcome::Draw))
        .bind(count(Outcome::Loss))
        .execute(&mut *tx)
        .await?;
        let (wins, draws, losses): (i64, i64, i64) = sqlx::query_as(
            "SELECT sum(wins), sum(draws), sum(losses) FROM character_survival_records
             WHERE character_id = $1 AND kind = $2",
        )
        .bind(entry.character)
        .bind(i16::from(kind))
        .fetch_one(&mut *tx)
        .await?;
        stored.tally = tally(wins, draws, losses);
    }
    if entry.rewarded() {
        let counted = sqlx::query(
            "INSERT INTO character_arena_rewards AS r (character_id, day, matches) VALUES ($1, $2, 1)
             ON CONFLICT (character_id, day) DO UPDATE SET matches = r.matches + 1 WHERE r.matches < $3",
        )
        .bind(entry.character)
        .bind(entry.day)
        .bind(entry.daily_limit)
        .execute(&mut *tx)
        .await?;
        stored.rewarded = counted.rows_affected() == 1;
    }
    if stored.rewarded {
        for (id, code, amount) in &entry.rewards {
            sqlx::query(
                "INSERT INTO account_item_chest (user_id, item_ref_id, item_code, amount, source_type)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(entry.account)
            .bind(id)
            .bind(code)
            .bind(amount)
            .bind(ITEM_CHEST_SOURCE_EVENT as i32)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(stored)
}

fn tally(wins: i64, draws: i64, losses: i64) -> Tally {
    let small = |games: i64| games.clamp(0, u16::MAX.into()) as u16;
    Tally { wins: small(wins), draws: small(draws), losses: small(losses) }
}

fn games(tally: Tally) -> u32 {
    u32::from(tally.wins) + u32::from(tally.draws) + u32::from(tally.losses)
}

fn rate(tally: Tally) -> u8 {
    (u32::from(tally.wins) * 100 / games(tally).max(1)) as u8
}

pub(super) fn no_season(season: u16, kind: u8) -> RankingReply {
    RankingReply::Season { season, kind, result: RankingRows::Failure { error: codes::NO_RESULT } }
}

fn no_ranking(kind: u8) -> Ranking {
    let error = codes::NO_RESULT;
    [
        RankingReply::Current { kind, result: RankingRows::Failure { error } },
        RankingReply::Own { kind, result: OwnRanking::Failure { error } },
    ]
}

/// The best characters of the realm and the own place, by wins, then draws,
/// then fewer losses.
pub(super) async fn ranking(pool: PgPool, character: i32, kind: u8) -> Result<Ranking, sqlx::Error> {
    let totals: Vec<(i64, i32, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT * FROM (
             SELECT row_number() OVER (ORDER BY sum(r.wins) DESC, sum(r.draws) DESC, sum(r.losses), c.id) AS place,
                    c.id, c.charname::text, sum(r.wins), sum(r.draws), sum(r.losses)
             FROM character_survival_records r JOIN characters c ON c.id = r.character_id
             WHERE r.kind = $1 AND c.deletion_end IS NULL
               AND c.server_id = (SELECT server_id FROM characters WHERE id = $2)
             GROUP BY c.id, c.charname
         ) t WHERE place <= $3 OR id = $2 ORDER BY place",
    )
    .bind(i16::from(kind))
    .bind(character)
    .bind(RANKS)
    .fetch_all(&pool)
    .await?;
    let ids: Vec<i32> = totals.iter().map(|row| row.1).collect();
    let parts: Vec<(i32, i16, i32, i32, i32)> = sqlx::query_as(
        "SELECT character_id, matching, wins, draws, losses FROM character_survival_records
         WHERE kind = $1 AND character_id = ANY($2) ORDER BY matching",
    )
    .bind(i16::from(kind))
    .bind(&ids)
    .fetch_all(&pool)
    .await?;
    let [mut current, mut own] = no_ranking(kind);
    let mut rows = Vec::new();
    for (place, id, name, wins, draws, losses) in totals {
        let total = tally(wins, draws, losses);
        let parts: Vec<_> = parts
            .iter()
            .filter(|part| part.0 == id)
            .map(|&(_, matching, w, d, l)| MatchingTally {
                matching: matching as u8,
                tally: tally(w.into(), d.into(), l.into()),
            })
            .collect();
        let (rank, rate) = (place.clamp(0, u16::MAX.into()) as u16, rate(total));
        if id == character {
            let row = OwnRow { rank, total, rate, parts: parts.clone() };
            let games = games(total).min(COUNTED_GAMES) as u8;
            own = RankingReply::Own { kind, result: OwnRanking::Success { row, games, counted: total } };
        }
        if place <= RANKS {
            rows.push(RankingRow { rank, character: id as u32, name, total, rate, parts });
        }
    }
    if !rows.is_empty() {
        current = RankingReply::Current { kind, result: RankingRows::Success { rows } };
    }
    Ok([current, own])
}

pub(super) fn settle(mut results: ResMut<Results>, clients: Query<&Client>) {
    let results = &mut *results;
    let Results { stored, shown, rankings } = results;
    stored.retain_mut(|(player, result)| {
        let outcome = match result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(outcome)) => outcome,
            Ok(Err(error)) => {
                tracing::error!(%error, "Could not store the result of an arena match");
                Stored::default()
            },
            Err(TryRecvError::Closed) => Stored::default(),
        };
        let result = shown.iter().position(|(of, _)| of == player).map(|index| shown.remove(index).1);
        if let Ok(client) = clients.get(*player) {
            if let Some(Shown { solo, outcome: result, rounds, place }) = result {
                let (tally, result) = (outcome.tally, result.survival());
                client.send(SurvivalEvent::Result(if solo {
                    SurvivalResult::Solo { result, coins: None, rank: place, tally }
                } else {
                    SurvivalResult::Party { result, rounds, coins: None, tally }
                }));
            }
            if outcome.rewarded {
                client.send(ItemChestNotify);
            }
        }
        false
    });
    rankings.retain_mut(|(player, kind, result)| {
        let replies = match result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(replies)) => replies,
            Ok(Err(error)) => {
                tracing::error!(%error, "Could not read the survival ranking");
                no_ranking(*kind)
            },
            Err(TryRecvError::Closed) => no_ranking(*kind),
        };
        if let Ok(client) = clients.get(*player) {
            for reply in replies {
                client.send(reply);
            }
        }
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires local Postgres, uses temporary tables only"]
    async fn results_rewards_and_ranking_in_the_database() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (id integer PRIMARY KEY, charname varchar, server_id integer, deletion_end timestamptz);
             CREATE TEMP TABLE account_item_chest (id bigserial, user_id int, item_ref_id int, item_code varchar, amount int, source_type int);
             SET search_path TO pg_temp;
             INSERT INTO pg_temp.characters VALUES (1, 'one', 1, NULL), (2, 'two', 1, NULL), (3, 'far', 2, NULL);",
        )
        .execute(&pool)
        .await?;
        for schema in [
            include_str!("../../../../migrations/20261229000020_arena_rewards.sql"),
            include_str!("../../../../migrations/20261229000021_survival_records.sql"),
        ] {
            sqlx::raw_sql(&schema.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&pool).await?;
        }
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let entry = |character, outcome, matching, day| Entry {
            account: 7,
            character,
            game: Some((1, matching)),
            outcome,
            rewards: vec![(6, "ITEM_ETC_HP_POTION_03".to_owned(), 20)],
            daily_limit: 2,
            day,
        };
        let mut rewarded = Vec::new();
        for (character, outcome, matching, day) in [
            (1, Outcome::Win, 0, day),
            (1, Outcome::Loss, 1, day),
            (1, Outcome::Win, 1, day),
            (1, Outcome::Draw, 1, day.succ_opt().unwrap()),
            (2, Outcome::Win, 0, day),
            (3, Outcome::Win, 0, day),
        ] {
            let stored = store(pool.clone(), entry(character, outcome, matching, day)).await?;
            rewarded.push((stored.rewarded, games(stored.tally)));
        }
        assert_eq!(rewarded, [(true, 1), (true, 2), (false, 3), (true, 4), (true, 1), (true, 1)]);
        let chest: i64 = sqlx::query_scalar("SELECT count(*) FROM account_item_chest").fetch_one(&pool).await?;
        assert_eq!(chest, 5);

        let [current, own] = ranking(pool.clone(), 2, 1).await?;
        let RankingReply::Current { kind: 1, result: RankingRows::Success { rows } } = current else { panic!() };
        // The character of the other realm is not in the list.
        assert_eq!(rows.iter().map(|row| (row.rank, row.name.as_str(), row.rate)).collect::<Vec<_>>(), [(1, "one", 50), (2, "two", 100)]);
        assert_eq!(rows[0].parts.len(), 2);
        assert!(matches!(own, RankingReply::Own { result: OwnRanking::Success { row: OwnRow { rank: 2, .. }, games: 1, .. }, .. }));
        assert_eq!(ranking(pool, 2, 0).await?, no_ranking(0));
        Ok(())
    }
}
