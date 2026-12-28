//! 1.696 carries trade boxes in the specialty sack. A direct run seals
//! the sack until delivery or death. Consignments leave the sack at once.
use super::{
    store::{Actor, Outcome},
    Career,
};
use silkroad_protocol::{
    item_chest::ITEM_CHEST_SOURCE_EVENT,
    jobs::{JobError, JobRequest},
};
use sqlx::{Postgres, Transaction};

// The client tables define promotion gates, not reward prices.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub(crate) struct Rates {
    pub(super) threshold: i32,
    pub(super) countdown: i32,
    pub(crate) vehicles: i32,
    pub(crate) shield: i32,
    pub(crate) exposure: i32,
    pub(crate) wave: i32,
    pub(crate) factor: i32,
    pub(crate) double: i32,

    pub(super) drop: i32,
    pub(super) outfit_drop: i32,
    pub(super) consign_exp: i32,
    pub(super) consign_stones: i32,
    pub(super) consign_tickets: i32,
    pub(super) target_exp: i32,
    pub(super) target_stones: i32,
    pub(super) target_tickets: i32,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            threshold: 1000,
            countdown: 600,
            vehicles: 3,
            shield: 60,
            exposure: 120,
            wave: 60,
            factor: 24,
            double: 10,

            drop: 1,
            outfit_drop: 2,
            consign_exp: 4200,
            consign_stones: 1,
            consign_tickets: 10,
            target_exp: 8400,
            target_stones: 2,
            target_tickets: 100,
        }
    }
}
pub(super) static RATES: std::sync::OnceLock<Rates> = std::sync::OnceLock::new();
pub(crate) fn rates() -> Rates {
    let r = RATES.get().copied().unwrap_or_default();
    Rates {
        threshold: r.threshold.clamp(1, 1000),
        countdown: r.countdown.clamp(10, 600),
        vehicles: r.vehicles.clamp(2, 6),
        shield: r.shield.clamp(1, 600),
        exposure: r.exposure.clamp(1, 900),
        wave: r.wave.clamp(10, 600),
        factor: r.factor.clamp(1, 120),
        double: r.double.clamp(0, 100),

        drop: r.drop.clamp(0, 100),
        outfit_drop: r.outfit_drop.clamp(0, 100),
        consign_exp: r.consign_exp.clamp(0, 100000),
        consign_stones: r.consign_stones.clamp(0, 10),
        consign_tickets: r.consign_tickets.clamp(0, 100),
        target_exp: r.target_exp.clamp(0, 100000),
        target_stones: r.target_stones.clamp(0, 10),
        target_tickets: r.target_tickets.clamp(0, 100),
    }
}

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
    // Rusty routes Thief target runs to the Den buyer. He cannot
    // register a shipment, accept investments or settle consignments.
    if job == 2 && npc == Some(2177) {
        return match request {
            FinishTargetTrade { .. } if career.target_trade && career.alias.is_some() && boxes > 0 => {
                Ok(Trade::Deliver(boxes))
            },
            _ => Err(JobError::InvalidOperation),
        };
    }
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
        FinishTargetTrade { .. } if job == 1 && town == Some(4) && cart && boxes > 0 => Ok(Trade::Deliver(boxes)),
        _ if career.target_trade => Err(JobError::TradeUnfinished),
        StartTargetTrade { .. } if town != Some(4) && career.rank >= 2 && career.level >= 71 && (job == 2 || cart) && !safe => {
            Ok(Trade::Start(boxes))
        },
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

        let (boxes, active, invested, due, now, rank, server, run, level, exp, cap): (
            i16,
            bool,
            i32,
            i64,
            i64,
            i16,
            i32,
            Option<i64>,
            i16,
            i64,
            i16,
        ) = sqlx::query_as(
            "SELECT c.specialty_boxes, c.job_target_trade, c.job_consign_count, c.job_consign_due,
             floor(extract(epoch FROM now()))::bigint, j.rank, c.server_id, c.job_caravan_id,
             j.level, j.exp, c.level FROM characters c
             JOIN character_jobs j ON j.character_id=c.id WHERE c.id=$1 FOR UPDATE OF c,j",
        )
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;
        let rate = rates();
        let pending = if let Some(key) = run {
            Some(
                sqlx::query_as::<_, (String, i32, i32, i32)>(
                    "SELECT phase,exp_per_box,stones,ticket_percent FROM job_caravans
                 WHERE id=$1 AND server_id=$2 AND faction=$3",
                )
                .bind(key)
                .bind(server)
                .bind(actor.job)
                .fetch_one(&mut **tx)
                .await?,
            )
        } else {
            None
        };
        let loading = pending
            .as_ref()
            .is_some_and(|p| matches!(p.0.as_str(), "loading" | "waiting"));
        if invested > 0 && self != Self::Collect && !(loading && matches!(self, Self::Open | Self::Invest(_))) {
            return Ok(Outcome::Refused(SettlementPending));
        }
        if active != matches!(self, Self::Deliver(_)) {
            return Ok(Outcome::Refused(if active { TradeUnfinished } else { NoTargetTrade }));
        }
        let mut gain = None;
        match self {
            Self::Open | Self::Invest(_) => {
                // Serialize first registration and the last competing investments
                // even when no row for the faction exists yet.
                sqlx::query("SELECT pg_advisory_xact_lock($1,$2)")
                    .bind(server)
                    .bind(725330 + i32::from(actor.job))
                    .execute(&mut **tx)
                    .await?;
                let current = sqlx::query_as::<_, (i64, String, i32)>(
                    "SELECT id,phase,boxes FROM job_caravans WHERE server_id=$1 AND faction=$2
                     AND phase IN ('loading','waiting','moving') FOR UPDATE",
                )
                .bind(server)
                .bind(actor.job)
                .fetch_optional(&mut **tx)
                .await?;
                if current.as_ref().is_some_and(|r| r.1 == "moving") {
                    return Ok(Outcome::Refused(InvestmentClosed));
                }
                let Self::Invest(n) = self else {
                    return Ok(Outcome::Stored);
                };
                if n == 0 || n != boxes as u16 {
                    return Ok(Outcome::Reload);
                }
                if current
                    .as_ref()
                    .is_some_and(|r| r.2.checked_add(i32::from(boxes)).is_none())
                {
                    return Ok(Outcome::Refused(InvestmentClosed));
                }
                let key = if let Some((key, _, _)) = current {
                    // The row lock orders registration against the departure transaction.
                    // clock_timestamp() checks the deadline even after a lock wait.
                    let result = sqlx::query(
                        "UPDATE job_caravans SET boxes=boxes+$1 WHERE id=$2
                        AND (phase='loading' OR (phase='waiting' AND departure>extract(epoch FROM clock_timestamp())))",
                    )
                    .bind(i32::from(boxes))
                    .bind(key)
                    .execute(&mut **tx)
                    .await?;
                    if result.rows_affected() != 1 {
                        return Ok(Outcome::Refused(InvestmentClosed));
                    }
                    key
                } else {
                    sqlx::query_scalar(
                        "INSERT INTO job_caravans(server_id,faction,boxes,phase,exp_per_box,stones,ticket_percent)
                        VALUES($1,$2,$3,'loading',$4,$5,$6) RETURNING id",
                    )
                    .bind(server)
                    .bind(actor.job)
                    .bind(i32::from(boxes))
                    .bind(rate.consign_exp)
                    .bind(rate.consign_stones)
                    .bind(rate.consign_tickets)
                    .fetch_one(&mut **tx)
                    .await?
                };
                sqlx::query("UPDATE job_caravans SET phase='waiting',departure=$1,origin=$4,animals=LEAST(boxes,$5)::smallint WHERE id=$2 AND phase='loading' AND boxes>=$3")
                    .bind(now + i64::from(rate.countdown))
                    .bind(key)
                    .bind(rate.threshold)
                    .bind(rand::random_range(1i16..=4))
                    .bind(rate.vehicles)
                    .execute(&mut **tx)
                    .await?;
                // Legacy due remains positive for the existing balance constraint.
                // A linked batch can only be paid against an arrived caravan.
                sqlx::query("UPDATE characters SET specialty_boxes=0,job_consign_count=$2,job_caravan_id=$3,job_consign_due=1 WHERE id=$1")
                    .bind(id).bind(invested+i32::from(boxes)).bind(key).execute(&mut **tx).await?;
                return Ok(Outcome::Stored);
            },
            Self::Start(n) => {
                if rank < 2 || level < 71 || invested > 0 {
                    return Ok(Outcome::Refused(InvalidOperation));
                }
                if n == 0 || n != boxes as u16 {
                    return Ok(Outcome::Reload);
                }
                sqlx::query("UPDATE characters SET job_target_trade=true WHERE id=$1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await?;
                return Ok(Outcome::Stored);
            },
            Self::Deliver(n) if n == 0 || n != boxes as u16 => return Ok(Outcome::Reload),
            _ => {},
        }
        let (count, xp, multiplier, chance) = if self == Self::Collect {
            if invested == 0 {
                return Ok(Outcome::Refused(NothingToSettle));
            }
            match pending {
                Some((phase, xp, stones, chance)) if phase == "arrived" => (invested, xp, stones, chance),
                None if due <= now => (invested, 0, 1, 0),
                _ => return Ok(Outcome::Refused(ConsignmentInProgress)),
            }
        } else {
            (
                i32::from(boxes),
                rate.target_exp,
                rate.target_stones,
                rate.target_tickets,
            )
        };
        let delivered = count;
        if xp > 0 {
            let career = Career {
                level: level as u8,
                exp: exp as u64,
                rank: rank as u8,
                ..Default::default()
            };
            let Some(tables) = super::TABLES.get() else {
                return Ok(Outcome::Refused(InvalidOperation));
            };
            gain = tables.grow(&career, xp as u64 * delivered as u64, cap as u8);
            if let Some(g) = gain {
                sqlx::query("UPDATE character_jobs SET level=$2,exp=$3 WHERE character_id=$1")
                    .bind(id)
                    .bind(i16::from(g.after.0))
                    .bind(g.after.1 as i64)
                    .execute(&mut **tx)
                    .await?;
            }
        }
        sqlx::query(
            "UPDATE characters SET specialty_boxes=$2,job_target_trade=false,
            job_consign_count=0,job_consign_due=0,job_caravan_id=NULL WHERE id=$1",
        )
        .bind(id)
        .bind(if self == Self::Collect { boxes } else { 0 })
        .execute(&mut **tx)
        .await?;
        let tickets = (0..delivered).filter(|_| rand::random_range(0..100) < chance).count() as i32;
        let (item, code) = match actor.job {
            1 => (35025, "ITEM_TRADE_BLUESTONE"),
            2 => (35026, "ITEM_TRADE_BLACKSTONE"),
            _ => return Ok(Outcome::Refused(NoJob)),
        };
        for (reference, name, total) in [
            (item, code, i64::from(delivered) * i64::from(multiplier)),
            (35027, super::tickets::TICKET, i64::from(tickets)),
        ] {
            for offset in (0..total).step_by(50) {
                sqlx::query(
                    "INSERT INTO account_item_chest(user_id,item_ref_id,item_code,amount,source_type)
                    VALUES($1,$2,$3,$4,$5)",
                )
                .bind(actor.account)
                .bind(reference)
                .bind(name)
                .bind((total - offset).min(50) as i32)
                .bind(ITEM_CHEST_SOURCE_EVENT as i32)
                .execute(&mut **tx)
                .await?;
            }
        }
        Ok(gain.map_or(Outcome::Stored, Outcome::Paid))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_deliveries_require_the_right_buyer_and_vehicle() {
        use JobRequest::*;
        let start = StartTargetTrade { npc: 1 };
        let finish = FinishTargetTrade { npc: 1 };
        for (job, first) in [(1, 35148), (2, 35153)] {
            let mut c = Career {
                boxes: 10,
                level: 71,
                alias: Some("Worker".into()),
                rank: 2,
                ..Career::default()
            };
            for npc in first..first + 4 {
                assert_eq!(plan(&start, job, &c, Some(npc), true, false), Ok(Trade::Start(10)));
                assert_eq!(plan(&start, job, &c, Some(npc), false, false).is_ok(), job == 2);
                assert!(plan(&start, job, &c, Some(npc), true, true).is_err());
                assert!(plan(&start, 3 - job, &c, Some(npc), true, false).is_err());
            }
            let hotan = Some(first + 4);
            assert!(plan(&start, job, &c, hotan, true, false).is_err());
            c.level = 70;
            assert!(plan(&start, job, &c, Some(first), true, false).is_err());
            c.level = 71;
            c.rank = 1;
            assert!(plan(&start, job, &c, Some(first), true, false).is_err());
            c.rank = 2;
            c.target_trade = true;
            assert!(plan(&start, job, &c, Some(first), true, false).is_err());
            assert!(plan(&finish, job, &c, Some(first), true, false).is_err());
            assert!(plan(&finish, job, &c, hotan, false, false).is_err());
            let den = Some(2177);
            assert_eq!(plan(&finish, job, &c, hotan, true, false).is_ok(), job == 1);
            assert_eq!(plan(&finish, job, &c, den, true, false).is_ok(), job == 2);
            assert_eq!(plan(&finish, job, &c, den, false, false).is_ok(), job == 2);
            assert!(plan(&start, job, &c, den, true, false).is_err());
        }
    }

    #[tokio::test]
    #[ignore = "temporary tables on a migrated PostgreSQL database"]
    async fn trade_contracts_survive_reload_and_pay_once() -> Result<(), sqlx::Error> {
        use crate::game::jobs::store::{self, Write};
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        crate::world::WorldData::load_data_from(&media).unwrap();
        use crate::world::WorldData;
        // Retired catalog, used only to verify reimbursement for existing goods.
        let old = (0..16)
            .flat_map(|tab| (0..100).filter_map(move |slot| WorldData::get_npc_shop_item(42909, tab, slot)))
            .find(|offer| offer.item_id == 43109)
            .unwrap();
        assert_eq!((old.gold, old.units, old.tokens.is_empty()), (10000, 1, true));
        for id in [35_025, 35_026, 35_027] {
            assert_eq!(WorldData::items().find_id(id).unwrap().max_stack_size, 50);
        }
        for id in [35_161, 35_748] {
            let model = WorldData::characters().find_id(id).unwrap();
            assert!(model.hp > 0 && model.walk_speed > 0 && model.common.service);
        }
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (LIKE public.characters INCLUDING ALL);
            CREATE TEMP TABLE job_caravans (LIKE public.job_caravans INCLUDING ALL);
            CREATE TEMP TABLE job_caravan_carts (LIKE public.job_caravan_carts INCLUDING ALL);
            CREATE TEMP TABLE user_servers (LIKE public.user_servers INCLUDING ALL);
            CREATE TEMP TABLE character_jobs (LIKE public.character_jobs INCLUDING ALL);
            CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING ALL);
            INSERT INTO characters(id,user_id,server_id,charname,character_type,scale,specialty_boxes)
                VALUES(1,1,1,'One',1907,34,60),(2,2,1,'Two',1907,34,12),(3,3,1,'Three',1907,34,28);
            UPDATE characters SET level=100;
            INSERT INTO character_jobs(character_id,server_id,alias,rank) VALUES(1,1,'Trader',2),(2,1,'Rogue',2),(3,1,'Other',2);
            UPDATE character_jobs SET level=71 WHERE character_id=1;
            INSERT INTO user_servers(user_id,server_id,job) VALUES(1,1,1),(2,1,2),(3,1,2);",
        )
        .execute(&pool)
        .await?;
        let actor = |id: i32| Actor {
            account: id,
            character: id as u32,
            job: if id == 1 { 1 } else { 2 },
            gold: 0,
        };
        let run = |id, trade| {
            let pool = pool.clone();
            async move { store::commit(&pool, actor(id), &Write::Trade(trade)).await }
        };
        assert_eq!(run(1, Trade::Start(27)).await, Outcome::Reload);
        assert_eq!(run(1, Trade::Start(60)).await, Outcome::Stored);
        assert!(store::load(&pool, 1).await?.target_trade);
        assert!(matches!(run(1, Trade::Invest(60)).await, Outcome::Refused(_)));
        let paid = run(1, Trade::Deliver(60)).await;
        let expected = super::super::TABLES
            .get()
            .unwrap()
            .grow(
                &Career {
                    level: 71,
                    rank: 2,
                    ..Default::default()
                },
                504000,
                100,
            )
            .unwrap();
        assert_eq!(paid, Outcome::Paid(expected));
        assert!(matches!(run(1, Trade::Deliver(60)).await, Outcome::Refused(_)));
        let after = store::load(&pool, 1).await?;
        assert_eq!((after.level, after.exp), expected.after);
        assert!(!after.target_trade && after.boxes == 0);
        assert_eq!(run(2, Trade::Open).await, Outcome::Stored);
        assert_eq!(run(2, Trade::Invest(12)).await, Outcome::Stored);
        assert_eq!(store::load(&pool, 2).await?.boxes, 0);
        assert_eq!(
            run(2, Trade::Collect).await,
            Outcome::Refused(JobError::ConsignmentInProgress)
        );
        assert_eq!(run(3, Trade::Invest(28)).await, Outcome::Stored);
        // Fill to the real threshold with repeated deposits and keep the
        // announcement, origin and scheduled departure stable after crossing.
        for _ in 0..16 {
            sqlx::query("UPDATE characters SET specialty_boxes=60 WHERE id=3")
                .execute(&pool)
                .await?;
            assert_eq!(run(3, Trade::Invest(60)).await, Outcome::Stored);
        }
        let departure = || {
            sqlx::query_as::<_, (i64, i16)>("SELECT departure,origin FROM job_caravans WHERE phase='waiting'")
                .fetch_one(&pool)
        };
        let announced = departure().await?;
        sqlx::query("UPDATE characters SET specialty_boxes=1 WHERE id=3")
            .execute(&pool)
            .await?;
        assert_eq!(run(3, Trade::Invest(1)).await, Outcome::Stored);
        assert_eq!(departure().await?, announced);
        assert_eq!(run(2, Trade::Open).await, Outcome::Stored);
        let (id, n, phase): (i64, i32, String) = sqlx::query_as("SELECT id,boxes,phase FROM job_caravans")
            .fetch_one(&pool)
            .await?;
        assert_eq!((n, phase.as_str()), (1001, "waiting"));
        use super::super::caravans::test_trip;
        test_trip(&pool, id, false).await?;
        sqlx::query("UPDATE job_caravans SET ticket_percent=100;")
            .execute(&pool)
            .await?;
        sqlx::query("UPDATE characters SET specialty_boxes=5 WHERE id=2")
            .execute(&pool)
            .await?;
        assert!(matches!(run(2, Trade::Collect).await, Outcome::Paid(_)));
        assert_eq!(
            run(2, Trade::Collect).await,
            Outcome::Refused(JobError::NothingToSettle)
        );
        assert_eq!(store::load(&pool, 2).await?.boxes, 5);
        assert!(matches!(run(3, Trade::Collect).await, Outcome::Paid(_)));
        let rewards: Vec<(i32, i32, i32)> = sqlx::query_as(
            "SELECT user_id,item_ref_id,sum(amount)::int FROM account_item_chest GROUP BY user_id,item_ref_id ORDER BY user_id,item_ref_id",
        )
        .fetch_all(&pool)
        .await?;
        assert_eq!(
            rewards,
            [
                (1, 35025, 120),
                (1, 35027, 60),
                (2, 35026, 11),
                (2, 35027, 11),
                (3, 35026, 986),
                (3, 35027, 986)
            ]
        );
        sqlx::query("UPDATE characters SET specialty_boxes=40 WHERE id=1")
            .execute(&pool)
            .await?;
        assert_eq!(run(1, Trade::Invest(40)).await, Outcome::Stored);
        for _ in 0..16 {
            sqlx::query("UPDATE characters SET specialty_boxes=60 WHERE id=1")
                .execute(&pool)
                .await?;
            assert_eq!(run(1, Trade::Invest(60)).await, Outcome::Stored);
        }
        let lost: i64 = sqlx::query_scalar("SELECT id FROM job_caravans WHERE faction=1")
            .fetch_one(&pool)
            .await?;
        test_trip(&pool, lost, true).await?;
        assert_eq!(
            run(1, Trade::Collect).await,
            Outcome::Refused(JobError::NothingToSettle)
        );
        sqlx::query("UPDATE characters SET job_consign_count=7,job_consign_due=1 WHERE id=1")
            .execute(&pool)
            .await?;
        assert_eq!(run(1, Trade::Collect).await, Outcome::Stored);
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT sum(amount) FROM account_item_chest WHERE user_id=1 AND item_ref_id=35025"
            )
            .fetch_one(&pool)
            .await?,
            127
        );
        Ok(())
    }
}
