//! The smith makes goods for the guild that owns the fortress. The shipped goods
//! of siegefortressitemforge.txt have none of the kind that a trainer makes, and
//! the client then offers no trainer either (00D22290).
use super::store::{Purse, Settled};
use super::campaign::fought;
use super::upgrades::{pay, seat, Price, ANYBODY};
use crate::chat::guild_extras::lock_guilds;
use crate::comp::inventory::{apply_inventory_tx, PlayerInventory};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::WriteOutcome;
use bevy::prelude::*;
use chrono::NaiveDateTime;
use silkroad_data::itemdata::RefItemData;
use silkroad_game_base::{InventoryChange, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::companions::BagItemUpdate;
use silkroad_protocol::fortress::{codes, Goods, ManageReply};
use silkroad_protocol::guild_war::role::{COMMANDER, PRODUCTION};
use silkroad_protocol::inventory::InventoryOperationResult;
use sqlx::{PgConnection, PgPool};
use std::sync::OnceLock;
use tokio::sync::oneshot::error::TryRecvError;
use tokio::sync::oneshot::Receiver;

pub(super) const SMITH: u8 = 2;
/// The only ones for whom the buttons work (00B0A6B0).
pub(super) const MAKERS: u8 = COMMANDER | PRODUCTION;
const SPENT_ON_PRODUCTION: u8 = 4;
/// Percent of the price and time that are left if somebody in the guild is the
/// production administrator (00B0B2C0).
const WITH_ADMINISTRATOR: u64 = 85;

pub(super) struct Good {
    fortress: u32,
    pub(super) item: u32,
    gold: u64,
    points: u32,
    minutes: u32,
    /// The window takes no more than one stack.
    stack: u16,
}

/// Fortress, item, gold, guild points and minutes for one piece, largest stack.
pub(super) fn goods(fortress: u32) -> impl Iterator<Item = &'static Good> {
    static GOODS: OnceLock<Vec<Good>> = OnceLock::new();
    let read = |line: &str| {
        let numbers: Vec<u32> = line.split('\t').map(|number| number.parse().unwrap()).collect();
        let [fortress, item, gold, points, minutes, stack] = numbers[..] else { panic!("{line}") };
        Good { fortress, item, gold: gold.into(), points, minutes, stack: stack as u16 }
    };
    let goods = GOODS
        .get_or_init(|| include_str!("../../../data/fortress-goods-1696.tsv").lines().map(read).collect());
    goods.iter().filter(move |good| good.fortress == fortress)
}

impl Good {
    /// Gold, guild points and seconds for this many.
    fn price(&self, count: u16, administrator: bool) -> (u64, u32, u32) {
        let part = |each: u64| {
            let whole = each * u64::from(count);
            if administrator { whole * WITH_ADMINISTRATOR / 100 } else { whole }
        };
        (part(self.gold), part(self.points.into()) as u32, part(u64::from(self.minutes) * 60) as u32)
    }
}

/// What the smith makes, or what lies there until somebody collects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Batch {
    pub(super) item: u32,
    pub(super) count: u16,
    started: NaiveDateTime,
    seconds: u32,
}

impl Batch {
    /// A clock that went back does not count.
    fn elapsed(&self, now: NaiveDateTime) -> u64 {
        (now - self.started).num_seconds().max(0) as u64
    }

    fn remaining(&self, now: NaiveDateTime) -> u64 {
        u64::from(self.seconds).saturating_sub(self.elapsed(now))
    }

    fn finished(&self, now: NaiveDateTime) -> bool {
        self.elapsed(now) >= self.seconds.into()
    }

    pub(super) fn shown(&self, now: NaiveDateTime) -> Goods {
        Goods { item: self.item, count: self.count, finished: self.finished(now), remaining: self.remaining(now) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Make {
    Look,
    Start { item: u32, count: u16 },
    Stop { item: u32 },
}

async fn batch(db: &mut PgConnection, server: i32, fortress: i16) -> Result<Option<Batch>, sqlx::Error> {
    let row: Option<(i32, i16, NaiveDateTime, i32)> = sqlx::query_as(
        "SELECT item_id, amount, started_at, seconds FROM local_fortress_production
         WHERE server_id = $1 AND fortress_id = $2",
    )
    .bind(server)
    .bind(fortress)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(item, count, started, seconds)| Batch {
        item: item as u32,
        count: count as u16,
        started,
        seconds: seconds as u32,
    }))
}

/// The guild if the character may give orders to the smith. Everybody in the
/// guild can look. Locks the fortress, so two people come one after the other.
async fn workshop(
    db: &mut PgConnection,
    (server, fortress): (i32, i16),
    character: i32,
    look: bool,
) -> Result<Result<i32, u16>, sqlx::Error> {
    lock_guilds(db).await?;
    let seat = seat(db, server, fortress, character, if look { ANYBODY } else { MAKERS }).await?;
    let Some((guild, employed)) = seat else { return Ok(Err(codes::NO_PERMISSION)) };
    if fought(db, server, fortress).await? {
        return Ok(Err(codes::NOT_DURING_WAR));
    }
    Ok(if employed & SMITH == 0 { Err(codes::WRONG_STATE) } else { Ok(guild) })
}

pub(super) async fn make(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    make: Make,
    now: NaiveDateTime,
    purse: Purse,
) -> Result<Settled, sqlx::Error> {
    let place = (i32::from(server), fortress as i16);
    let guild = match workshop(db, place, character, make == Make::Look).await? {
        Ok(guild) => guild,
        Err(error) => return Ok(Settled::Refused(error)),
    };
    let current = batch(db, place.0, place.1).await?;
    match make {
        Make::Look => Ok(Settled::Goods(current.map(|batch| batch.shown(now)))),
        Make::Start { item, count } => {
            if current.is_some() {
                return Ok(Settled::Refused(codes::ALREADY_PRODUCING));
            }
            let good = goods(fortress).find(|good| good.item == item);
            let Some(good) = good.filter(|_| count > 0) else { return Ok(Settled::Refused(codes::WRONG_STATE)) };
            if count > good.stack {
                return Ok(Settled::Refused(codes::TOO_MANY_GOODS));
            }
            let administrator: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM local_guild_member WHERE guild_id = $1 AND grade <> 3 AND role & $2 <> 0)",
            )
            .bind(guild)
            .bind(i16::from(PRODUCTION))
            .fetch_one(&mut *db)
            .await?;
            let (gold, points, seconds) = good.price(count, administrator);
            let price = Price { gold, points: points as i32, purpose: SPENT_ON_PRODUCTION, no_gold: codes::GOLD };
            if let Some(refusal) = pay(db, guild, character, purse, price).await? {
                return Ok(refusal);
            }
            sqlx::query(
                "INSERT INTO local_fortress_production (server_id, fortress_id, item_id, amount, started_at, seconds)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(place.0)
            .bind(place.1)
            .bind(item as i32)
            .bind(count as i16)
            .bind(now)
            .bind(seconds as i32)
            .execute(db)
            .await?;
            Ok(Settled::Producing { guild: guild as u32, item, count, paid: gold, seconds })
        },
        // The box of the client says that nothing is given back.
        Make::Stop { item } => {
            if current.is_none_or(|batch| batch.item != item) {
                return Ok(Settled::Refused(codes::NO_GOODS));
            }
            take(db, place, None).await?;
            Ok(Settled::Stopped { item })
        },
    }
}

/// `left` stays there, `None` for nothing.
async fn take(db: &mut PgConnection, (server, fortress): (i32, i16), left: Option<u16>) -> Result<(), sqlx::Error> {
    let sql = match left {
        Some(_) => "UPDATE local_fortress_production SET amount = $3 WHERE server_id = $1 AND fortress_id = $2",
        None => "DELETE FROM local_fortress_production WHERE server_id = $1 AND fortress_id = $2 AND $3 = 0",
    };
    let left = left.unwrap_or_default() as i16;
    sqlx::query(sql).bind(server).bind(fortress).bind(left).execute(db).await.map(drop)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handed {
    Done,
    Refused(u16),
    /// Only a reload can tell what the bag holds.
    Reload,
}

/// What somebody wants to take from the smith.
#[derive(Clone, Copy, Debug)]
pub(super) struct Claim {
    pub(super) server: u16,
    pub(super) fortress: u32,
    pub(super) character: u32,
    pub(super) item: u32,
    pub(super) count: u16,
    pub(super) now: NaiveDateTime,
}

/// `slots` is the bag as it shall be, only the slots that change.
pub(super) async fn hand_over(pool: PgPool, claim: Claim, slots: Vec<InventoryChange>) -> Handed {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        if let Some(error) = release(&mut tx, claim).await? {
            tx.rollback().await?;
            return Ok(Handed::Refused(error));
        }
        apply_inventory_tx(&mut tx, claim.character, &slots, None).await?;
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), claim.character, "fortress goods") {
            WriteOutcome::Stored => Handed::Done,
            WriteOutcome::Rejected => Handed::Refused(codes::GOODS_NOT_RECEIVED),
            WriteOutcome::Uncertain => Handed::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Fortress goods rolled back");
        Handed::Refused(codes::GOODS_NOT_RECEIVED)
    })
}

/// Takes the goods away from the smith, or says why not.
pub(super) async fn release(db: &mut PgConnection, claim: Claim) -> Result<Option<u16>, sqlx::Error> {
    let place = (i32::from(claim.server), claim.fortress as i16);
    if let Err(error) = workshop(db, place, claim.character as i32, false).await? {
        return Ok(Some(error));
    }
    let Some(batch) = batch(db, place.0, place.1).await?.filter(|batch| batch.item == claim.item) else {
        return Ok(Some(codes::NO_GOODS));
    };
    if !batch.finished(claim.now) {
        return Ok(Some(codes::GOODS_NOT_FINISHED));
    }
    let left = batch.count.checked_sub(claim.count).filter(|_| claim.count > 0);
    let Some(left) = left else { return Ok(Some(codes::TOO_MANY_COLLECTED)) };
    take(db, place, (left > 0).then_some(left)).await?;
    Ok(None)
}

struct Delivery {
    player: Entity,
    kind: u8,
    claim: Claim,
    goods: Item,
    /// Where the goods go.
    slots: Vec<MainInventorySlot>,
    result: Receiver<Handed>,
}

#[derive(Resource, Default)]
pub(super) struct Deliveries(Vec<Delivery>);

impl Deliveries {
    pub(super) fn push(
        &mut self,
        player: Entity,
        kind: u8,
        claim: Claim,
        goods: Item,
        slots: Vec<MainInventorySlot>,
        result: Receiver<Handed>,
    ) {
        self.0.push(Delivery { player, kind, claim, goods, slots, result });
    }

    #[cfg(test)]
    pub(super) fn answer_for_test(&mut self, result: Receiver<Handed>) {
        let [delivery] = &mut self.0[..] else { panic!("one delivery") };
        delivery.result = result;
    }
}

pub(super) fn slot_of(change: &InventoryChange) -> MainInventorySlot {
    match *change {
        InventoryChange::AddItem { slot, .. } => slot,
        _ => unreachable!("only whole slots"),
    }
}

/// Where goods fit into a bag.
pub(super) struct Room {
    pub(super) goods: Item,
    pub(super) changes: Vec<InventoryChange>,
}

impl Room {
    /// `None` if not all of them fit.
    pub(super) fn find(bag: &PlayerInventory, reference: &'static RefItemData, count: u16) -> Option<Self> {
        let goods = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference,
            type_data: ItemTypeData::Consumable { amount: count },
            variance: None,
        };
        let mut next = bag.preview();
        let changes = next.add_pickup(goods)?.map(|(slot, item)| InventoryChange::AddItem { slot, item }).collect();
        Some(Self { goods, changes })
    }
}

/// Shows what is stored in the bag of the player.
pub(super) fn deliver(
    mut deliveries: ResMut<Deliveries>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory)>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for i in (0..deliveries.0.len()).rev() {
        let outcome = match deliveries.0[i].result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Handed::Reload,
            Ok(outcome) => outcome,
        };
        let delivery = deliveries.0.swap_remove(i);
        let Claim { fortress, item, count, character, .. } = delivery.claim;
        if outcome == Handed::Done {
            tracing::info!(character, fortress, item, count, "Goods collected from the smith");
        }
        // After a disconnect the next login loads them with the bag.
        let Ok((client, player, mut bag)) = players.get_mut(delivery.player) else { continue };
        if player.character.id != character {
            continue;
        }
        match outcome {
            Handed::Done if show(&delivery, client, &mut bag) => {
                bag.quest_pending = false;
                client.send(ManageReply::Collected { fortress, item, count });
            },
            Handed::Refused(error) => {
                bag.quest_pending = false;
                client.send(ManageReply::Refused { kind: delivery.kind, error });
            },
            Handed::Done | Handed::Reload => {
                tracing::warn!(character, "Goods were not acknowledged. Reload required.");
                disconnect.write(ClientDisconnectedEvent(delivery.player));
            },
        }
    }
}

/// The bag was locked, so the goods go where they were stored. Worn gear can
/// have changed in the meantime. `false` if the bag differs.
fn show(delivery: &Delivery, client: &Client, bag: &mut PlayerInventory) -> bool {
    let mut next = bag.preview();
    let Some(placed) = next.add_pickup(delivery.goods).map(|placed| placed.collect::<Vec<_>>()) else { return false };
    if placed.iter().map(|(slot, _)| *slot).ne(delivery.slots.iter().copied()) {
        return false;
    }
    for (slot, item) in placed {
        let raw = slot.as_raw();
        if bag.get_item_at(slot).is_some() {
            client.send(BagItemUpdate::amount(raw, item.stack_size()));
        } else {
            let content = silkroad_protocol::inventory::ItemContentData::new_expendable(
                item.reference.common.ref_id,
                silkroad_protocol::inventory::ExpendableItemContentData::new(item.stack_size()),
            );
            client.send(InventoryOperationResult::success_gain_item(raw, content));
        }
    }
    bag.apply_quest_inventory(next);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: i64) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap().and_hms_opt(12, 0, 0).unwrap()
            + chrono::Duration::minutes(minute)
    }

    #[test]
    fn an_administrator_saves_fifteen_percent() {
        let bomb = goods(6).find(|good| good.item == 19233).unwrap();
        assert_eq!(bomb.price(10, false), (100_000, 1_820, 1_800));
        assert_eq!(bomb.price(10, true), (85_000, 1_547, 1_530));
        assert_eq!(bomb.price(1, true), (8_500, 154, 153));
        assert_eq!([1, 3, 4, 6, 2].map(|fortress| goods(fortress).count()), [10, 10, 10, 8, 0]);
    }

    #[test]
    fn the_client_gets_the_seconds_that_are_left() {
        let batch = Batch { item: 19233, count: 10, started: at(0), seconds: 1_530 };
        let shown = |minute| {
            let goods = batch.shown(at(minute));
            (goods.finished, goods.remaining)
        };
        assert_eq!([-60, 0, 25, 26].map(shown), [(false, 1_530), (false, 1_530), (false, 30), (true, 0)]);
    }

    /// The table of the server is the one of the client, and every good exists.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_goods_are_those_of_the_client() {
        use crate::world::WorldData;
        use silkroad_definitions::TypeId;
        use std::io::Read;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
        WorldData::load_data_from(&media).unwrap();
        let mut raw = Vec::new();
        let table = "/server_dep/silkroad/textdata/siegefortressitemforge.txt";
        media.open_file(table).unwrap().read_to_end(&mut raw).unwrap();
        let wide: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        let text = String::from_utf16_lossy(&wide);
        let shipped: Vec<Vec<u64>> = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|line| line.starts_with('1'))
            .map(|line| line.split('\t').skip(1).take(5).map(|number| number.trim().parse().unwrap()).collect())
            .collect();
        let known: Vec<_> = [1, 3, 4, 6].into_iter().flat_map(goods).collect();
        let rows: Vec<_> = known
            .iter()
            .map(|good| vec![good.fortress.into(), good.item.into(), good.gold, good.points.into(), good.minutes.into()])
            .collect();
        assert_eq!(rows, shipped);
        for good in known {
            let item = WorldData::items().find_id(good.item).unwrap();
            assert_eq!(item.max_stack_size, good.stack, "{}", item.common.id);
            // A trainer would make these (0090BA50).
            assert!(item.common.type_id != TypeId(3, 3, 3, 2), "{}", item.common.id);
        }
    }
}
