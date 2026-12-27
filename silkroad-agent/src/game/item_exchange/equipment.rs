//! A weapon or armour piece becomes another kind of the same series (758B).
//! Whatever was on it stays. See docs/systems/item-exchange.md.
use super::*;
use crate::game::alchemy::stones::carried_options;
use silkroad_protocol::item_exchange::EquipmentExchangeReply;

/// Words of an item code that can replace one another (004E9B2A to 004EA129).
/// The rest of the code stays, and with it the degree, the rank and the part.
const KINDS: [&[&str]; 6] = [
    &["CH_SWORD", "CH_BLADE", "CH_SPEAR", "CH_TBLADE", "CH_BOW"],
    &[
        "EU_SWORD", "EU_TSWORD", "EU_AXE", "EU_DARKSTAFF", "EU_TSTAFF", "EU_CROSSBOW", "EU_DAGGER", "EU_HARP",
        "EU_STAFF",
    ],
    &["CH_W_CLOTHES", "CH_W_LIGHT", "CH_W_HEAVY"],
    &["CH_M_CLOTHES", "CH_M_LIGHT", "CH_M_HEAVY"],
    &["EU_W_CLOTHES", "EU_W_LIGHT", "EU_W_HEAVY"],
    &["EU_M_CLOTHES", "EU_M_LIGHT", "EU_M_HEAVY"],
];
/// The client offers nothing above this degree (00E7BAF0).
const HIGHEST_DEGREE: u8 = 15;

pub(in crate::game) fn refusal(error: Error) -> EquipmentExchangeReply {
    EquipmentExchangeReply::Failure { error: code(error) }
}

/// The row of a code, the word and what follows it.
fn kind(code: &str) -> Option<(usize, &str, &str)> {
    let code = code.strip_prefix("ITEM_")?;
    KINDS.iter().enumerate().find_map(|(row, words)| {
        words.iter().find_map(|word| Some((row, *word, code.strip_prefix(word)?.strip_prefix('_')?)))
    })
}

fn same_series(old: &RefItemData, new: &RefItemData) -> bool {
    match (kind(old.code()), kind(new.code())) {
        (Some((row, word, rest)), Some((other_row, other, other_rest))) => {
            row == other_row && word != other && rest == other_rest
        },
        _ => false,
    }
}

/// 15 percent of the price of the old item, in the arithmetic of the client (00E7B5B0).
fn fee(item: &RefItemData) -> u64 {
    (item.price as f32 * 0.15) as u64
}

pub(super) fn exchange(
    mut requests: MessageReader<PlayerInputEvent<EquipmentExchangeRequest>>,
    mut players: Query<(&Client, &Player, &Position, &mut PlayerInventory, &GoldPouch, &Health, Occupied)>,
    npcs: Query<(&GameEntity, &Position, &NPC)>,
    tables: Option<Res<Coupons>>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, position, mut bag, gold, health, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        let near = npcs.iter().any(|(entity, place, npc)| {
            entity.unique_id == event.input.npc
                && npc.option_mask & (1 << NPC_MENU_BIT_EQUIPMENT_EXCHANGE) != 0
                && place.gap_to(position) < MAX_TARGET_DISTANCE
        });
        let mut draft = Draft::new(&bag, *gold);
        let planned = if bag.busy() {
            Err(Error::Busy)
        } else if near && free(player, health, occupied) {
            let items = tables.as_deref().map_or_else(WorldData::items, |tables| tables.1);
            convert(&mut draft, &event.input, items)
        } else {
            Err(Error::Unusable)
        };
        match planned {
            Ok(reply) => store.submit(event.player, player, &mut bag, draft, Receipt::EquipmentExchange(reply), client),
            Err(error) => client.send(refusal(error)),
        }
    }
}

fn convert(
    draft: &mut Draft,
    request: &EquipmentExchangeRequest,
    items: &'static DataMap<RefItemData>,
) -> Result<EquipmentExchangeReply, Error> {
    let bag = &mut draft.inventory;
    let slot = bag.slot_from_raw(request.slot).map_err(|_| Error::Unusable)?;
    if !matches!(slot, MainInventorySlot::Bag(_)) {
        return Err(Error::Unusable);
    }
    let old = *bag.get_item_at(slot).ok_or(Error::Unusable)?;
    let new = items.find_id(request.wanted).filter(|item| item.common.service).ok_or(Error::Unusable)?;
    let ItemTypeData::Equipment { upgrade_level, durability } = old.type_data else { return Err(Error::Unusable) };
    if old.upgrade_level() != 0
        || !old.reference.can_trade
        || old.reference.combat.degree() > HIGHEST_DEGREE
        || new.combat.degree() != old.reference.combat.degree()
        || !same_series(old.reference, new)
    {
        return Err(Error::Unusable);
    }
    let fee = fee(old.reference);
    if draft.gold.amount() < fee {
        return Err(Error::NotEnoughGold);
    }
    let mut item = Item { reference: new, ..old };
    item.set_magic(&carried_options(old.magic_options(), old.reference, new));
    // Another kind can have another maximum. The damage stays.
    let worn = old.max_durability().saturating_sub(old.durability());
    let left = if old.durability() == 0 { 0 } else { item.max_durability().saturating_sub(worn).max(1) };
    item.type_data = ItemTypeData::Equipment { upgrade_level, durability: durability.map(|_| left) };
    bag.remove_from_slot(slot).ok_or(Error::Unusable)?;
    bag.put_item_at(slot, item).map_err(|_| Error::Unusable)?;
    draft.gold.spend(fee);
    draft.debits.push(InventoryOperationResult::success_remove_item(request.slot));
    draft.debits.push(InventoryOperationResult::success_gain_item(request.slot, build_item_content_data(&item)));
    Ok(EquipmentExchangeReply::Success { slot: request.slot })
}

#[cfg(test)]
#[path = "equipment_tests.rs"]
mod tests;
