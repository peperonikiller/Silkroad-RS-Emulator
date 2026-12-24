//! One stall and the rules for its content. Nothing here touches the world.
use crate::comp::pos::Position;
use crate::game::chest::build_item_content_data;
use crate::game::exchange::{Error as BagError, OfferedItem};
use bevy::prelude::Entity;
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::stall::{error, StallGood, StallGoods, STALL_SLOTS};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// From the client's own text for a full stall.
pub(super) const VISITOR_LIMIT: usize = 8;
/// From the client's own text for a wrong price.
pub(super) const PRICE_LIMIT: u64 = 1_000_000_000;
/// Local choice. A purchase names only a place in the window. After the goods
/// have changed, a buyer needs a moment to see what is there now.
pub(super) const REOPEN_DELAY: Duration = Duration::from_secs(2);

/// Counts every good that is offered or changed.
static OFFERS: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy)]
pub(super) struct Good {
    /// New after every change, so a search result never fits a later offer.
    pub offer: u64,
    /// The whole bag slot as it was when the owner offered it.
    pub offered: OfferedItem,
    /// Only the part that is for sale.
    pub item: Item,
    pub amount: u16,
    /// For the whole amount.
    pub price: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Visitor {
    pub entity: Entity,
    pub uid: u32,
}

pub(super) struct Stall {
    pub uid: u32,
    pub title: String,
    pub greeting: String,
    pub spot: Position,
    pub visitors: Vec<Visitor>,
    /// The buyer whose purchase is being saved.
    pub selling_to: Option<Entity>,
    /// Close as soon as no purchase is being saved.
    pub ending: bool,
    /// The stored state is unknown, so the bag stays locked until a reload.
    pub keep_locked: bool,
    goods: [Option<Good>; STALL_SLOTS],
    open: bool,
    altered: bool,
    sells_from: Duration,
}

impl Stall {
    pub fn new(uid: u32, title: String, greeting: String, spot: Position) -> Self {
        Self {
            uid,
            title,
            greeting,
            spot,
            visitors: Vec::new(),
            selling_to: None,
            ending: false,
            keep_locked: false,
            goods: [None; STALL_SLOTS],
            open: false,
            altered: false,
            sells_from: Duration::ZERO,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open && !self.ending
    }

    pub fn audience(&self, owner: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::once(owner).chain(self.visitors.iter().map(|visitor| visitor.entity))
    }

    /// Content and price stay fixed while anybody can buy.
    fn editable(&self) -> Result<(), u16> {
        if self.open || self.selling_to.is_some() || self.ending {
            return Err(error::BUSY);
        }
        Ok(())
    }

    fn place(&mut self, slot: u8) -> Result<&mut Option<Good>, u16> {
        self.goods.get_mut(usize::from(slot)).ok_or(error::NOTHING_TO_SELL)
    }

    pub fn add(&mut self, bag: &Inventory, slot: u8, bag_slot: u8, amount: u16, price: u64) -> Result<(), u16> {
        self.editable()?;
        if self.goods.iter().flatten().any(|good| good.offered.raw() == bag_slot) || self.place(slot)?.is_some() {
            return Err(error::ITEM_LOCKED);
        }
        let good = offer(bag, bag_slot, amount, price)?;
        *self.place(slot)? = Some(good);
        self.altered = true;
        Ok(())
    }

    pub fn change(&mut self, bag: &Inventory, slot: u8, amount: u16, price: u64) -> Result<(), u16> {
        self.editable()?;
        let place = self.place(slot)?;
        let good = place.as_ref().ok_or(error::NOTHING_TO_SELL)?;
        *place = Some(offer(bag, good.offered.raw(), amount, price)?);
        self.altered = true;
        Ok(())
    }

    pub fn remove(&mut self, slot: u8) -> Result<(), u16> {
        self.editable()?;
        self.place(slot)?.take().ok_or(error::NOTHING_TO_SELL)?;
        self.altered = true;
        Ok(())
    }

    pub fn set_open(&mut self, open: bool, now: Duration) -> Result<(), u16> {
        if self.selling_to.is_some() || self.ending {
            return Err(error::BUSY);
        }
        if open && self.goods.iter().flatten().next().is_none() {
            return Err(error::NOTHING_TO_SELL);
        }
        if open && !self.open && std::mem::take(&mut self.altered) {
            self.sells_from = now + REOPEN_DELAY;
        }
        self.open = open;
        Ok(())
    }

    /// The good that a visitor may buy right now.
    pub fn for_sale(&self, slot: u8, now: Duration) -> Result<Good, u16> {
        if self.ending {
            return Err(error::MARKET_CLOSED);
        }
        if !self.open || now < self.sells_from {
            return Err(error::INVALID_HOST_STATE);
        }
        if self.selling_to.is_some() {
            return Err(error::BUSY);
        }
        self.goods.get(usize::from(slot)).copied().flatten().ok_or(error::NOTHING_TO_SELL)
    }

    /// What the stall network lists: place and good of an open stall.
    pub fn listed(&self) -> impl Iterator<Item = (u8, &Good)> {
        (0u8..).zip(&self.goods).filter(|_| self.is_open()).filter_map(|(slot, good)| Some((slot, good.as_ref()?)))
    }

    pub fn sold(&mut self, slot: u8) {
        if let Some(place) = self.goods.get_mut(usize::from(slot)) {
            *place = None;
        }
    }

    pub fn goods(&self) -> StallGoods {
        StallGoods(
            self.goods
                .iter()
                .zip(0u8..)
                .filter_map(|(good, slot)| {
                    let good = good.as_ref()?;
                    Some(StallGood {
                        slot,
                        rent: crate::game::devil::rent(&good.item),
                        content: build_item_content_data(&good.item),
                        bag_slot: good.offered.raw(),
                        amount: good.amount,
                        price: good.price,
                    })
                })
                .collect(),
        )
    }
}

fn offer(bag: &Inventory, bag_slot: u8, amount: u16, price: u64) -> Result<Good, u16> {
    if !(1..=PRICE_LIMIT).contains(&price) {
        return Err(error::INVALID_PRICE);
    }
    let offered = OfferedItem::from_bag(bag, bag_slot).map_err(|error| match error {
        BagError::MissingItem => error::NOTHING_TO_SELL,
        _ => error::ITEM_LOCKED,
    })?;
    let mut item = *bag
        .get_item_at(MainInventorySlot::Bag(offered.slot))
        .ok_or(error::NOTHING_TO_SELL)?;
    if amount == 0 || amount > item.stack_size() {
        return Err(error::NOTHING_TO_SELL);
    }
    if let ItemTypeData::Consumable { amount: total } = &mut item.type_data {
        *total = amount;
    }
    Ok(Good { offer: OFFERS.fetch_add(1, Ordering::Relaxed), offered, item, amount, price })
}
