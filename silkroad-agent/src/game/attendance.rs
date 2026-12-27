use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use chrono::{Datelike, NaiveDate, Utc};
use silkroad_game_base::SpawningState;
use silkroad_protocol::attendance::{AttendanceGift, AttendanceRequest, AttendanceResponse};
use silkroad_protocol::item_chest::{ItemChestNotify, ITEM_CHEST_SOURCE_EVENT};
use silkroad_protocol::spawn::AttendanceEventEntry;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(crate) mod rewards;
pub(crate) use rewards::load;
use rewards::{Rotation, DAYS};

pub(crate) fn active_events(today: NaiveDate) -> Vec<AttendanceEventEntry> {
    let cycle = Rotation::on(today);
    DAYS.iter()
        .enumerate()
        .filter_map(|(index, &required_days)| {
            let reward = cycle.reward(index)?;
            Some(AttendanceEventEntry {
                id: cycle.id(index),
                required_days,
                active: 1,
                kind: 0,
                start_date: cycle.start.to_string(),
                end_date: cycle.end.to_string(),
                name_key: reward.name.clone(),
                icon_path: reward.icon.clone(),
            })
        })
        .collect()
}

enum AttendanceOutcome {
    Response(AttendanceResponse),
    ClaimedGift {
        gift_id: i32,
        item_ref_id: u32,
        amount: u16,
    },
}

type AttendanceQuery = Receiver<Result<AttendanceOutcome, sqlx::Error>>;

#[derive(Resource, Default)]
pub(crate) struct PendingAttendance(Vec<(Entity, AttendanceRequest, AttendanceQuery)>);

// 1.696 ea7330 passes the event ID, not a page number. ea5b10 numbers
// the choices within that event from 1. The final milestone offers two variants.
async fn check_in(pool: &sqlx::PgPool, user: i32, today: NaiveDate) -> Result<u8, sqlx::Error> {
    let cycle = Rotation::on(today);
    if cycle.reward(0).is_none() {
        return Ok(3);
    }
    let mut tx = pool.begin().await?;
    let insert =
        sqlx::query("INSERT INTO account_attendance (user_id, attended_on) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(user)
            .bind(today)
            .execute(&mut *tx)
            .await?;
    if insert.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(2);
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account_attendance WHERE user_id=$1 AND attended_on BETWEEN $2 AND $3",
    )
    .bind(user)
    .bind(cycle.start)
    .bind(today)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(index) = DAYS.iter().position(|&day| i64::from(day) == count) {
        let reward = cycle.reward(index).unwrap();
        let id = reward.ref_id;
        sqlx::query(
            "INSERT INTO account_attendance_gifts (user_id, day_number, item_code, item_ref_id, amount, earned_on)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(user)
        .bind(count as i16)
        .bind(&reward.code)
        .bind(id as i32)
        .bind(reward.amount as i16)
        .bind(today)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(1)
}

async fn available(pool: &sqlx::PgPool, user: i32, today: NaiveDate) -> Result<Vec<u32>, sqlx::Error> {
    let cycle = Rotation::on(today);
    let rows: Vec<(i16, String, i32, i16)> = sqlx::query_as(
        "SELECT day_number,item_code,item_ref_id,amount FROM account_attendance_gifts
         WHERE user_id=$1 AND claimed_at IS NULL AND earned_on BETWEEN $2 AND $3",
    )
    .bind(user)
    .bind(cycle.start)
    .bind(today)
    .fetch_all(pool)
    .await?;
    Ok(DAYS
        .iter()
        .enumerate()
        .filter_map(|(index, &day)| {
            let reward = cycle.reward(index)?;
            rows.iter()
                .any(|(n, code, id, amount)| {
                    *n as u32 == day
                        && code == &reward.code
                        && *id == reward.ref_id as i32
                        && *amount == reward.amount as i16
                })
                .then(|| cycle.id(index))
        })
        .collect())
}

async fn reward_request(
    pool: &sqlx::PgPool,
    user: i32,
    today: NaiveDate,
    id: u32,
    selection: Option<u32>,
) -> Result<AttendanceOutcome, sqlx::Error> {
    let denied = || AttendanceOutcome::Response(AttendanceResponse::GiftResult { result: 3 });
    let empty = || AttendanceOutcome::Response(AttendanceResponse::GiftList { gifts: vec![] });
    let cycle = Rotation::on(today);
    let Some((index, choices)) = DAYS
        .iter()
        .enumerate()
        .find(|(i, _)| cycle.id(*i) == id)
        .and_then(|(i, _)| cycle.choices(i).map(|r| (i, r)))
    else {
        return Ok(if selection.is_some() { denied() } else { empty() });
    };
    let mut tx = pool.begin().await?;
    // The first option identifies the earned group until the player selects one.
    let reward = &choices[0];
    // Lock the earned row instead of indexing a shrinking list of unclaimed gifts.
    let row: Option<(i32, i32, i16)> = sqlx::query_as(
        "SELECT id,item_ref_id,amount FROM account_attendance_gifts
         WHERE user_id=$1 AND day_number=$2 AND item_code=$3 AND earned_on BETWEEN $4 AND $5
         AND claimed_at IS NULL AND amount>0 ORDER BY id LIMIT 1 FOR UPDATE",
    )
    .bind(user)
    .bind(DAYS[index] as i16)
    .bind(&reward.code)
    .bind(cycle.start)
    .bind(today)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((gift_id, _, _)) =
        row.filter(|&(_, id, amount)| id == reward.ref_id as i32 && amount == reward.amount as i16)
    else {
        tx.rollback().await?;
        return Ok(if selection.is_some() { denied() } else { empty() });
    };
    let Some(selection) = selection else {
        tx.commit().await?;
        let gifts = choices
            .iter()
            .map(|item| AttendanceGift {
                name: item.code.clone(),
                value: u32::from(item.amount),
            })
            .collect();
        return Ok(AttendanceOutcome::Response(AttendanceResponse::GiftList { gifts }));
    };
    let Some(reward) = selection.checked_sub(1).and_then(|i| choices.get(i as usize)) else {
        tx.rollback().await?;
        return Ok(denied());
    };
    let item_ref_id = reward.ref_id as i32;
    let amount = reward.amount as i16;
    sqlx::query(
        "UPDATE account_attendance_gifts SET claimed_at=NOW(), item_code=$3,item_ref_id=$4,amount=$5
         WHERE id=$1 AND user_id=$2",
    )
    .bind(gift_id)
    .bind(user)
    .bind(&reward.code)
    .bind(item_ref_id)
    .bind(amount)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO account_item_chest (user_id,item_ref_id,item_code,amount,source_type)
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(user)
    .bind(item_ref_id)
    .bind(&reward.code)
    .bind(i32::from(amount))
    .bind(ITEM_CHEST_SOURCE_EVENT as i32)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(AttendanceOutcome::ClaimedGift {
        gift_id,
        item_ref_id: item_ref_id as u32,
        amount: amount as u16,
    })
}

fn calendar(today: NaiveDate, dates: Vec<NaiveDate>) -> AttendanceResponse {
    // Keep every month of the current year through this month in calendar order.
    let mut months = vec![0u32; today.month() as usize];
    for date in dates {
        if date.year() == today.year() && date <= today {
            months[date.month0() as usize] |= 1 << date.day0();
        }
    }
    AttendanceResponse::Calendar {
        first_year: today.year() as u32,
        first_month: 1,
        months,
    }
}

pub(crate) fn input(
    mut requests: MessageReader<PlayerInputEvent<AttendanceRequest>>,
    players: Query<&Player>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut pending: ResMut<PendingAttendance>,
) {
    for event in requests.read() {
        let Ok(player) = players.get(event.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        if pending.0.iter().filter(|(e, ..)| *e == event.player).count() >= 8 {
            continue;
        }
        let pool = (*pool).clone();
        let user = player.user.id as i32;
        let request = event.input;
        let rx = tasks.create_task(handle(pool, user, request));
        pending.0.push((event.player, request, rx));
    }
}

async fn handle(pool: sqlx::PgPool, user: i32, request: AttendanceRequest) -> Result<AttendanceOutcome, sqlx::Error> {
    let today = Utc::now().date_naive();
    match request {
        AttendanceRequest::Calendar => {
            let first = today.with_ordinal(1).expect("January 1st exists");
            let days = sqlx::query_scalar(
                "SELECT attended_on FROM account_attendance WHERE user_id = $1 AND attended_on BETWEEN $2 AND $3",
            )
            .bind(user)
            .bind(first)
            .bind(today)
            .fetch_all(&pool)
            .await?;
            Ok(AttendanceOutcome::Response(calendar(today, days)))
        },
        AttendanceRequest::Rewards => {
            let items = available(&pool, user, today).await?;
            Ok(AttendanceOutcome::Response(AttendanceResponse::Rewards { items }))
        },
        AttendanceRequest::CheckIn => {
            let result = check_in(&pool, user, today).await?;
            Ok(AttendanceOutcome::Response(AttendanceResponse::CheckIn { result }))
        },
        AttendanceRequest::GiftList { page: id } => reward_request(&pool, user, today, id, None).await,
        AttendanceRequest::ClaimGift { gift, selection } => {
            reward_request(&pool, user, today, gift, Some(selection)).await
        },
    }
}

pub(crate) fn finish(mut pending: ResMut<PendingAttendance>, players: Query<(&Client, &Player)>) {
    pending.0.retain_mut(|(entity, request, operation)| {
        let Ok((client, player)) = players.get(*entity) else {
            return false;
        };
        match operation.try_recv() {
            Ok(Ok(AttendanceOutcome::Response(packet))) => client.send(packet),
            Ok(Ok(AttendanceOutcome::ClaimedGift {
                gift_id,
                item_ref_id,
                amount,
            })) => {
                tracing::info!(
                    user_id = player.user.id,
                    gift_id,
                    item_ref_id,
                    amount,
                    "Delivered attendance gift into HUD item chest"
                );
                client.send(AttendanceResponse::GiftResult { result: 1 });
                client.send(ItemChestNotify);
            },
            Ok(Err(error)) => {
                tracing::warn!(%error, "Attendance database request failed");
                // Release the official client's pending modal even if the transaction failed.
                match request {
                    AttendanceRequest::ClaimGift { .. } => client.send(AttendanceResponse::GiftResult { result: 3 }),
                    AttendanceRequest::CheckIn => client.send(AttendanceResponse::CheckIn { result: 3 }),
                    AttendanceRequest::GiftList { .. } => client.send(AttendanceResponse::GiftList { gifts: vec![] }),
                    _ => {},
                }
            },
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => {},
        }
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_local_pack() {
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        load(&media, crate::world::packed_test_items());
    }

    #[test]
    fn calendar_months_have_separate_events() {
        for (year, month, days) in [(2027, 2, 28), (2028, 2, 29), (2026, 12, 31), (2027, 4, 30)] {
            let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
            let last = NaiveDate::from_ymd_opt(year, month, days).unwrap();
            let cycle = Rotation::on(last);
            assert_eq!((cycle.start, cycle.end), (first, last));
            assert_eq!(Rotation::on(first).id(6), cycle.id(6));
            assert_ne!(Rotation::on(last.succ_opt().unwrap()).id(0), cycle.id(0));
        }
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn monthly_packed_catalog() {
        load_local_pack();
        let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut previous = vec![];
        for n in 0..24 {
            let cycle = Rotation::on(start + chrono::Months::new(n));
            let events = active_events(cycle.start);
            assert_eq!(events.len(), 7);
            let mut codes = vec![];
            for (i, event) in events.iter().enumerate() {
                let choices = cycle.choices(i).unwrap();
                assert_eq!(choices.len(), if i == 6 { 2 } else { 1 });
                assert_eq!(event.required_days, DAYS[i]);
                assert_eq!(event.id, cycle.id(i));
                assert_eq!(event.start_date, cycle.start.to_string());
                assert_eq!(event.end_date, cycle.end.to_string());
                for item in choices {
                    let data = crate::world::packed_test_items().find_id(item.ref_id).unwrap();
                    assert_eq!(data.common.id, item.code);
                    assert!(crate::comp::inventory::PlayerInventory::uses_equipment_data(data).is_some());
                    if i == 0 || i == 2 {
                        assert!(data.linked_skill.is_some());
                    }
                    if n < 2 {
                        println!("{} day {} {} x{}", cycle.start, DAYS[i], item.code, item.amount);
                    }
                }
                if matches!(i, 3 | 5 | 6) {
                    codes.push(&choices[0].code);
                }
            }
            assert!(previous.iter().zip(&codes).all(|(old, new)| old != new));
            previous = codes;
        }
    }

    #[tokio::test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 and DATABASE_URL, single connection with temporary tables"]
    async fn monthly_check_ins_and_claims() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "SET search_path TO pg_temp;
            CREATE TEMP TABLE account_attendance (LIKE public.account_attendance INCLUDING INDEXES);
            CREATE TEMP TABLE account_attendance_gifts (LIKE public.account_attendance_gifts EXCLUDING DEFAULTS);
            ALTER TABLE account_attendance_gifts ALTER COLUMN id ADD GENERATED ALWAYS AS IDENTITY;
            CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING DEFAULTS);
            ALTER TABLE account_item_chest ALTER COLUMN id DROP DEFAULT;
            ALTER TABLE account_item_chest ALTER COLUMN id ADD GENERATED ALWAYS AS IDENTITY;",
        )
        .execute(&pool)
        .await?;
        load_local_pack();
        let cycle = Rotation::on(NaiveDate::from_ymd_opt(2028, 2, 29).unwrap());
        let today = cycle.end;
        for i in 0..29 {
            let d = cycle.start + chrono::Days::new(i);
            assert_eq!(check_in(&pool, 11, d).await?, 1);
            assert_eq!(check_in(&pool, 11, d).await?, 2);
            let expected: Vec<_> = DAYS
                .iter()
                .enumerate()
                .filter(|(_, day)| **day <= i as u32 + 1)
                .map(|(i, _)| cycle.id(i))
                .collect();
            assert_eq!(available(&pool, 11, d).await?, expected);
        }
        use AttendanceOutcome::{ClaimedGift, Response};
        let last = cycle.id(6);
        let next = today.succ_opt().unwrap();
        for (user, id, choice) in [
            (11, 0, 1),
            (11, Rotation::on(next).id(0), 1),
            (12, last, 1),
            (11, last, 0),
            (11, last, 3),
            (11, cycle.id(0), 2),
        ] {
            assert!(matches!(
                reward_request(&pool, user, today, id, Some(choice)).await?,
                Response(AttendanceResponse::GiftResult { result: 3 })
            ));
        }
        sqlx::query("ALTER TABLE account_item_chest ADD CONSTRAINT refuse CHECK (amount < 0)")
            .execute(&pool)
            .await?;
        assert!(reward_request(&pool, 11, today, last, Some(1)).await.is_err());
        sqlx::query("ALTER TABLE account_item_chest DROP CONSTRAINT refuse")
            .execute(&pool)
            .await?;
        for index in [6, 4, 1, 2, 5, 3, 0] {
            let id = cycle.id(index);
            let choices = cycle.choices(index).unwrap();
            let reward = choices.last().unwrap();
            let Response(AttendanceResponse::GiftList { gifts }) = reward_request(&pool, 11, today, id, None).await?
            else {
                panic!("missing list")
            };
            assert_eq!(
                (gifts.len(), &gifts.last().unwrap().name, gifts.last().unwrap().value),
                (choices.len(), &reward.code, reward.amount as u32)
            );
            assert!(matches!(
                reward_request(&pool, 11, today, id, Some(choices.len() as u32)).await?,
                ClaimedGift { .. }
            ));
            assert!(matches!(
                reward_request(&pool, 11, today, id, Some(1)).await?,
                Response(AttendanceResponse::GiftResult { result: 3 })
            ));
            assert!(!available(&pool, 11, today).await?.contains(&id));
        }
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM account_item_chest WHERE user_id=11")
                .fetch_one(&pool)
                .await?,
            7
        );
        // The second choice must be the exact variant recorded and delivered.
        let chosen = &cycle.choices(6).unwrap()[1];
        let sent: (String, i32, i32) = sqlx::query_as(
            "SELECT c.item_code,c.item_ref_id,c.amount FROM account_item_chest c
             JOIN account_attendance_gifts g USING(user_id,item_code,item_ref_id,amount)
             WHERE c.user_id=11 AND g.day_number=28 AND g.claimed_at IS NOT NULL",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(sent, (chosen.code.clone(), chosen.ref_id as i32, 1));
        // A missed date never resets progress. A new month always does.
        for day in [0, 12, 27] {
            assert_eq!(check_in(&pool, 12, cycle.start + chrono::Days::new(day)).await?, 1);
        }
        assert_eq!(available(&pool, 12, today).await?, vec![cycle.id(0), cycle.id(1)]);
        assert!(available(&pool, 12, next).await?.is_empty());
        assert!(matches!(
            reward_request(&pool, 12, next, cycle.id(0), Some(1)).await?,
            Response(AttendanceResponse::GiftResult { result: 3 })
        ));
        assert_eq!(check_in(&pool, 11, next).await?, 1);
        assert_eq!(available(&pool, 11, next).await?, vec![Rotation::on(next).id(0)]);
        assert!(available(&pool, 11, today).await?.is_empty());
        Ok(())
    }
}
