//! Scrolls that undo a choice: taking back the spent stat points, and turning armor of one
//! gender into the same armor of the other. Both use the normal 704C. See
//! docs/systems/remaking-scrolls.md.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::StatPoints;
use crate::game::inventory::checkout::{Draft, Progress, Receipt};
use silkroad_agent_persistence::SavedStats;
use silkroad_data::itemdata::{RefBiologicalType, RefItemData};
use silkroad_data::{DataEntry, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, MainInventorySlot};
use silkroad_protocol::companions::BagItemUpdate;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};

#[cfg(test)]
#[path = "remaking_tests.rs"]
mod tests;

const INVALID_ITEM: u16 = 0x1803;
const LEVEL_MISMATCH: u16 = 0x1810;
/// The three refusals of the client for the gender scroll (00CDEE04 to 00CDEE2A).
const WORN: u16 = 0x1882;
const DEGREE_TOO_HIGH: u16 = 0x1883;
const WRONG_TARGET: u16 = 0x1884;

const GENDER_SCROLL: TypeId = TypeId(3, 3, 13, 8);
const STAT_SCROLL: TypeId = TypeId(3, 3, 13, 13);
/// First parameter of a stat scroll. The skill scroll of the same type has 5 and asks with 74F8.
const TAKES_BACK_STATS: isize = 2;
/// A new character has this much of both stats. Every level adds one.
const FIRST_LEVEL_STAT: u16 = 20;

pub(super) fn handles(item: &RefItemData) -> bool {
    item.common.type_id == GENDER_SCROLL
        || item.common.type_id == STAT_SCROLL && item.params[0] == TAKES_BACK_STATS
}

pub(super) fn plan(
    items: &'static DataMap<RefItemData>,
    bag: &PlayerInventory,
    gold: GoldPouch,
    request: &ItemUseRequest,
    highest_level: u8,
    points: &StatPoints,
) -> Result<(Draft, Receipt), u16> {
    let slot = bag_slot(bag, request.slot & 0x7f).ok_or(INVALID_ITEM)?;
    let scroll = bag.get_item_at(slot).ok_or(INVALID_ITEM)?.reference;
    if !scroll.common.service || !handles(scroll) || !request.is_for(scroll.common.type_id) {
        return Err(INVALID_ITEM);
    }
    let mut draft = Draft::new(bag, gold);
    let update = if scroll.common.type_id == STAT_SCROLL {
        if !request.extra.is_empty() {
            return Err(INVALID_ITEM);
        }
        if scroll.required_level.is_some_and(|least| highest_level < least.get())
            || scroll.equip_requirements.up_to.is_some_and(|most| highest_level > most.get())
        {
            return Err(LEVEL_MISMATCH);
        }
        draft.progress = Some(spent_points(points, highest_level).ok_or(INVALID_ITEM)?);
        None
    } else {
        let [target] = request.extra[..] else { return Err(INVALID_ITEM) };
        let place = bag_slot(bag, target).ok_or(WORN)?;
        let armor = *bag.get_item_at(place).ok_or(WRONG_TARGET)?;
        let other = other_gender(items, &armor, scroll.params[0])?;
        draft.inventory.put_item_at(place, Item { reference: other, ..armor }).map_err(|_| WRONG_TARGET)?;
        Some(BagItemUpdate::item(target, other.common.ref_id))
    };
    draft.inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    let used = ItemUseResponse::Success {
        slot: request.slot & 0x7f,
        remaining_amount: draft.inventory.get_item_at(slot).map_or(0, Item::stack_size),
        type_id: request.type_id,
    };
    Ok((draft, update.map_or(Receipt::Spirit(used), |update| Receipt::SpiritBoost(used, update))))
}

fn bag_slot(bag: &PlayerInventory, raw: u8) -> Option<MainInventorySlot> {
    bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))
}

/// Everything above the stats that the highest level alone gives. `None` if nothing was spent.
fn spent_points(points: &StatPoints, highest_level: u8) -> Option<Progress> {
    let least = FIRST_LEVEL_STAT + u16::from(highest_level.max(1)) - 1;
    let stats = points.stats();
    let strength = stats.strength().saturating_sub(least);
    let intelligence = stats.intelligence().saturating_sub(least);
    (strength > 0 || intelligence > 0).then(|| Progress::Stats {
        strength,
        intelligence,
        left: SavedStats {
            strength: stats.strength() - strength,
            intelligence: stats.intelligence() - intelligence,
            points: points.remaining_points().saturating_add(strength).saturating_add(intelligence),
        },
    })
}

/// The codes of the two versions differ in one letter.
fn other_gender(
    items: &'static DataMap<RefItemData>,
    armor: &Item,
    highest_degree: isize,
) -> Result<&'static RefItemData, u16> {
    let data = armor.reference;
    let (from, to, wanted) = match data.biological_type {
        RefBiologicalType::Male => ("_M_", "_W_", RefBiologicalType::Female),
        RefBiologicalType::Female => ("_W_", "_M_", RefBiologicalType::Male),
        _ => return Err(WRONG_TARGET),
    };
    if !matches!(data.common.type_id, TypeId(3, 1, 1..=3 | 9..=11, _)) {
        return Err(WRONG_TARGET);
    }
    if isize::from(data.combat.degree()) > highest_degree {
        return Err(DEGREE_TOO_HIGH);
    }
    items
        .find_code(&data.code().replacen(from, to, 1))
        .filter(|other| {
            other.common.service && other.common.type_id == data.common.type_id && other.biological_type == wanted
        })
        .ok_or(WRONG_TARGET)
}
