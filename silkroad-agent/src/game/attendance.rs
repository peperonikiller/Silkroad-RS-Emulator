use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use chrono::{Datelike, NaiveDate, Utc};
use silkroad_game_base::SpawningState;
use silkroad_protocol::attendance::{AttendanceGift, AttendanceRequest, AttendanceResponse};
use silkroad_protocol::item_chest::{ItemChestNotify, ITEM_CHEST_SOURCE_EVENT};
use silkroad_protocol::spawn::AttendanceEventEntry;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

struct AttendanceMilestone {
    id: u32,
    required_days: u32,
    item_code: &'static str,
    amount: u16,
    name_key: &'static str,
    icon_path: &'static str,
}

/// Local monthly schedule using iSRO 1.696 item and icon codes.
/// Sent in `0x3013` (`CharacterSpawn::attendance_events`) so `sro_client.exe` automatically shows
/// the Attendance HUD icon (`0xA9`) and populates the Attendance Calendar window (`0xAA`).
const ATTENDANCE_MILESTONES: &[AttendanceMilestone] = &[
    AttendanceMilestone {
        id: 1,
        required_days: 1,
        item_code: "ITEM_ETC_HP_POTION_02",
        amount: 50,
        name_key: "SN_ITEM_ETC_HP_POTION_02",
        icon_path: r"item\etc\hp_potion_02.ddj",
    },
    AttendanceMilestone {
        id: 2,
        required_days: 3,
        item_code: "ITEM_ETC_MP_POTION_02",
        amount: 50,
        name_key: "SN_ITEM_ETC_MP_POTION_02",
        icon_path: r"item\etc\mp_potion_02.ddj",
    },
    AttendanceMilestone {
        id: 3,
        required_days: 5,
        item_code: "ITEM_ETC_ARCHEMY_POTION_SPEED_11",
        amount: 10,
        name_key: "SN_ITEM_ETC_ARCHEMY_POTION_SPEED_11",
        icon_path: r"item\etc\archemy_potion_speed.ddj",
    },
    AttendanceMilestone {
        id: 4,
        required_days: 7,
        item_code: "ITEM_ETC_SCROLL_RETURN_03",
        amount: 20,
        name_key: "SN_ITEM_ETC_SCROLL_RETURN_03",
        icon_path: r"item\etc\scroll_return_03.ddj",
    },
    AttendanceMilestone {
        id: 5,
        required_days: 14,
        item_code: "ITEM_MALL_REVERSE_RETURN_SCROLL",
        amount: 5,
        name_key: "SN_ITEM_MALL_REVERSE_RETURN_SCROLL",
        icon_path: r"item\etc\mall_reverse_return_scroll.ddj",
    },
    AttendanceMilestone {
        id: 6,
        required_days: 21,
        item_code: "ITEM_MALL_REPAIR_HAMMER",
        amount: 5,
        name_key: "SN_ITEM_MALL_REPAIR_HAMMER",
        icon_path: r"item\etc\mall_repair_hammer.ddj",
    },
    AttendanceMilestone {
        id: 7,
        required_days: 28,
        item_code: "ITEM_MALL_SKILLPOINT_SCROLL",
        amount: 2,
        name_key: "SN_ITEM_MALL_SKILLPOINT_SCROLL",
        icon_path: r"item\etc\mall_skillpoint_scroll.ddj",
    },
];

pub(crate) fn active_events(today: NaiveDate) -> Vec<AttendanceEventEntry> {
    let start_date = format!("{}-01-01", today.year());
    let end_date = format!("{}-12-31", today.year());
    ATTENDANCE_MILESTONES
        .iter()
        .map(|m| AttendanceEventEntry {
            id: m.id,
            required_days: m.required_days,
            active: 1,
            kind: 0,
            start_date: start_date.clone(),
            end_date: end_date.clone(),
            name_key: m.name_key.to_string(),
            icon_path: m.icon_path.to_string(),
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
// the choices within that event from 1. Each local event offers one choice.
fn event(id: u32) -> Option<&'static AttendanceMilestone> {
    ATTENDANCE_MILESTONES.iter().find(|m| m.id == id)
}

async fn check_in(
    pool: &sqlx::PgPool,
    user: i32,
    today: NaiveDate,
    resolve: impl FnOnce(&str) -> Option<(u32, u16)>,
) -> Result<u8, sqlx::Error> {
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
    .bind(today.with_day(1).unwrap())
    .bind(today)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(m) = ATTENDANCE_MILESTONES
        .iter()
        .find(|m| i64::from(m.required_days) == count)
    {
        let Some((id, _)) = resolve(m.item_code).filter(|(_, limit)| *limit >= m.amount) else {
            tracing::error!(event = m.id, "Invalid attendance reward, rolling back check-in");
            tx.rollback().await?;
            return Ok(3);
        };
        sqlx::query(
            "INSERT INTO account_attendance_gifts (user_id, day_number, item_code, item_ref_id, amount, earned_on)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(user)
        .bind(count as i16)
        .bind(m.item_code)
        .bind(id as i32)
        .bind(m.amount as i16)
        .bind(today)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(1)
}

async fn available(pool: &sqlx::PgPool, user: i32, today: NaiveDate) -> Result<Vec<u32>, sqlx::Error> {
    let rows: Vec<(i16, String)> = sqlx::query_as(
        "SELECT day_number,item_code FROM account_attendance_gifts
         WHERE user_id=$1 AND claimed_at IS NULL AND earned_on BETWEEN $2 AND $3",
    )
    .bind(user)
    .bind(today.with_day(1).unwrap())
    .bind(today)
    .fetch_all(pool)
    .await?;
    Ok(ATTENDANCE_MILESTONES
        .iter()
        .filter(|m| {
            rows.iter()
                .any(|(day, code)| *day as u32 == m.required_days && code == m.item_code)
        })
        .map(|m| m.id)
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
    let Some(m) = event(id) else {
        return Ok(if selection.is_some() { denied() } else { empty() });
    };
    let mut tx = pool.begin().await?;
    // Lock the earned row instead of indexing a shrinking list of unclaimed gifts.
    let row: Option<(i32, i32, i16)> = sqlx::query_as(
        "SELECT id,item_ref_id,amount FROM account_attendance_gifts
         WHERE user_id=$1 AND day_number=$2 AND item_code=$3 AND earned_on BETWEEN $4 AND $5
         AND claimed_at IS NULL AND amount>0 ORDER BY id LIMIT 1 FOR UPDATE",
    )
    .bind(user)
    .bind(m.required_days as i16)
    .bind(m.item_code)
    .bind(today.with_day(1).unwrap())
    .bind(today)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(selection) = selection else {
        tx.commit().await?;
        let gifts = row
            .into_iter()
            .map(|(_, _, amount)| AttendanceGift {
                name: m.item_code.to_owned(),
                value: amount as u32,
            })
            .collect();
        return Ok(AttendanceOutcome::Response(AttendanceResponse::GiftList { gifts }));
    };
    let Some((gift_id, item_ref_id, amount)) = row.filter(|_| selection == 1) else {
        tx.rollback().await?;
        return Ok(denied());
    };
    sqlx::query("UPDATE account_attendance_gifts SET claimed_at=NOW() WHERE id=$1 AND user_id=$2")
        .bind(gift_id)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO account_item_chest (user_id,item_ref_id,item_code,amount,source_type)
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(user)
    .bind(item_ref_id)
    .bind(m.item_code)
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
            let result = check_in(&pool, user, today, |code| {
                let item = WorldData::items().find_code(code)?;
                Some((item.common.ref_id, item.max_stack_size))
            })
            .await?;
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

    #[tokio::test]
    #[ignore = "requires DATABASE_URL, single connection with temporary tables"]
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
        let start = NaiveDate::from_ymd_opt(2028, 2, 1).unwrap();
        assert_eq!(check_in(&pool, 11, start, |_| None).await?, 3);
        for i in 0..28 {
            let d = start + chrono::Days::new(i);
            assert_eq!(check_in(&pool, 11, d, |_| Some((123, 50))).await?, 1);
            assert_eq!(check_in(&pool, 11, d, |_| None).await?, 2);
            let expected: Vec<_> = ATTENDANCE_MILESTONES
                .iter()
                .filter(|m| m.required_days <= d.day())
                .map(|m| m.id)
                .collect();
            assert_eq!(available(&pool, 11, d).await?, expected);
        }
        let today = start.with_day(29).unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM account_attendance_gifts")
                .fetch_one(&pool)
                .await?,
            7
        );
        use AttendanceOutcome::{ClaimedGift, Response};
        for (user, id, choice) in [(11, 0, 1), (11, 8, 1), (12, 7, 1), (11, 7, 0), (11, 7, 2)] {
            assert!(matches!(
                reward_request(&pool, user, today, id, Some(choice)).await?,
                Response(AttendanceResponse::GiftResult { result: 3 })
            ));
        }
        sqlx::query("ALTER TABLE account_item_chest ADD CONSTRAINT refuse CHECK (amount < 0)")
            .execute(&pool)
            .await?;
        assert!(reward_request(&pool, 11, today, 7, Some(1)).await.is_err());
        sqlx::query("ALTER TABLE account_item_chest DROP CONSTRAINT refuse")
            .execute(&pool)
            .await?;
        for id in [7, 2, 6, 3, 4, 5, 1] {
            let m = event(id).unwrap();
            let Response(AttendanceResponse::GiftList { gifts }) = reward_request(&pool, 11, today, id, None).await?
            else {
                panic!("missing list")
            };
            assert_eq!(
                (gifts.len(), gifts[0].name.as_str(), gifts[0].value),
                (1, m.item_code, m.amount as u32)
            );
            assert!(matches!(
                reward_request(&pool, 11, today, id, Some(1)).await?,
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
        let march = today.succ_opt().unwrap();
        assert_eq!(check_in(&pool, 11, march, |_| Some((123, 50))).await?, 1);
        assert_eq!(available(&pool, 11, march).await?, vec![1]);
        assert!(available(&pool, 11, today).await?.is_empty());
        Ok(())
    }
}
