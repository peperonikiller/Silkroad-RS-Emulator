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

/// Verified active iSRO v1.696 Media.pk2 attendance milestones.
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

const GIFTS_PER_PAGE: usize = 5;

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
pub(crate) struct PendingAttendance(Vec<(Entity, AttendanceQuery)>);

fn reward_for_day(day_number: u32) -> Option<(&'static str, u32, u16)> {
    let milestone = ATTENDANCE_MILESTONES
        .iter()
        .find(|m| m.required_days == day_number)
        .unwrap_or_else(|| {
            let idx = day_number.saturating_sub(1) as usize % ATTENDANCE_MILESTONES.len();
            &ATTENDANCE_MILESTONES[idx]
        });
    let item = WorldData::items().find_code(milestone.item_code)?;
    let clamped = milestone.amount.min(item.max_stack_size).max(1);
    Some((milestone.item_code, item.common.ref_id, clamped))
}

fn page_offset(page: u32, total: usize) -> usize {
    if page <= 1 {
        return 0;
    }
    let offset = (page as usize - 1).saturating_mul(GIFTS_PER_PAGE);
    if offset < total { offset } else { 0 }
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
        let Ok(player) = players.get(event.player) else { continue };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        if pending.0.iter().filter(|(e, _)| *e == event.player).count() >= 8 {
            continue;
        }
        let pool = (*pool).clone();
        let user = player.user.id as i32;
        let request = event.input;
        let rx = tasks.create_task(async move {
                let today = Utc::now().date_naive();
                let month_start =
                    NaiveDate::from_ymd_opt(today.year(), today.month(), 1).expect("First day of month exists");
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
                        let month_days: i64 = sqlx::query_scalar(
                            "SELECT COUNT(*) FROM account_attendance WHERE user_id = $1 AND attended_on BETWEEN $2 AND $3",
                        )
                        .bind(user)
                        .bind(month_start)
                        .bind(today)
                        .fetch_one(&pool)
                        .await?;
                        let days = month_days.max(0) as u32;
                        let items = ATTENDANCE_MILESTONES
                            .iter()
                            .filter(|m| days >= m.required_days)
                            .map(|m| m.id)
                            .collect();
                        Ok(AttendanceOutcome::Response(AttendanceResponse::Rewards { items }))
                    },
                    AttendanceRequest::CheckIn => {
                        // The day and its gift are stored together or not at all.
                        let mut tx = pool.begin().await?;
                        let insert = sqlx::query(
                            "INSERT INTO account_attendance (user_id, attended_on) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                        )
                        .bind(user)
                        .bind(today)
                        .execute(&mut *tx)
                        .await?;
                        if insert.rows_affected() == 1 {
                            let month_days: i64 = sqlx::query_scalar(
                                "SELECT COUNT(*) FROM account_attendance WHERE user_id = $1 AND attended_on BETWEEN $2 AND $3",
                            )
                            .bind(user)
                            .bind(month_start)
                            .bind(today)
                            .fetch_one(&mut *tx)
                            .await?;
                            let day_num = month_days.max(1) as u32;
                            if let Some((code, ref_id, amount)) = reward_for_day(day_num) {
                                sqlx::query(
                                    "INSERT INTO account_attendance_gifts (user_id, day_number, item_code, item_ref_id, amount, earned_on) \
                                     VALUES ($1, $2, $3, $4, $5, $6)",
                                )
                                .bind(user)
                                .bind(day_num as i16)
                                .bind(code)
                                .bind(ref_id as i32)
                                .bind(amount as i16)
                                .bind(today)
                                .execute(&mut *tx)
                                .await?;
                            } else {
                                tracing::error!(day_num, "Attendance gift item is missing from the game data");
                            }
                            tx.commit().await?;
                            Ok(AttendanceOutcome::Response(AttendanceResponse::CheckIn { result: 1 }))
                        } else {
                            Ok(AttendanceOutcome::Response(AttendanceResponse::CheckIn { result: 2 }))
                        }
                    },
                    AttendanceRequest::GiftList { page } => {
                        let rows: Vec<(String, i16)> = sqlx::query_as(
                            "SELECT item_code, amount FROM account_attendance_gifts \
                             WHERE user_id = $1 AND claimed_at IS NULL ORDER BY id ASC",
                        )
                        .bind(user)
                        .fetch_all(&pool)
                        .await?;
                        let offset = page_offset(page, rows.len());
                        let gifts = rows
                            .into_iter()
                            .skip(offset)
                            .take(GIFTS_PER_PAGE)
                            .map(|(name, amount)| AttendanceGift {
                                name,
                                value: amount.max(1) as u32,
                            })
                            .collect();
                        Ok(AttendanceOutcome::Response(AttendanceResponse::GiftList { gifts }))
                    },
                    AttendanceRequest::ClaimGift { gift, selection } => {
                        let rows: Vec<(i32, String, i32, i16)> = sqlx::query_as(
                            "SELECT id, item_code, item_ref_id, amount FROM account_attendance_gifts \
                             WHERE user_id = $1 AND claimed_at IS NULL ORDER BY id ASC",
                        )
                        .bind(user)
                        .fetch_all(&pool)
                        .await?;
                        if rows.is_empty() {
                            return Ok(AttendanceOutcome::Response(AttendanceResponse::GiftResult {
                                result: 3,
                            }));
                        }
                        let offset = page_offset(gift, rows.len());
                        let row_idx = offset + selection.saturating_sub(1) as usize;
                        let Some((gift_id, item_code, item_ref_id, amount)) = rows.get(row_idx).cloned() else {
                            return Ok(AttendanceOutcome::Response(AttendanceResponse::GiftResult {
                                result: 3,
                            }));
                        };
                        let mut tx = pool.begin().await?;
                        let claimed = sqlx::query(
                            "UPDATE account_attendance_gifts SET claimed_at = NOW() \
                             WHERE id = $1 AND user_id = $2 AND claimed_at IS NULL",
                        )
                        .bind(gift_id)
                        .bind(user)
                        .execute(&mut *tx)
                        .await?;
                        if claimed.rows_affected() == 1 {
                            sqlx::query(
                                "INSERT INTO account_item_chest (user_id, item_ref_id, item_code, amount, source_type) \
                                 VALUES ($1, $2, $3, $4, $5)",
                            )
                            .bind(user)
                            .bind(item_ref_id)
                            .bind(&item_code)
                            .bind(i32::from(amount.max(1)))
                            .bind(ITEM_CHEST_SOURCE_EVENT as i32)
                            .execute(&mut *tx)
                            .await?;
                            tx.commit().await?;
                            Ok(AttendanceOutcome::ClaimedGift {
                                gift_id,
                                item_ref_id: item_ref_id as u32,
                                amount: amount.max(1) as u16,
                            })
                        } else {
                            tx.rollback().await?;
                            Ok(AttendanceOutcome::Response(AttendanceResponse::GiftResult {
                                result: 3,
                            }))
                        }
                    },
                }
            });
        pending.0.push((event.player, rx));
    }
}

pub(crate) fn finish(mut pending: ResMut<PendingAttendance>, players: Query<(&Client, &Player)>) {
    pending.0.retain_mut(|(entity, operation)| {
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
            Ok(Err(error)) => tracing::warn!(%error, "Attendance database request failed"),
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => {},
        }
        false
    });
}
