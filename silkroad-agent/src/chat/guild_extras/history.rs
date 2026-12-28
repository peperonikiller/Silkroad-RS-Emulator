//! The list of spent guild points at the guild manager, and spending them in a
//! shop. The database transaction of the purchase calls `spend`.
use super::rules::*;
use super::{Visitors, Work};
use crate::chat::guild::{Directory, Queue};
use crate::comp::net::Client;
use crate::config::GameConfig;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_protocol::guild_events::{HistoryReply, HistoryRequest, HistoryRow, SPENT_ON_ITEM};
use silkroad_protocol::inventory::{InventoryOperationError, InventoryOperationRequest};
use sqlx::PgConnection;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Register and delete the crest of a guild, then of an alliance.
const CREST_GOODS: std::ops::RangeInclusive<u32> = 9268..=9271;
/// Local choice. The count on the wire is one byte.
const HISTORY_ROWS: i64 = 50;

/// Writes the row in the transaction that takes the points.
pub(crate) async fn record(
    db: &mut PgConnection,
    guild: i32,
    character: i32,
    points: i32,
    kind: u8,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO local_guild_spending (guild_id, name, points, kind)
         SELECT $1, charname::text, $3, $4 FROM characters WHERE id = $2",
    )
    .bind(guild)
    .bind(character)
    .bind(points)
    .bind(i16::from(kind))
    .execute(db)
    .await
    .map(drop)
}

/// The newest first. Somebody who is no member sees nothing.
pub(crate) async fn read(db: &mut PgConnection, guild: i32, character: i32) -> Result<Vec<HistoryRow>, sqlx::Error> {
    let rows: Vec<(i64, String, i32, i16)> = sqlx::query_as(
        "SELECT extract(epoch FROM s.spent_at)::bigint, s.name, s.points, s.kind FROM local_guild_spending s
         JOIN local_guild_member m ON m.guild_id = s.guild_id AND m.character_id = $2
         WHERE s.guild_id = $1 ORDER BY s.id DESC LIMIT $3",
    )
    .bind(guild)
    .bind(character)
    .bind(HISTORY_ROWS)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(time, name, points, kind)| HistoryRow { time: time as u64, name, points: points as u32, kind: kind as u8 })
        .collect())
}

/// Takes guild points for a purchase. False means that nothing was changed.
pub(crate) async fn spend(db: &mut PgConnection, bill: Bill, character: i32) -> Result<bool, sqlx::Error> {
    super::lock_guilds(db).await?;
    let paid = sqlx::query(
        "UPDATE local_guild g SET points = g.points - $3 FROM local_guild_member m
         WHERE g.id = $1 AND m.guild_id = g.id AND m.character_id = $2 AND m.grade = 3 AND g.level >= 3 AND g.points >= $3",
    )
    .bind(bill.guild as i32)
    .bind(character)
    .bind(bill.points)
    .execute(&mut *db)
    .await?;
    if paid.rows_affected() != 1 {
        return Ok(false);
    }
    record(db, bill.guild as i32, character, bill.points, SPENT_ON_ITEM).await?;
    Ok(true)
}

/// Guild points that a purchase costs besides the gold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bill {
    pub(crate) guild: u32,
    pub(crate) points: i32,
}

#[derive(SystemParam)]
pub(crate) struct Treasury<'w> {
    config: Option<Res<'w, GameConfig>>,
    directory: Option<Res<'w, Directory>>,
    pub(crate) taxes: crate::game::fortress::Taxes<'w>,
}

impl Treasury<'_> {
    /// `None` for everything that costs no guild points. The transaction checks
    /// the rank and the points.
    pub(crate) fn bill(
        &self,
        player: Entity,
        shop: u32,
        request: &InventoryOperationRequest,
    ) -> Result<Option<Bill>, InventoryOperationError> {
        let InventoryOperationRequest::BuyItem { tab, slot, amount, .. } = *request else { return Ok(None) };
        let offer = WorldData::get_npc_shop_item(shop, tab, slot);
        let crests = self.config.as_ref().is_some_and(|config| config.systems.guild_crests);
        if !crests && offer.is_some_and(|offer| CREST_GOODS.contains(&offer.item_id)) {
            return Err(InventoryOperationError::InvalidTarget);
        }
        let points = offer.map_or(0, |offer| offer.guild_points);
        let guild = self
            .directory
            .as_ref()
            .filter(|_| self.config.as_ref().is_some_and(|config| config.systems.guild_extras))
            .and_then(|directory| directory.0.get(&player));
        charge(guild.map(|guild| guild.0), points, amount)
    }
}

pub(super) fn charge(guild: Option<u32>, points: u32, amount: u16) -> Result<Option<Bill>, InventoryOperationError> {
    if points == 0 {
        return Ok(None);
    }
    let points = points.checked_mul(u32::from(amount)).and_then(|points| i32::try_from(points).ok());
    match (guild, points) {
        (Some(guild), Some(points)) => Ok(Some(Bill { guild, points })),
        _ => Err(InventoryOperationError::InvalidTarget),
    }
}

/// Guilds that paid for a purchase. Their members need the new points.
#[derive(Resource, Default)]
pub(crate) struct Spent(pub(crate) Vec<u32>);

pub(super) fn announce_spent(mut spent: ResMut<Spent>, mut queue: ResMut<Queue>) {
    if !spent.0.is_empty() {
        queue.sync(spent.0.drain(..).map(|guild| guild as i32).collect());
    }
}

type Reading = (Entity, Receiver<Result<Vec<HistoryRow>, sqlx::Error>>);

pub(super) fn show(
    mut requests: MessageReader<PlayerInputEvent<HistoryRequest>>,
    mut readings: Local<Vec<Reading>>,
    mut work: ResMut<Work>,
    visitors: Visitors,
    clients: Query<&Client>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    readings.retain_mut(|(player, result)| {
        let rows = match result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => None,
            Ok(rows) => rows.inspect_err(|error| tracing::error!(%error, "Guild history was not read")).ok(),
        };
        if let Ok(client) = clients.get(*player) {
            client.send(match rows {
                Some(rows) => HistoryReply::Success { rows },
                None => HistoryReply::Failure { error: NOT_DONE },
            });
        }
        false
    });
    for event in requests.read() {
        let Ok(client) = clients.get(event.player) else { continue };
        let checked = visitors.check(event.player, Some(event.input.npc)).and_then(|(account, character, guild)| {
            let free = !readings.iter().any(|reading| reading.0 == event.player);
            let allowed = free && work.attempts.allow(account, visitors.time.elapsed());
            allowed.then_some((character, guild)).ok_or(BUSY)
        });
        match checked {
            Ok((character, guild)) => {
                let pool = (**pool).clone();
                readings.push((
                    event.player,
                    tasks.create_task(async move {
                        let mut db = pool.acquire().await?;
                        read(&mut db, guild as i32, character as i32).await
                    }),
                ));
            },
            Err(error) => client.send(HistoryReply::Failure { error }),
        }
    }
}
