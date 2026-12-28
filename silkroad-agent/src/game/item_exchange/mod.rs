//! Coupons for Magic POP Guide Gori (7591). One coupon and what it brings are
//! one checkout transaction. See docs/systems/item-exchange.md.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::game::alchemy::processing::{deposit, output, set_assimilation, ProcessError};
use crate::game::chest::build_item_content_data;
use crate::game::companions::is_used_scroll;
use crate::game::crafting::{free, Occupied};
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::WorldData;
use bevy::prelude::*;
use catalog::{catalog, Catalog, Gift};
use rand::{Rng, RngExt};
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataEntry, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::inventory::{InventoryOperationError as Error, InventoryOperationResult};
use silkroad_protocol::item_exchange::{
    EquipmentExchangeRequest, ItemExchangeReply, ItemExchangeRequest, NPC_MENU_BIT_EQUIPMENT_EXCHANGE,
    NPC_MENU_BIT_ITEM_EXCHANGE,
};

pub(crate) mod catalog;
pub(in crate::game) mod equipment;
#[cfg(test)]
mod tests;

/// The texts of the coupons send the player to this NPC.
const EXCHANGER: &str = "NPC_CH_GACHA_OPERATOR";

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<ItemExchangeRequest>>()
        .add_message::<PlayerInputEvent<EquipmentExchangeRequest>>()
        .add_systems(
        Update,
        (advertise, exchange, equipment::exchange)
            .chain()
            .after(checkout::finish)
            .run_if(|settings: Res<GameConfig>| settings.systems.item_extras),
    );
}

pub(in crate::game) fn refusal(error: Error) -> ItemExchangeReply {
    ItemExchangeReply::Failure { error: code(error) }
}

fn code(error: Error) -> u16 {
    match error {
        Error::Busy => 0x181e,
        Error::InventoryFull => 0x1807,
        Error::NotEnoughGold => 0x180f,
        _ => 0x183e,
    }
}

/// Show "Exchange items." and the exchange of equipment in the menu of the NPC.
fn advertise(mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    let coupons = catalog().is_some_and(|coupons| !coupons.is_empty());
    for (entity, mut npc) in &mut npcs {
        if WorldData::characters().find_id(entity.ref_id).is_some_and(|data| data.code() == EXCHANGER) {
            npc.option_mask |= u64::from(coupons) << NPC_MENU_BIT_ITEM_EXCHANGE | 1 << NPC_MENU_BIT_EQUIPMENT_EXCHANGE;
        }
    }
}

/// The tables of the running server. Tests bring their own.
#[derive(Resource, Clone, Copy)]
struct Coupons(&'static Catalog, &'static DataMap<RefItemData>);

fn exchange(
    mut requests: MessageReader<PlayerInputEvent<ItemExchangeRequest>>,
    mut players: Query<(&Client, &Player, &Position, &mut PlayerInventory, &GoldPouch, &Health, Occupied)>,
    npcs: Query<(&Position, &NPC)>,
    tables: Option<Res<Coupons>>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, position, mut bag, gold, health, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        // The request does not name the NPC, so any one that offers this counts.
        let near = npcs.iter().any(|(place, npc)| {
            npc.option_mask & (1 << NPC_MENU_BIT_ITEM_EXCHANGE) != 0
                && place.gap_to(position) < MAX_TARGET_DISTANCE
        });
        let mut draft = Draft::new(&bag, *gold);
        let tables = tables.as_deref().copied().or_else(|| Some(Coupons(catalog()?, WorldData::items())));
        let planned = match tables {
            Some(_) if bag.busy() => Err(Error::Busy),
            Some(Coupons(catalog, items)) if near && free(player, health, occupied) => {
                redeem(&mut draft, catalog, &event.input, items, &mut rand::rng())
            },
            _ => Err(Error::Unusable),
        };
        match planned {
            Ok(reply) => store.submit(event.player, player, &mut bag, draft, Receipt::ItemExchange(reply), client),
            Err(error) => client.send(refusal(error)),
        }
    }
}

/// Take one coupon and put its gift into the bag.
fn redeem(
    draft: &mut Draft,
    catalog: &Catalog,
    request: &ItemExchangeRequest,
    items: &'static DataMap<RefItemData>,
    rng: &mut impl Rng,
) -> Result<ItemExchangeReply, Error> {
    let bag = &mut draft.inventory;
    let slot = bag.slot_from_raw(request.slot).map_err(|_| Error::Unusable)?;
    if !matches!(slot, MainInventorySlot::Bag(_)) {
        return Err(Error::Unusable);
    }
    let held = bag.get_item_at(slot).filter(|item| !is_used_scroll(item) && item.stack_size() > 0);
    let coupon = held
        .and_then(|item| catalog.get(&item.reference.common.ref_id))
        .filter(|coupon| coupon.group == request.group)
        .ok_or(Error::Unusable)?;
    let gift = match (coupon.choice, request.wanted) {
        (true, Some(wanted)) => coupon.gifts.iter().find(|gift| gift.item == wanted).ok_or(Error::Unusable)?,
        (false, None) => {
            // The space must suffice for every outcome, so that a full bag
            // stops the draw and never says anything about its result.
            for gift in &coupon.gifts {
                place(&mut bag.preview(), items, gift, rng)?;
            }
            draw(&coupon.gifts, rng).ok_or(Error::Unusable)?
        },
        _ => return Err(Error::Unusable),
    };
    // The coupon still holds its slot. The reply for the coupon comes last on
    // the client and would remove a gift that took this slot.
    let raw = place(bag, items, gift, rng)?;
    // Both equipment placement and alchemy deposit stage an untracked item.
    // Checkout must validate and save the final destination alongside the debit.
    let destination = bag.slot_from_raw(raw).map_err(|_| Error::Unusable)?;
    let placed = *bag.get_item_at(destination).ok_or(Error::Unusable)?;
    bag.put_item_at(destination, placed).map_err(|_| Error::Unusable)?;
    bag.take_from_slot(slot, 1).map_err(|_| Error::Unusable)?;
    let remaining = bag.get_item_at(slot).map_or(0, Item::stack_size);
    draft.debits.push(InventoryOperationResult::success_gain_item(raw, build_item_content_data(&placed)));
    Ok(ItemExchangeReply::Success { slot: request.slot, remaining })
}

fn draw<'a>(gifts: &'a [Gift], rng: &mut impl Rng) -> Option<&'a Gift> {
    let mut left = rng.random::<f64>() * gifts.iter().map(|gift| gift.weight).sum::<f64>();
    let hit = gifts.iter().find(|gift| {
        left -= gift.weight;
        left < 0.0
    });
    // Rounding can leave a rest behind the last one.
    hit.or(gifts.last())
}

/// Returns the slot. Equipment is new and has the lowest stats, like equipment
/// from a merchant.
fn place(
    bag: &mut Inventory,
    items: &'static DataMap<RefItemData>,
    gift: &Gift,
    rng: &mut impl Rng,
) -> Result<u8, Error> {
    let refuse = |error| if error == ProcessError::Full { Error::InventoryFull } else { Error::Unusable };
    let reference = items.find_id(gift.item).ok_or(Error::Unusable)?;
    let mut item = output(items, reference.code()).map_err(refuse)?;
    if matches!(reference.common.type_id, TypeId(3, 1, ..)) {
        item.type_data = ItemTypeData::Equipment { upgrade_level: gift.upgrade, durability: None };
        item.variance = Some(0);
        item.set_magic(&gift.magic);
        let slot = bag.empty_slot().ok_or(Error::InventoryFull)?;
        bag.set_item(slot, item).map_err(|_| Error::Unusable)?;
        return Ok(slot.as_raw());
    }
    set_assimilation(&mut item, rng);
    let mut touched = Vec::new();
    deposit(bag, item, 1, &mut touched).map_err(refuse)?;
    touched.first().copied().ok_or(Error::Unusable)
}
