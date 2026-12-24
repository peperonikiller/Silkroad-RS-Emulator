//! Database side. Every change locks the character first and the listings
//! second, so two requests can wait for each other but never block forever.
use super::LISTING_LIMIT;
use crate::comp::inventory::{apply_inventory_tx, PlayerInventory};
use crate::game::chest::build_item_content_data;
use crate::game::exchange::{storage, CommitError, Outcome, Snapshot};
use crate::world::WorldData;
use silkroad_agent_persistence::CharacterWorldItem;
use silkroad_game_base::{ChangeTracked, Item, MainInventorySlot};
use silkroad_protocol::consignment::*;
use silkroad_protocol::inventory::{ConsignmentItem, ItemInfo};
use sqlx::{PgPool, Postgres, Transaction};

/// The acting character. The bag is a copy without tracked changes.
pub(super) struct Party {
    pub snapshot: Snapshot,
    pub live: Outcome,
    pub account: i32,
    pub character: i32,
    pub server: i32,
}

pub(super) struct Offer {
    pub bag_slot: MainInventorySlot,
    pub category: u32,
    pub degree: u8,
    pub reference: u32,
    pub price: u64,
    pub deposit: u64,
    pub fee: u64,
}

pub(super) enum Change {
    Register { offers: Vec<Offer>, ends_at: i64 },
    /// `None` takes back everything that was not sold.
    Cancel(Option<u32>),
    Buy { listing: u32, reference: u32 },
    Settle(Vec<u32>),
}

pub(super) enum Done {
    Registered(Vec<ConsignmentRegistered>),
    Returned(Vec<ConsignmentReturned>),
    Bought { listing: u32, bag_slot: u8, item: ItemInfo, seller: u32, ends_at: i64 },
    Settled(Vec<u32>),
}

#[derive(Debug)]
pub(super) enum Failure {
    /// Nothing changed. The code goes to the client.
    Refused(u16),
    Commit(CommitError),
}

impl From<CommitError> for Failure {
    fn from(error: CommitError) -> Self {
        Self::Commit(error)
    }
}

impl From<sqlx::Error> for Failure {
    fn from(error: sqlx::Error) -> Self {
        Self::Commit(error.into())
    }
}

#[derive(sqlx::FromRow)]
pub(super) struct Listing {
    pub id: i32,
    pub sold: bool,
    pub ends_at: i64,
    pub price: i64,
    pub deposit: i64,
    pub fee: i64,
    pub item_obj_id: i32,
    pub upgrade_level: i16,
    pub variance: Option<i64>,
    pub amount: i16,
    pub durability: Option<i32>,
    pub magic: Vec<i64>,
    pub advanced: i16,
    pub sockets: Vec<i64>,
}

const COLUMNS: &str = "l.id, l.sold, l.ends_at, l.price, l.deposit, l.fee, l.item_obj_id, l.upgrade_level, l.variance,
    l.amount, l.durability, l.magic, l.advanced, l.sockets";

impl Listing {
    pub fn id(&self) -> u32 {
        self.id as u32
    }

    pub fn state(&self, now: i64) -> u8 {
        match (self.sold, self.ends_at <= now) {
            (true, _) => state::SOLD,
            (false, true) => state::EXPIRED,
            (false, false) => state::SELLING,
        }
    }

    /// The price and the deposit without the commission.
    pub fn proceeds(&self) -> u64 {
        (self.price.max(0) as u64).saturating_add(self.deposit.max(0) as u64).saturating_sub(self.fee.max(0) as u64)
    }

    pub fn row(&self, now: i64) -> ConsignmentItem {
        ConsignmentItem::new(
            self.id(),
            self.state(now),
            self.item_obj_id as u32,
            self.amount as u32,
            self.price as u64,
            self.deposit as u64,
            self.fee as u64,
            self.ends_at,
        )
    }

    pub fn item(&self) -> Option<Item> {
        self.item_as(WorldData::items().find_id(u32::try_from(self.item_obj_id).ok()?)?)
    }

    /// `None` when the stored row does not describe a valid item.
    pub fn item_as(&self, reference: &'static silkroad_data::itemdata::RefItemData) -> Option<Item> {
        let mut magic = [0; 11];
        if self.magic.len() > magic.len() {
            return None;
        }
        for (target, &value) in magic.iter_mut().zip(&self.magic) {
            *target = value as u64;
        }
        PlayerInventory::stored_item(
            reference,
            &CharacterWorldItem {
                magic,
                advanced: u8::try_from(self.advanced).ok()?,
                sockets: self.sockets.as_slice().try_into().ok()?,
                locked: false,
                durability: self.durability.map(u32::try_from).transpose().ok()?,
                reference_id: reference.common.ref_id,
                upgrade_level: u8::try_from(self.upgrade_level).ok()?,
                variance: self.variance.map(|value| value as u64),
                slot: 0,
                amount: u16::try_from(self.amount).ok()?,
            },
        )
    }
}

/// Registering refuses these already. The sale checks the stored item again.
pub(super) fn sellable(item: &Item) -> bool {
    !item.locked && !crate::game::companions::is_used_scroll(item)
}

pub(super) fn info(item: &Item) -> ItemInfo {
    ItemInfo { rent: crate::game::devil::rent(item), content: build_item_content_data(item) }
}

/// The caller holds the bag and the wallet of the character until it has
/// applied the result.
pub(super) async fn change(pool: &PgPool, mut party: Party, change: Change, now: i64) -> Result<(Outcome, Done), Failure> {
    let mut tx = pool.begin().await?;
    let applied = apply(&mut tx, &mut party, change, now).await;
    let done = storage::finish(tx, applied).await?;
    party.live.inventory.changes();
    Ok((party.live, done))
}

async fn apply(
    tx: &mut Transaction<'_, Postgres>,
    party: &mut Party,
    change: Change,
    now: i64,
) -> Result<Done, Failure> {
    let bag = storage::lock(tx, &[&party.snapshot]).await?.remove(0);
    let before = party.live.gold;
    let done = match change {
        Change::Register { offers, ends_at } => register(tx, party, &bag, offers, ends_at).await?,
        Change::Cancel(only) => cancel(tx, party, only).await?,
        Change::Buy { listing, reference } => buy(tx, party, listing, reference, now).await?,
        Change::Settle(listings) => settle(tx, party, listings).await?,
    };
    if party.live.gold != before {
        storage::set_gold(tx, &party.snapshot, party.live.gold).await?;
    }
    Ok(done)
}

async fn register(
    tx: &mut Transaction<'_, Postgres>,
    party: &mut Party,
    bag: &[storage::Stored],
    offers: Vec<Offer>,
    ends_at: i64,
) -> Result<Done, Failure> {
    // The lock on the character keeps this count true until the commit.
    let present = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM consignment_listings WHERE seller_id=$1")
        .bind(party.character)
        .fetch_one(&mut **tx)
        .await?;
    if present + offers.len() as i64 > LISTING_LIMIT as i64 {
        return Err(Failure::Refused(error::NOT_FOR_SALE));
    }
    let deposit = offers.iter().map(|offer| offer.deposit).sum();
    party.live.gold = party.live.gold.checked_sub(deposit).ok_or(Failure::Refused(error::NOT_ENOUGH_GOLD))?;
    let mut rows = Vec::with_capacity(offers.len());
    for offer in offers {
        let row = storage::row_at(bag, offer.bag_slot.as_raw())?;
        let listing = sqlx::query_scalar::<_, i32>(
            "INSERT INTO consignment_listings
             (server_id, seller_id, ends_at, category, degree, price, deposit, fee,
              item_obj_id, upgrade_level, variance, amount, durability, magic, advanced, sockets)
             SELECT $1, $2, $3, $4, $5, $6, $7, $8,
              item_obj_id, upgrade_level, variance, amount, durability, magic, advanced, sockets
             FROM character_items WHERE id=$9 AND character_id=$2
             RETURNING id",
        )
        .bind(party.server)
        .bind(party.character)
        .bind(ends_at)
        .bind(offer.category as i32)
        .bind(i16::from(offer.degree))
        .bind(offer.price as i64)
        .bind(offer.deposit as i64)
        .bind(offer.fee as i64)
        .bind(row.id())
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(CommitError::Stale)?;
        let taken = sqlx::query("DELETE FROM character_items WHERE id=$1 AND character_id=$2")
            .bind(row.id())
            .bind(party.character)
            .execute(&mut **tx)
            .await?;
        if taken.rows_affected() != 1 || party.live.inventory.remove_from_slot(offer.bag_slot).is_none() {
            return Err(CommitError::Stale.into());
        }
        rows.push(ConsignmentRegistered {
            bag_slot: offer.bag_slot.as_raw(),
            state: state::SELLING,
            listing: listing as u32,
            reference: offer.reference,
            deposit: offer.deposit,
            fee: offer.fee,
            ends_at,
        });
    }
    Ok(Done::Registered(rows))
}

/// Put an item where the client puts it: into the first free slot, as its own
/// stack.
async fn deliver(
    tx: &mut Transaction<'_, Postgres>,
    party: &mut Party,
    listing: &Listing,
    full: u16,
) -> Result<(u8, ItemInfo), Failure> {
    let item = listing.item().ok_or(CommitError::Stale)?;
    let slot = party.live.inventory.empty_slot().ok_or(Failure::Refused(full))?;
    // Both purchases and returns must write the bag row in the listing transaction.
    party.live.inventory.put_item_at(slot, item).map_err(|_| Failure::Refused(full))?;
    let changes = party.live.inventory.changes();
    apply_inventory_tx(tx, party.character as u32, &changes, None).await?;
    Ok((slot.as_raw(), info(&item)))
}

async fn remove(tx: &mut Transaction<'_, Postgres>, listing: i32) -> Result<(), Failure> {
    let removed = sqlx::query("DELETE FROM consignment_listings WHERE id=$1").bind(listing).execute(&mut **tx).await?;
    if removed.rows_affected() == 1 { Ok(()) } else { Err(CommitError::Stale.into()) }
}

async fn cancel(tx: &mut Transaction<'_, Postgres>, party: &mut Party, only: Option<u32>) -> Result<Done, Failure> {
    let only = only.map(i32::try_from).transpose().map_err(|_| Failure::Refused(error::CANNOT_CANCEL))?;
    let listings = sqlx::query_as::<_, Listing>(&format!(
        "SELECT {COLUMNS} FROM consignment_listings l
         WHERE l.seller_id=$1 AND l.server_id=$2 AND NOT l.sold AND ($3::int IS NULL OR l.id=$3)
         ORDER BY l.id FOR UPDATE"
    ))
    .bind(party.character)
    .bind(party.server)
    .bind(only)
    .fetch_all(&mut **tx)
    .await?;
    if listings.is_empty() {
        return Err(Failure::Refused(error::CANNOT_CANCEL));
    }
    let mut rows = Vec::with_capacity(listings.len());
    for listing in &listings {
        let (bag_slot, item) = deliver(tx, party, listing, error::CANNOT_CANCEL).await?;
        remove(tx, listing.id).await?;
        rows.push(ConsignmentReturned { listing: listing.id(), bag_slot, item });
    }
    Ok(Done::Returned(rows))
}

async fn buy(
    tx: &mut Transaction<'_, Postgres>,
    party: &mut Party,
    listing: u32,
    reference: u32,
    now: i64,
) -> Result<Done, Failure> {
    let gone = || Failure::Refused(error::NO_LONGER_FOR_SALE);
    // A second buyer waits here and then sees the listing as sold.
    let listing = sqlx::query_as::<_, Listing>(&format!(
        "SELECT {COLUMNS} FROM consignment_listings l
         WHERE l.id=$1 AND l.server_id=$2 AND NOT l.sold AND l.ends_at>$3 FOR UPDATE"
    ))
    .bind(i32::try_from(listing).map_err(|_| gone())?)
    .bind(party.server)
    .bind(now)
    .fetch_optional(&mut **tx)
    .await?
    .filter(|listing| listing.item_obj_id as u32 == reference)
    .ok_or_else(gone)?;
    let (seller, account) = sqlx::query_as::<_, (i32, i32)>(
        "SELECT c.id, c.user_id FROM characters c JOIN consignment_listings l ON l.seller_id=c.id WHERE l.id=$1",
    )
    .bind(listing.id)
    .fetch_one(&mut **tx)
    .await?;
    if account == party.account {
        return Err(gone());
    }
    party.live.gold =
        party.live.gold.checked_sub(listing.price as u64).ok_or(Failure::Refused(error::NOT_ENOUGH_GOLD))?;
    if !listing.item().is_some_and(|item| sellable(&item)) {
        return Err(gone());
    }
    let (bag_slot, item) = deliver(tx, party, &listing, error::INVENTORY_FULL).await?;
    let sold = sqlx::query("UPDATE consignment_listings SET sold=TRUE WHERE id=$1 AND NOT sold")
        .bind(listing.id)
        .execute(&mut **tx)
        .await?;
    if sold.rows_affected() != 1 {
        return Err(CommitError::Stale.into());
    }
    Ok(Done::Bought { listing: listing.id(), bag_slot, item, seller: seller as u32, ends_at: listing.ends_at })
}

async fn settle(tx: &mut Transaction<'_, Postgres>, party: &mut Party, ids: Vec<u32>) -> Result<Done, Failure> {
    let wanted: Vec<i32> = ids.iter().filter_map(|&id| i32::try_from(id).ok()).collect();
    let listings = sqlx::query_as::<_, Listing>(&format!(
        "SELECT {COLUMNS} FROM consignment_listings l
         WHERE l.seller_id=$1 AND l.server_id=$2 AND l.sold AND l.id=ANY($3) ORDER BY l.id FOR UPDATE"
    ))
    .bind(party.character)
    .bind(party.server)
    .bind(&wanted)
    .fetch_all(&mut **tx)
    .await?;
    if listings.is_empty() || listings.len() != ids.len() {
        return Err(Failure::Refused(error::ALREADY_SETTLED));
    }
    for listing in &listings {
        party.live.gold = party
            .live
            .gold
            .checked_add(listing.proceeds())
            .filter(|&gold| gold <= i64::MAX as u64)
            .ok_or(Failure::Refused(error::ALREADY_SETTLED))?;
        remove(tx, listing.id).await?;
    }
    Ok(Done::Settled(ids))
}

pub(super) async fn own(pool: &PgPool, server: i32, seller: i32, now: i64) -> Result<Vec<ConsignmentItem>, sqlx::Error> {
    let listings = sqlx::query_as::<_, Listing>(&format!(
        "SELECT {COLUMNS} FROM consignment_listings l WHERE l.seller_id=$1 AND l.server_id=$2 ORDER BY l.id LIMIT $3"
    ))
    .bind(seller)
    .bind(server)
    .bind(LISTING_LIMIT as i64)
    .fetch_all(pool)
    .await?;
    Ok(listings.iter().map(|listing| listing.row(now)).collect())
}

/// The seller's name and the item, for a tooltip.
pub(super) async fn details(
    pool: &PgPool,
    server: i32,
    listing: u32,
    owner: Option<i32>,
) -> Result<Option<(String, ItemInfo)>, sqlx::Error> {
    let Ok(id) = i32::try_from(listing) else { return Ok(None) };
    let found = sqlx::query_as::<_, Listing>(&format!(
        "SELECT {COLUMNS} FROM consignment_listings l
         WHERE l.id=$1 AND l.server_id=$2 AND (l.seller_id=$3 OR ($3::int IS NULL AND NOT l.sold))"
    ))
    .bind(id)
    .bind(server)
    .bind(owner)
    .fetch_optional(pool)
    .await?;
    let Some(item) = found.and_then(|listing| listing.item()) else { return Ok(None) };
    let seller = sqlx::query_scalar::<_, String>(
        "SELECT c.charname FROM characters c JOIN consignment_listings l ON l.seller_id=c.id WHERE l.id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(seller.map(|seller| (seller, info(&item))))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    Category { category: u32, degree: u8 },
    Items(Vec<u32>),
}

pub(super) async fn search(
    pool: &PgPool,
    server: i32,
    filter: &Filter,
    page: u8,
    now: i64,
) -> Result<ConsignmentPage, sqlx::Error> {
    let (category, degree, items) = match filter {
        Filter::Category { category, degree } => (Some(*category as i32), i16::from(*degree), None),
        Filter::Items(items) => (None, 0, Some(items.iter().map(|&id| id as i32).collect::<Vec<_>>())),
    };
    let rows = sqlx::query_as::<_, (i32, String, i32, i16, i64, i64, i64)>(
        "SELECT l.id, c.charname, l.item_obj_id, l.amount, l.price, l.ends_at, count(*) OVER ()
         FROM consignment_listings l JOIN characters c ON c.id=l.seller_id
         WHERE l.server_id=$1 AND NOT l.sold AND l.ends_at>$2
           AND ($3::int IS NULL OR l.category=$3)
           AND ($4::smallint=0 OR l.degree=0 OR l.degree=$4)
           AND ($5::int[] IS NULL OR l.item_obj_id=ANY($5))
         ORDER BY l.price, l.id LIMIT $6 OFFSET $7",
    )
    .bind(server)
    .bind(now)
    .bind(category)
    .bind(degree)
    .bind(items)
    .bind(PAGE_ROWS as i64)
    .bind(i64::from(page) * PAGE_ROWS as i64)
    .fetch_all(pool)
    .await?;
    let pages = rows.first().map_or(0, |row| pages(row.6));
    let rows = rows
        .into_iter()
        .map(|(id, seller, reference, amount, price, ends_at, _)| ConsignmentRow {
            listing: id as u32,
            seller,
            state: state::SELLING,
            reference: reference as u32,
            amount: amount as u32,
            price: price as u64,
            ends_at,
        })
        .collect();
    Ok(ConsignmentPage::new(pages, rows))
}

pub(super) fn pages(rows: i64) -> u8 {
    let size = PAGE_ROWS as i64;
    u8::try_from((rows.max(0) + size - 1) / size).unwrap_or(u8::MAX)
}
