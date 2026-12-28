//! 1.696 carries trade boxes in the specialty sack. A direct run seals
//! the sack until delivery or death. Consignments leave the sack at once.
use super::{
    store::{Actor, Outcome},
    tickets::TICKET,
    Career,
};
use silkroad_protocol::{
    item_chest::ITEM_CHEST_SOURCE_EVENT,
    jobs::{JobError, JobRequest},
};
use sqlx::{Postgres, Transaction};

// Local defaults where the UI gives no schedule or reward amounts.
const CONSIGN_SECONDS: i64 = 30 * 60;
/// Trades that pay this many stones also bring one ticket for job equipment.
/// The help of the client only says that tickets come with successful trades.
const STONES_PER_TICKET: i16 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Trade {
    Open,
    Invest(u16),
    Collect,
    Start(u16),
    Deliver(u16),
}

pub(super) fn plan(
    request: &JobRequest,
    job: i16,
    career: &Career,
    npc: Option<u32>,
    cart: bool,
    safe: bool,
) -> Result<Trade, JobError> {
    use JobRequest::*;
    let boxes = career.boxes;
    let town = match (job, npc) {
        (1, Some(id @ 35148..=35152)) => Some(id - 35148),
        (2, Some(id @ 35153..=35157)) => Some(id - 35153),
        _ => None,
    };
    match request {
        StartTargetTrade { .. } if boxes == 0 => Err(JobError::NoSpecialBoxes),
        FinishTargetTrade { .. } if !career.target_trade => Err(JobError::NoTargetTrade),
        SettleInvestment { .. } if town.is_none() => Err(JobError::NothingToSettle),
        OpenInvestment { .. } | Invest { .. } if town.is_none() => Err(JobError::InvestmentClosed),
        _ if town.is_none() || career.alias.is_none() => Err(JobError::InvalidOperation),
        FinishTargetTrade { .. } if town == Some(4) && cart && boxes > 0 => Ok(Trade::Deliver(boxes)),
        _ if career.target_trade => Err(JobError::TradeUnfinished),
        StartTargetTrade { .. } if town != Some(4) && career.rank >= 2 && cart && !safe => Ok(Trade::Start(boxes)),
        OpenInvestment { .. } => Ok(Trade::Open),
        // The prompt confirms all boxes. The extra byte never names an ordinary bag item.
        Invest { .. } if boxes > 0 => Ok(Trade::Invest(boxes)),
        Invest { .. } => Err(JobError::NoSpecialBoxes),
        SettleInvestment { .. } => Ok(Trade::Collect),
        _ => Err(JobError::InvalidOperation),
    }
}

impl Trade {
    pub(super) fn target(self) -> bool {
        matches!(self, Self::Start(_) | Self::Deliver(_))
    }
    pub(super) fn consumes(self) -> bool {
        matches!(self, Self::Invest(_) | Self::Deliver(_))
    }
    pub(super) fn pays(self) -> bool {
        matches!(self, Self::Collect | Self::Deliver(_))
    }

    pub(super) async fn apply(self, tx: &mut Transaction<'_, Postgres>, actor: Actor) -> Result<Outcome, sqlx::Error> {
        use JobError::*;
        let id = actor.character as i32;
        let (boxes, active, invested, due, now, rank): (i16, bool, i16, i64, i64, i16) = sqlx::query_as(
            "SELECT c.specialty_boxes, c.job_target_trade, c.job_consign_count, c.job_consign_due,
             floor(extract(epoch FROM now()))::bigint, j.rank FROM characters c
             JOIN character_jobs j ON j.character_id=c.id WHERE c.id=$1 FOR UPDATE OF c,j",
        )
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;
        if invested > 0 && self != Self::Collect {
            return Ok(Outcome::Refused(TradeUnfinished));
        }
        if active != matches!(self, Self::Deliver(_)) {
            return Ok(Outcome::Refused(if active { TradeUnfinished } else { NoTargetTrade }));
        }
        match self {
            Self::Open => return Ok(Outcome::Stored),
            Self::Collect if invested == 0 => return Ok(Outcome::Refused(NothingToSettle)),
            Self::Collect if due > now => return Ok(Outcome::Refused(TradeUnfinished)),
            Self::Start(_) if rank < 2 => return Ok(Outcome::Refused(InvalidOperation)),
            Self::Invest(n) | Self::Start(n) | Self::Deliver(n) if n == 0 || n != boxes as u16 => {
                return Ok(Outcome::Reload)
            },
            _ => {},
        }
        let (remaining, consigned, deadline, payout) = match self {
            Self::Open => unreachable!(),
            Self::Start(_) => (boxes, 0, 0, 0),
            Self::Invest(_) => (0, boxes, now + CONSIGN_SECONDS, 0),
            Self::Collect => (boxes, 0, 0, invested),
            Self::Deliver(_) => (0, 0, 0, boxes * 2),
        };
        sqlx::query(
            "UPDATE characters SET specialty_boxes=$2, job_target_trade=$3,
            job_consign_count=$4, job_consign_due=$5 WHERE id=$1",
        )
        .bind(id)
        .bind(remaining)
        .bind(matches!(self, Self::Start(_)))
        .bind(consigned)
        .bind(deadline)
        .execute(&mut **tx)
        .await?;
        let (item, code) = match actor.job {
            1 => (35025, "ITEM_TRADE_BLUESTONE"),
            2 => (35026, "ITEM_TRADE_BLACKSTONE"),
            _ => return Ok(Outcome::Refused(NoJob)),
        };
        // Stone stacks are limited to 50. The account chest can deliver them
        // even with a full backpack or a lost reply after COMMIT.
        let stones = (0..payout).step_by(50).map(|offset| (item, code, (payout - offset).min(50)));
        let tickets = payout / STONES_PER_TICKET;
        let tickets = (0..tickets).step_by(50).map(|offset| (35027, TICKET, (tickets - offset).min(50)));
        for (item, code, amount) in stones.chain(tickets) {
            sqlx::query(
                "INSERT INTO account_item_chest(user_id,item_ref_id,item_code,amount,source_type)
                VALUES($1,$2,$3,$4,$5)",
            )
            .bind(actor.account)
            .bind(item)
            .bind(code)
            .bind(i32::from(amount))
            .bind(ITEM_CHEST_SOURCE_EVENT as i32)
            .execute(&mut **tx)
            .await?;
        }
        Ok(Outcome::Stored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_must_load_at_an_origin_and_deliver_only_in_hotan() {
        use JobRequest::*;
        let start = StartTargetTrade { npc: 1 };
        let finish = FinishTargetTrade { npc: 1 };
        for (job, first) in [(1, 35148), (2, 35153)] {
            let mut c = Career {
                boxes: 10,
                alias: Some("Worker".into()),
                rank: 2,
                ..Career::default()
            };
            for npc in first..first + 4 {
                assert_eq!(plan(&start, job, &c, Some(npc), true, false), Ok(Trade::Start(10)));
                assert!(plan(&start, job, &c, Some(npc), false, false).is_err());
                assert!(plan(&start, job, &c, Some(npc), true, true).is_err());
                assert!(plan(&start, 3 - job, &c, Some(npc), true, false).is_err());
            }
            let hotan = Some(first + 4);
            assert!(plan(&start, job, &c, hotan, true, false).is_err());
            c.rank = 1;
            assert!(plan(&start, job, &c, Some(first), true, false).is_err());
            c.rank = 2;
            c.target_trade = true;
            assert!(plan(&start, job, &c, Some(first), true, false).is_err());
            assert!(plan(&finish, job, &c, Some(first), true, false).is_err());
            assert!(plan(&finish, job, &c, hotan, false, false).is_err());
            assert_eq!(plan(&finish, job, &c, hotan, true, false), Ok(Trade::Deliver(10)));
        }
    }

    #[tokio::test]
    #[ignore = "temporary tables on a migrated PostgreSQL database"]
    async fn trade_contracts_survive_reload_and_pay_once() -> Result<(), sqlx::Error> {
        use crate::game::jobs::store::{self, Write};
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (LIKE public.characters INCLUDING ALL);
            CREATE TEMP TABLE user_servers (LIKE public.user_servers INCLUDING ALL);
            CREATE TEMP TABLE character_jobs (LIKE public.character_jobs INCLUDING ALL);
            CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING ALL);
            INSERT INTO characters(id,user_id,server_id,charname,character_type,scale,specialty_boxes)
                VALUES(1,1,1,'One',1907,34,28),(2,2,1,'Two',1907,34,12);
            INSERT INTO character_jobs(character_id,server_id,alias,rank) VALUES(1,1,'Trader',2),(2,1,'Rogue',2);
            INSERT INTO user_servers(user_id,server_id,job) VALUES(1,1,1),(2,1,2);",
        )
        .execute(&pool)
        .await?;
        let actor = |id: i32| Actor {
            account: id,
            character: id as u32,
            job: id as i16,
            gold: 0,
        };
        let run = |id, trade| {
            let pool = pool.clone();
            async move { store::commit(&pool, actor(id), &Write::Trade(trade)).await }
        };
        assert_eq!(run(1, Trade::Start(27)).await, Outcome::Reload);
        assert_eq!(run(1, Trade::Start(28)).await, Outcome::Stored);
        assert!(store::load(&pool, 1).await?.target_trade);
        assert_ne!(run(1, Trade::Invest(28)).await, Outcome::Stored);
        assert_eq!(run(1, Trade::Deliver(28)).await, Outcome::Stored);
        assert_ne!(run(1, Trade::Deliver(28)).await, Outcome::Stored);
        let after = store::load(&pool, 1).await?;
        assert!(!after.target_trade && after.boxes == 0);
        assert_eq!(run(2, Trade::Open).await, Outcome::Stored);
        assert_eq!(run(2, Trade::Invest(12)).await, Outcome::Stored);
        assert_eq!(store::load(&pool, 2).await?.boxes, 0);
        assert_ne!(run(2, Trade::Collect).await, Outcome::Stored);
        assert_ne!(run(2, Trade::Invest(12)).await, Outcome::Stored);
        sqlx::query("UPDATE characters SET job_consign_due=1 WHERE id=2")
            .execute(&pool)
            .await?;
        assert_eq!(run(2, Trade::Collect).await, Outcome::Stored);
        assert_ne!(run(2, Trade::Collect).await, Outcome::Stored);
        let rewards: Vec<(i32, i32, i32)> =
            sqlx::query_as("SELECT user_id,item_ref_id,amount FROM account_item_chest ORDER BY user_id,item_ref_id,amount")
                .fetch_all(&pool)
                .await?;
        assert_eq!(rewards, [(1, 35025, 6), (1, 35025, 50), (1, 35027, 5), (2, 35026, 12), (2, 35027, 1)]);
        Ok(())
    }
}
