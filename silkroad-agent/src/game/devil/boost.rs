//! Awakening Enhancement Scroll: a spirit in the bag gets a random number of
//! extra levels for some hours. The spirit keeps its own enhancement level.
use super::{ability, bag_slot, expiry, is_spirit, CATALOG};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item};
use silkroad_protocol::companions::{BagItemUpdate, ItemBindings};
use silkroad_protocol::inventory::{InventoryItemBindingData, ItemUseRequest, ItemUseResponse};

const SCROLL: TypeId = TypeId(3, 3, 3, 17);
/// The last row of refabilitybyitemoptleveldata. No spirit has more levels.
const HIGHEST: u8 = 10;

/// Errors of B04C, from the table at 00CDE1B2.
const INVALID_ITEM: u16 = 0x1803;
/// "You have failed to enhance Awakening Item"
const FAILED: u16 = 0x18DD;
/// "Awakening items for events cannot be reinforced."
const EVENT_SPIRIT: u16 = 0x18DE;
/// "The item can be used after awakening."
const NOT_AWAKE: u16 = 0x18F8;

pub(in crate::game) fn handles(kind: TypeId) -> bool {
    kind == SCROLL
}

// A spirit has no sockets, so its first socket word is free and already travels
// with the item through every bag and table. A word below -1 is no socket for
// any other reader. It holds the levels and the Unix time of the end.
fn stored(levels: u8, end: u32) -> i64 {
    -((i64::from(levels) << 32) | i64::from(end))
}

/// Extra levels and the seconds that are left.
fn at(item: &Item, time: u64) -> Option<(u8, u32)> {
    let word = item.sockets[0];
    if word >= -1 || !is_spirit(item) {
        return None;
    }
    let word = word.unsigned_abs();
    let left = (word & u64::from(u32::MAX)).checked_sub(time).filter(|&left| left > 0)?;
    Some((u8::try_from(word >> 32).ok()?, u32::try_from(left).ok()?))
}

/// The level whose abilities the spirit has now.
pub(super) fn level(item: &Item) -> u8 {
    let own = item.upgrade_level();
    at(item, super::now()).map_or(own, |(extra, _)| own.saturating_add(extra).min(HIGHEST.max(own)))
}

fn binding_at(item: &Item, time: u64) -> InventoryItemBindingData {
    at(item, time).map_or_else(
        || InventoryItemBindingData::new(3, 0),
        |(levels, seconds)| InventoryItemBindingData::timed(levels, seconds),
    )
}

/// The third binding list of an item.
pub(crate) fn binding(item: &Item) -> InventoryItemBindingData {
    binding_at(item, super::now())
}

/// `roll` gets the highest possible number of levels and returns 1 up to it.
pub(in crate::game) fn use_scroll(
    inv: &mut Inventory,
    request: &ItemUseRequest,
    player_level: u8,
    time: u64,
    roll: impl FnOnce(u8) -> u8,
) -> Result<(ItemUseResponse, BagItemUpdate), u16> {
    let raw = request.slot & 0x7f;
    let slot = bag_slot(inv, raw).ok_or(INVALID_ITEM)?;
    let scroll = inv.get_item_at(slot).ok_or(INVALID_ITEM)?.reference;
    let duration = u32::try_from(scroll.params[0]).ok().filter(|&seconds| seconds > 0);
    if scroll.common.type_id != SCROLL
        || request.kind() != SCROLL.to_packed_le_bytes()
        || !scroll.common.service
        || scroll.required_level.is_some_and(|needed| needed.get() > player_level)
    {
        return Err(INVALID_ITEM);
    }
    let (Some(duration), &[raw_target]) = (duration, request.extra.as_slice()) else {
        return Err(INVALID_ITEM);
    };
    // A worn spirit is not in the bag and is refused here.
    let target = bag_slot(inv, raw_target).ok_or(INVALID_ITEM)?;
    let mut spirit = *inv.get_item_at(target).ok_or(INVALID_ITEM)?;
    ability(&spirit).ok_or(INVALID_ITEM)?;
    // Spirits for events have no row above their first level.
    let id = spirit.reference.common.ref_id;
    if !CATALOG.get().is_some_and(|data| data.items.contains_key(&(id, HIGHEST))) {
        return Err(EVENT_SPIRIT);
    }
    if !expiry(&spirit).is_some_and(|end| end > time) {
        return Err(NOT_AWAKE);
    }
    let room = HIGHEST.saturating_sub(spirit.upgrade_level());
    if room == 0 || at(&spirit, time).is_some() {
        return Err(FAILED);
    }
    let end = u32::try_from(time).ok().and_then(|now| now.checked_add(duration)).ok_or(INVALID_ITEM)?;
    spirit.sockets[0] = stored(roll(room).clamp(1, room), end);
    inv.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    inv.put_item_at(target, spirit).map_err(|_| INVALID_ITEM)?;
    let used = ItemUseResponse::Success {
        slot: raw,
        remaining_amount: inv.get_item_at(slot).map_or(0, Item::stack_size),
        type_id: request.type_id,
    };
    let bindings = ItemBindings {
        sockets: InventoryItemBindingData::sockets(&spirit.sockets),
        advanced: InventoryItemBindingData::advanced(spirit.advanced),
        timed: binding_at(&spirit, time),
        fourth: InventoryItemBindingData::new(4, 0),
    };
    let update = BagItemUpdate::bindings(raw_target, bindings);
    Ok((used, update))
}

#[cfg(test)]
#[path = "boost_tests.rs"]
mod tests;
