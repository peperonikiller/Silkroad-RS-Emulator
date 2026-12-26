//! The avatar window of iSRO 1.696. Clothes and the Devil's Spirit share the
//! transactional inventory on disk but have their own cells in messages.
use super::equipment::{move_player_item, Wearer};
use silkroad_definitions::{inventory::EquipmentSlot, TypeId};
use silkroad_game_base::{Inventory, Item, MainInventorySlot};
use silkroad_protocol::inventory::{
    AdditionalMove, CharacterSpawnItemData, InventoryOperationError as Error, InventoryOperationResponseData as Reply,
};

/// Client 00AE9560: TypeID4 - 1 for clothes and 3 + TypeID4 for the spirit.
const CELLS: [EquipmentSlot; 5] =
    [HAT, DRESS, ATTACHMENT, EquipmentSlot::AvatarExtra, super::devil::SLOT];
const HAT: EquipmentSlot = EquipmentSlot::Extra13;
const DRESS: EquipmentSlot = EquipmentSlot::Extra14;
const ATTACHMENT: EquipmentSlot = EquipmentSlot::Extra15;
const SPIRIT_CELL: u8 = 4;
/// 00D986B0 knows the raw slots 17 to 119 as bag cells.
const LAST_BAG_SLOT: u8 = 119;

/// The position in the avatar window, or nothing for all other slots.
pub(crate) fn cell(slot: MainInventorySlot) -> Option<u8> {
    let MainInventorySlot::Equipment(slot) = slot else { return None };
    CELLS.iter().position(|&held| held == slot).map(|cell| cell as u8)
}

fn own_cell(item: &Item) -> Option<u8> {
    match item.reference.common.type_id {
        TypeId(3, 1, 13, part @ 1..=4) => Some(part - 1),
        TypeId(3, 1, 14, 1) => Some(SPIRIT_CELL),
        _ => None,
    }
}

fn worn(inventory: &Inventory, cell: u8) -> Option<&Item> {
    inventory.get_equipment_item(*CELLS.get(usize::from(cell))?)
}

/// What other players see, in the order of the cells.
pub(crate) fn visible(inventory: &Inventory) -> Vec<CharacterSpawnItemData> {
    (0..)
        .take(CELLS.len())
        .filter_map(|cell| worn(inventory, cell).filter(|item| cell != SPIRIT_CELL || super::devil::active(item)))
        .map(|item| CharacterSpawnItemData::new(item.reference.common.ref_id, item.upgrade_level()))
        .collect()
}

fn bag_slot(inventory: &Inventory, raw: u8) -> Option<MainInventorySlot> {
    let slot = inventory.slot_from_raw(raw).ok()?;
    (matches!(slot, MainInventorySlot::Bag(_)) && raw <= LAST_BAG_SLOT).then_some(slot)
}

/// An attachment needs a dress that has a place for it (00AED4E0, 00AEF0C2).
fn holds_attachment(dress: Option<&Item>) -> bool {
    dress.is_some_and(|dress| dress.reference.combat.allows_attachment)
}

/// Dress or undress on a draft. A refusal can leave the draft half done, so
/// the caller must drop it.
pub(super) fn change(
    inventory: &mut Inventory,
    wearer: Wearer,
    bag: u8,
    asked: u8,
    equip: bool,
) -> Result<Reply, Error> {
    let source = bag_slot(inventory, bag).ok_or(Error::InvalidTarget)?;
    let incoming = inventory.get_item_at(source);
    let avatar = if equip {
        let own = incoming.ok_or(Error::InvalidTarget).and_then(|item| own_cell(item).ok_or(Error::EquipItemErr))?;
        // A right click names the first empty cell and not the one of the item
        // (00AED4E0), so any clothes cell stands for the right one.
        if asked > SPIRIT_CELL || (own == SPIRIT_CELL) != (asked == SPIRIT_CELL) {
            return Err(Error::EquipItemErr);
        }
        own
    } else {
        if worn(inventory, asked).is_none() {
            return Err(Error::InvalidTarget);
        }
        if incoming.is_some_and(|item| own_cell(item) != Some(asked)) {
            return Err(Error::EquipItemErr);
        }
        asked
    };
    let slot = CELLS[usize::from(avatar)];
    if incoming.is_some() && slot == ATTACHMENT && !holds_attachment(inventory.get_equipment_item(DRESS)) {
        return Err(Error::EquipItemErr);
    }
    let amount = if equip {
        move_player_item(inventory, wearer, source, slot.into(), 1)?
    } else {
        move_player_item(inventory, wearer, slot.into(), source, 1)?
    };

    let mut additional = Vec::new();
    if slot == DRESS
        && inventory.get_equipment_item(ATTACHMENT).is_some()
        && !holds_attachment(inventory.get_equipment_item(DRESS))
    {
        // Only the reply to undressing may carry more rows (00D9D448).
        if equip {
            return Err(Error::EquipItemErr);
        }
        let free = inventory.empty_slot().filter(|free| free.as_raw() <= LAST_BAG_SLOT).ok_or(Error::InventoryFull)?;
        let amount = move_player_item(inventory, wearer, ATTACHMENT.into(), free, 1)?;
        let avatar = cell(ATTACHMENT.into()).ok_or(Error::InvalidTarget)?;
        additional.push(AdditionalMove::UnequipAvatar { avatar, bag: free.as_raw(), amount });
    }
    Ok(if equip {
        Reply::EquipAvatar { bag, avatar, amount, additional }
    } else {
        Reply::UnequipAvatar { avatar, bag, amount, additional }
    })
}

#[cfg(test)]
#[path = "avatars_tests.rs"]
mod tests;
