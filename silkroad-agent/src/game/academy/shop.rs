//! Honor goods at the storage keepers. The packages carry two prices, gold
//! and honor points, and the client lists both (0xc661d0), so both are paid.
use super::*;
use crate::world::WorldData;
use silkroad_protocol::inventory::{InventoryOperationError, InventoryOperationRequest};
use silkroad_protocol::world::{NPC_MENU_BIT_SHOP, NPC_MENU_BIT_STORAGE};

/// Points that members have spent, to be taken from what the agent remembers.
#[derive(Resource, Default)]
pub(crate) struct HonorSpent(pub(crate) Vec<(u32, u32)>);

/// While the system is off a storage keeper gets none of these entries, so
/// they are hidden and refused.
pub(super) fn advertise(config: Res<GameConfig>, mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    if !config.systems.academy {
        return;
    }
    for (entity, mut npc) in &mut npcs {
        if npc.option_mask & (1 << NPC_MENU_BIT_STORAGE) == 0 {
            continue;
        }
        npc.option_mask |= 1 << NPC_MENU_BIT_ACADEMY | 1 << NPC_MENU_BIT_HONOR_RANKING;
        if WorldData::sells_honor_goods(entity.ref_id) {
            npc.option_mask |= 1 << NPC_MENU_BIT_SHOP;
            npc.menu = crate::comp::npc::NpcMenu::Shop;
        }
    }
}

impl Academies {
    /// The honor points that a purchase costs, 0 for other goods. The
    /// transaction checks them again. Only members can buy, because the client
    /// shows no points to anybody else. That is a local choice.
    pub(crate) fn honor_price(
        &self,
        character: u32,
        shop: u32,
        request: &InventoryOperationRequest,
    ) -> Result<u32, InventoryOperationError> {
        let InventoryOperationRequest::BuyItem { tab, slot, amount, .. } = *request else { return Ok(0) };
        let price = WorldData::get_npc_shop_item(shop, tab, slot).map_or(0, |offer| offer.honor_points);
        self.afford(character, price, amount)
    }

    pub(super) fn afford(&self, character: u32, price: u32, amount: u16) -> Result<u32, InventoryOperationError> {
        if price == 0 {
            return Ok(0);
        }
        if amount == 0 {
            return Err(InventoryOperationError::InvalidTarget);
        }
        let cost = price.checked_mul(amount.into()).filter(|&cost| i32::try_from(cost).is_ok());
        let owned = self.of(character).and_then(|group| group.seat(character)).map_or(0, |seat| seat.honor);
        cost.filter(|&cost| cost <= owned).ok_or(InventoryOperationError::InsufficientHonor)
    }
}

/// Show the new balance now and read it again, in case more has changed.
pub(super) fn settle_spent(mut spent: ResMut<HonorSpent>, mut academies: ResMut<Academies>) {
    if spent.0.is_empty() {
        return;
    }
    for (character, points) in spent.0.drain(..) {
        let seats = academies.groups.values_mut().flat_map(|group| &mut group.seats);
        for seat in seats.filter(|seat| seat.character == character) {
            seat.honor = seat.honor.saturating_sub(points);
        }
        academies.known.retain(|_, known| *known != character);
    }
}
