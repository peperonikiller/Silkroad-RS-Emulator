//! 70C7 names the shop, not the animal. Only the sender's visible cart can be
//! considered. The stable menu stays closed pending a scroll surrender rule.
use super::commands::Owner;
use super::world::{apart, Companions};
use super::*;
use crate::comp::npc::NPC;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::game::exchange::Exchanges;
use crate::game::inventory::merchant;
use crate::world::{EntityLookup, WorldData};

const NO_TRANSPORT: u16 = 0x4406;
const NOT_CONTROLLED: u16 = 0x4407;
const RIDING: u16 = 0x4409;
const NOT_FOR_SALE: u16 = 0x440a;
const LOADED: u16 = 0x440b;

pub(super) fn check_cart(keeper: &PetKeeper, id: u64, mounted: bool, inventory: &Inventory) -> Result<(), u16> {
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
    let Some((MainInventorySlot::Bag(_), item)) = bound.next() else { return Err(NOT_CONTROLLED) };
    if bound.next().is_some() || item.stack_size() != 1 || Kind::of_scroll(item.reference) != Some(Kind::Transport)
        || keeper.of_scroll(item).ok().flatten().is_none()
    {
        return Err(NOT_CONTROLLED);
    }
    Ok(())
}

pub(super) fn requests(
    mut events: MessageReader<PlayerInputEvent<SellTransport>>,
    mut owners: Query<Owner>,
    companions: Res<Companions>,
    exchanges: Res<Exchanges>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    #[cfg(feature = "riding-horses")] rides: Res<crate::game::mounts::Rides>,
) {
    for event in events.read() {
        let player = event.player;
        let Ok(owner) = owners.get_mut(player) else { continue };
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
            check_cart(keeper, id, mounted, &owner.inventory)?;
            let context = (owner.health, owner.shop.0, owner.shop.1);
            let shop = merchant::shop_id(&lookup, &npcs, owner.position, event.input.npc, context)
                .ok_or(NOT_CONTROLLED)?;
            if !WorldData::character_code(shop).is_some_and(|name| name.ends_with("_HORSE")) {
                return Err(NOT_FOR_SALE);
            }
            Ok(())
        };
        // Dismissal leaves the scroll reusable. Never award gold without
        // retiring both the scroll and stored cart in the wallet transaction.
        owner.client.send(SellTransportReply::Refused(validate().err().unwrap_or(NOT_FOR_SALE)));
    }
}
