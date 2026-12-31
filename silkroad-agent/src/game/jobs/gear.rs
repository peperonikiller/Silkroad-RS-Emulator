//! The job equipment window of iSRO 1.696: eleven cells for the crafted gear of
//! a hunter or thief (item types 3/4/1 to 3/4/6). See docs/systems/jobs.md.
use super::{job_type, side_of, Career, JobType};
use silkroad_definitions::{inventory::EquipmentSlot, TypeId};
use silkroad_game_base::{Inventory, Item, MainInventorySlot};
use silkroad_protocol::inventory::{InventoryOperationError as Error, InventoryOperationResponseData as Reply};

pub(crate) const CELLS: u8 = 11;
const LEFT_RING: u8 = 9;
const RIGHT_RING: u8 = 10;
/// 00D986B0 knows the raw slots 17 to 119 as bag cells.
const LAST_BAG_SLOT: u8 = 119;

/// The position in the window, or nothing for all other slots.
pub(crate) fn cell(slot: MainInventorySlot) -> Option<u8> {
    slot.is_job().then(|| slot.as_raw() - EquipmentSlot::JobHead as u8)
}

fn slot_of(cell: u8) -> Option<MainInventorySlot> {
    let raw = (EquipmentSlot::JobHead as u8).checked_add(cell).filter(|_| cell < CELLS)?;
    MainInventorySlot::from_raw(raw).ok()
}

/// Whose gear it is and the first cell for it (00AEDAE5 to 00AEDBE2).
fn kind(item: &Item) -> Option<(JobType, u8)> {
    let TypeId(3, 4, group, part) = item.reference.common.type_id else { return None };
    let side = if group <= 3 { JobType::Hunter } else { JobType::Thief };
    let cell = match (group, part) {
        // Head, shoulder, chest, legs, hands, feet. The table is 00AEE080.
        (1 | 4, 1..=6) => [0, 2, 1, 4, 3, 5][usize::from(part) - 1],
        (2 | 5, 1) => 6,
        (3 | 6, 1) => 7,
        (3 | 6, 2) => 8,
        (3 | 6, 3) => LEFT_RING,
        _ => return None,
    };
    Some((side, cell))
}

fn fits(item: &Item, cell: u8) -> bool {
    kind(item).is_some_and(|(_, own)| own == cell || (own == LEFT_RING && cell == RIGHT_RING))
}

/// The gear that adds to the values of the character. Local reading: only while
/// the outfit of the same job is worn, because nobody has a job without it.
pub(crate) fn counted(inventory: &Inventory) -> impl Iterator<Item = &Item> {
    let side = side_of(inventory);
    inventory
        .job_items()
        .map(|(_, item)| item)
        .filter(move |item| side.is_some() && kind(item).map(|(own, _)| own) == side && !item.broken())
}

fn may_wear(item: &Item, career: &Career, job: i16) -> Result<(), Error> {
    let (side, _) = kind(item).ok_or(Error::EquipItemErr)?;
    if side != job_type(job) {
        return Err(Error::OutfitNotAllowed);
    }
    // The first requirement is of type 3 (thief) or 4 (hunter), so it means the job level.
    if career.level() < item.reference.equip_requirements.level {
        return Err(Error::JobLevelTooLow);
    }
    if item.broken() {
        return Err(Error::BrokenEquipment);
    }
    Ok(())
}

/// Put gear on or take it off on a draft. A piece in the way changes places.
pub(crate) fn change(
    inventory: &mut Inventory, career: &Career, job: i16, bag: u8, cell: u8, equip: bool,
) -> Result<Reply, Error> {
    let place = inventory
        .slot_from_raw(bag)
        .ok()
        .filter(|slot| matches!(slot, MainInventorySlot::Bag(_)) && bag <= LAST_BAG_SLOT)
        .ok_or(Error::InvalidTarget)?;
    let worn = slot_of(cell).ok_or(Error::InvalidTarget)?;
    let incoming = inventory.get_item_at(place);
    if equip && incoming.is_none() || !equip && inventory.get_item_at(worn).is_none() {
        return Err(Error::InvalidTarget);
    }
    if let Some(item) = incoming {
        if !fits(item, cell) {
            return Err(Error::EquipItemErr);
        }
        may_wear(item, career, job)?;
    }
    let (from, to) = if equip { (place, worn) } else { (worn, place) };
    let amount = inventory.move_item(from, to, 1).map_err(|_| Error::InvalidTarget)?;
    Ok(if equip { Reply::EquipJob { bag, cell, amount } } else { Reply::UnequipJob { cell, bag, amount } })
}
