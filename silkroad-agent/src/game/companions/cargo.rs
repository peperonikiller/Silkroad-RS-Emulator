//! Trade goods. They exist only in the bag of a transport: a merchant loads
//! them there and another one takes them from there.
use super::pet::{Kind, Pet};
use super::*;
use crate::world::{ShopOffer, WorldData};
use silkroad_game_base::ItemTypeData;
use silkroad_protocol::inventory::{
    InventoryOperationError as Error, InventoryOperationRequest as Operation, InventoryOperationResponseData as Reply,
    RentInfo,
};

/// Local choice: how far the transport may be from its owner in a trade.
pub(super) const TRADE_RANGE: f32 = 200.0;

/// Whether a merchant may put this offer into the main bag.
pub(crate) fn may_buy(enabled: bool, shop: u32, operation: &Operation) -> Result<(), Error> {
    let Operation::BuyItem { tab, slot, .. } = *operation else { return Ok(()) };
    let item = WorldData::get_npc_shop_item(shop, tab, slot).and_then(|offer| WorldData::items().find_id(offer.item_id));
    let Some(item) = item else { return Ok(()) };
    let special = is_trade_goods(item) || is_companion_scroll(item);
    if special && !enabled {
        return Err(Error::InvalidTarget);
    }
    if is_trade_goods(item) { Err(Error::NoTransport) } else { Ok(()) }
}

/// Whether goods of this kind come from this merchant. Bringing them back to
/// where they are sold is no trade.
pub(super) fn sold_here(shop: u32, goods: u32) -> bool {
    (0..16).any(|tab| (0..100).any(|slot| WorldData::get_npc_shop_item(shop, tab, slot).is_some_and(|offer| offer.item_id == goods)))
}

/// A checked trade: the cargo and the wallet afterwards, and what to answer.
pub(super) struct Deal {
    pub pet: Pet,
    pub gold: u64,
    pub reply: Reply,
}

/// The shop list of the merchant decides about goods and price. A merchant who
/// sells no goods does not buy any either.
pub(super) fn plan(
    buyer: u32, mut pet: Pet, gold: u64, operation: Operation, shop: u32,
    offer: impl Fn(u8, u8) -> Option<(&'static ShopOffer, &'static RefItemData)>,
) -> Result<Deal, Error> {
    if pet.kind != Kind::Transport {
        return Err(Error::NoTransport);
    }
    let goods = |tab, slot| offer(tab, slot).filter(|(_, item)| is_trade_goods(item) && item.common.service);
    match operation {
        Operation::BuyCargo { pet: uid, tab, slot, amount, .. } => {
            let (offer, reference) = goods(tab, slot).ok_or(Error::InvalidTarget)?;
            if amount == 0 || amount > reference.max_stack_size || offer.units != 1 || !offer.tokens.is_empty() {
                return Err(Error::InvalidTarget);
            }
            let price = offer.gold.checked_mul(u64::from(amount)).filter(|&price| price > 0).ok_or(Error::InvalidTarget)?;
            let gold = gold.checked_sub(price).ok_or(Error::NotEnoughGold)?;
            let bought = Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference,
                // Consumable cargo has no equipment variance on the wire.
                // The persisted stack key keeps different buyers' goods apart.
                variance: Some(u64::from(buyer)),
                type_data: ItemTypeData::Consumable { amount },
            };
            // The client replaces one slot with the count in the answer.
            let fits = |held: &Item| {
                held.same_stack_kind(&bought) && held.stack_size() + amount <= reference.max_stack_size
            };
            let partial = pet.bag.items().find(|(_, held)| fits(held)).map(|(at, held)| (at, held.stack_size()));
            let (at, held) = partial
                .or_else(|| (0..pet.bag.size()).find(|&at| pet.bag.get(at).is_none()).map(|at| (at, 0)))
                .ok_or(Error::CompanionBagFull)?;
            let total = held + amount;
            pet.bag.set(at, Some(Item { type_data: ItemTypeData::Consumable { amount: total }, ..bought }));
            let reply = Reply::BuyCargo {
                pet: uid, tab, slot, amount: total, destinations: vec![at], rent_info: vec![RentInfo::Empty],
            };
            Ok(Deal { pet, gold, reply })
        },
        Operation::SellCargo { .. } => {
            // More tabs and slots than any shop list has.
            if !(0..16).any(|tab| (0..100).any(|slot| goods(tab, slot).is_some())) {
                return Err(Error::NoTradeGoodsDealer);
            }
            sell(pet, gold, operation, shop)
        },
        _ => Err(Error::InvalidTarget),
    }
}

/// Take goods out of a transport for a buyer who is known to want them.
pub(super) fn sell(mut pet: Pet, gold: u64, operation: Operation, shop: u32) -> Result<Deal, Error> {
    match operation {
        Operation::SellCargo { pet: uid, slot, amount, npc_unique_id } if pet.kind == Kind::Transport => {
            let held = *pet.bag.get(slot).ok_or(Error::InvalidTarget)?;
            let left = held.stack_size().checked_sub(amount).filter(|_| amount > 0).ok_or(Error::InvalidTarget)?;
            // Resolve the same validated catalog used for the 30E3 preview.
            // A quote cannot make a non-saleable item saleable.
            if !is_trade_goods(held.reference) || !held.reference.common.service {
                return Err(Error::InvalidTarget);
            }
            let gold = held
                .reference
                .npc_sell_price
                .filter(|&base| base > 0)
                .map(|base| super::quotes::price(shop, held.reference.common.ref_id).map_or(base, u64::from))
                .and_then(|price| price.checked_mul(u64::from(amount)))
                .filter(|&price| price > 0)
                .and_then(|price| gold.checked_add(price))
                .filter(|&gold| gold <= i64::MAX as u64)
                .ok_or(Error::Indisposable)?;
            let rest = Item { type_data: ItemTypeData::Consumable { amount: left }, ..held };
            pet.bag.set(slot, (left > 0).then_some(rest));
            Ok(Deal { pet, gold, reply: Reply::SellCargo { pet: uid, slot, amount, npc_unique_id, buyback_slot: 0 } })
        },
        _ => Err(Error::InvalidTarget),
    }
}
