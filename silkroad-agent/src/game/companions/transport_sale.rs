//! 70C7 names the shop, not the animal. Only the sender's visible cart can be
//! considered. The stable pays half of the shop price and keeps the scroll.
use super::commands::{Effect, Owner, Store};
use super::store::Payment;
use super::world::{apart, Companions};
use super::*;
use crate::comp::npc::NPC;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::game::exchange::Exchanges;
use crate::game::inventory::merchant;
use crate::world::{EntityLookup, WorldData};
use silkroad_protocol::world::{NPC_MENU_BIT_BUYS_TRANSPORT, NPC_MENU_BIT_SHOP};

const NO_TRANSPORT: u16 = 0x4406;
pub(super) const NOT_CONTROLLED: u16 = 0x4407;
const RIDING: u16 = 0x4409;
const NOT_FOR_SALE: u16 = 0x440a;
const LOADED: u16 = 0x440b;

/// What leaves the character. The slot is the absolute place of the scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sold {
    pub id: u64,
    pub scroll: u32,
    pub slot: u8,
}

/// Owner's rule: half of what the shops of this server ask for the scroll.
pub(super) fn payout(shop_price: u64, gold: u64) -> Option<Payment> {
    let after = gold.checked_add(shop_price / 2).filter(|&sum| shop_price > 1 && sum <= i64::MAX as u64)?;
    Some(Payment { before: gold, after })
}

fn is_stable(code: &str) -> bool {
    code.starts_with("NPC_") && code.contains("_HORSE")
}

/// Without this bit the client refuses the sale by itself and sends nothing.
pub(super) fn advertise(mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    for (entity, mut npc) in &mut npcs {
        let code = WorldData::characters().find_id(entity.ref_id).map(|data| data.common.id.as_str());
        if npc.option_mask & (1 << NPC_MENU_BIT_SHOP) != 0 && code.is_some_and(is_stable) {
            npc.option_mask |= 1 << NPC_MENU_BIT_BUYS_TRANSPORT;
        }
    }
}

pub(super) fn check_cart(keeper: &PetKeeper, id: u64, mounted: bool, inventory: &Inventory) -> Result<Sold, u16> {
    let cart = keeper.get(id).filter(|p| p.kind == Kind::Transport).ok_or(NOT_CONTROLLED)?;
    if mounted {
        return Err(RIDING);
    }
    if keeper.target_trade || cart.bag.items().next().is_some() {
        return Err(LOADED);
    }
    // A skill summon has no surrenderable scroll. A duplicate or mismatched
    // binding must never be treated as authority to retire either item.
    if id == summons::CALLED || cart.scroll_ref == 0 {
        return Err(NOT_FOR_SALE);
    }
    let mut bound = inventory.items().filter(|(_, item)| pet_id(item) == Some(id));
    let Some((slot @ MainInventorySlot::Bag(_), item)) = bound.next() else { return Err(NOT_CONTROLLED) };
    if bound.next().is_some() || item.stack_size() != 1 || Kind::of_scroll(item.reference) != Some(Kind::Transport)
        || keeper.of_scroll(item).ok().flatten().is_none()
    {
        return Err(NOT_CONTROLLED);
    }
    Ok(Sold { id, scroll: cart.scroll_ref, slot: slot.into() })
}

pub(super) fn requests(
    mut events: MessageReader<PlayerInputEvent<SellTransport>>,
    mut owners: Query<Owner>,
    companions: Res<Companions>,
    exchanges: Res<Exchanges>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    #[cfg(feature = "riding-horses")] rides: Res<crate::game::mounts::Rides>,
    mut store: Store,
) {
    for event in events.read() {
        let player = event.player;
        let Ok(mut owner) = owners.get_mut(player) else { continue };
        let validate = || {
            if event.input.mode != 3 {
                return Err(NOT_FOR_SALE);
            }
            let (id, place) = companions.usable_transport(player).ok_or(NO_TRANSPORT)?;
            let uid = companions.shown_pet(player, id).ok_or(NOT_CONTROLLED)?;
            if !owner.may_change(exchanges.busy(player)) || owner.side().is_none()
                || companions.pinned(player, uid) || !(apart(owner.position, &place) <= cargo::TRADE_RANGE)
            {
                return Err(NOT_CONTROLLED);
            }
            #[cfg(feature = "riding-horses")]
            let mounted = rides.mounted(player);
            #[cfg(not(feature = "riding-horses"))]
            let mounted = false;
            let keeper = owner.keeper.as_deref().ok_or(NOT_CONTROLLED)?;
            let cart = check_cart(keeper, id, mounted, &owner.inventory)?;
            let context = (owner.health, owner.shop.0, owner.shop.1);
            let shop = merchant::shop_id(&lookup, &npcs, owner.position, event.input.npc, context)
                .ok_or(NOT_CONTROLLED)?;
            if !WorldData::character_code(shop).is_some_and(is_stable) {
                return Err(NOT_FOR_SALE);
            }
            let payment = WorldData::shop_price(cart.scroll)
                .and_then(|price| payout(price, owner.gold.amount()))
                .ok_or(NOT_FOR_SALE)?;
            Ok((cart, payment))
        };
        match validate() {
            Ok((cart, payment)) => sell(&mut store, player, &mut owner, cart, payment),
            Err(reason) => owner.client.send(SellTransportReply::Refused(reason)),
        }
    }
}

/// The scroll calls its transport again, so gold is only paid together with
/// the loss of both.
pub(super) fn sell(store: &mut Store, player: Entity, owner: &mut super::commands::OwnerItem, cart: Sold, payment: Payment) {
    let Some(pet) = owner.keeper.as_ref().and_then(|keeper| keeper.get(cart.id)).cloned() else { return };
    let Ok(slot) = owner.inventory.slot_from_raw(cart.slot) else { return };
    let bag = vec![silkroad_game_base::InventoryChange::RemoveItem { slot }];
    store.submit(player, owner, bag, pet, Effect::Sell { payment, cart });
}
