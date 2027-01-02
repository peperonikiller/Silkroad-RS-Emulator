//! Pickup pets: summon from the scroll, their own bag, collecting drops and
//! their lifetime. Transports: their cargo and the trade in goods.
//! Runs only with the `companions` switch. See docs/systems/companions.md.
pub(crate) mod ambush;
mod cargo;
mod quotes;
pub(in crate::game) use quotes::specialty_quotes;
mod combat;
mod charm;
pub(super) use combat::pause as swing_pause;
mod commands;
mod defence;
mod fellow;
pub(crate) use fellow::growth::load as load_fellow_growth;
mod health;
mod logout;
mod manage;
mod transport_sale;
pub(crate) use transport_sale::is_stable;
pub(crate) use defence::{CombatPet, PetDefence};
mod pet;
pub(crate) mod raid;
mod show;
mod summons;
pub(super) use summons::Summons;
#[cfg(feature = "riding-horses")]
pub(super) use show::replicate as replicate_companions;
mod store;
pub(crate) mod storage;
#[cfg(test)]
mod cargo_tests;
#[cfg(test)]
mod combat_tests;
#[cfg(test)]
pub(crate) use combat_tests::wolf;
#[cfg(test)]
mod health_tests;
#[cfg(test)]
mod raid_tests;
#[cfg(test)]
mod switch_tests;
#[cfg(test)]
pub(in crate::game) mod tests;
#[cfg(test)]
mod transport_sale_tests;
mod way;
#[cfg(test)]
mod way_tests;
mod world;
pub(crate) use world::Companions;

pub(crate) use pet::PetKeeper;
pub(crate) use store::load;

use crate::config::GameConfig;
use crate::game::jobs::robbery_enabled;
use crate::input::PlayerInputEvent;
use pet::Kind;
use crate::sync::SynchronizationStage;
use bevy::prelude::*;
use silkroad_data::itemdata::RefItemData;
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot};
use silkroad_protocol::companions::*;
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::mounts::{CompanionRequest, DismissPet, DismissPetResult, RidingInfo, COMPANION_ATTACK};

const INVALID_ITEM: u16 = 0x1803;
const LEVEL_TOO_LOW: u16 = 0x1810;
const REUSE_DELAY: u16 = 0x185b;
const BUSY: u16 = 0x181e;
/// The pet of the scroll is dead or its time is over.
/// UIIT_MSG_COSPETERR_CANT_SUMMON_FREEBATTLE at 00CDF18B.
const NOT_IN_FREE_PVP: u16 = 0x18b9;
const PET_IS_DEAD: u16 = 0x18a4;
const TRANSPORT_OUT: u16 = 0x185c;
const TRANSPORT_NOT_USABLE: u16 = 0x1871;
const NOT_HUNGRY: u16 = 0x18b3;
const JOB_LEVEL_TOO_LOW: u16 = 0x188f;
/// Only for the reply to a new name, which has its own error list.
const NAME_NOT_ALLOWED: u16 = 0x440e;
/// Shown when somebody with a transport tries to teleport.
pub(crate) const NO_TELEPORT_WITH_TRANSPORT: u16 = 0x185e;
/// "Cannot summon a vehicle to move or transport in the dungeon."
pub(crate) const NO_VEHICLE_IN_DUNGEON: u16 = 0x1879;
/// UIIT_MSG_COS_CAN_NOT_CREATE_BATTLE (00CDECCF). The Korean text names animals to ride,
/// transports and pets.
pub(crate) const SUMMON_AFTER_FIGHT: u16 = 0x1878;
/// "Cannot restore a pet during battle." (00CD7B53). In the error list of B116 and B0C6.
pub(crate) const DISMISS_IN_FIGHT: u16 = 0x440d;
/// "You cannot summon/unsummon when your character is dead." (00CD7C93), in the same list.
const DISMISS_WHILE_DEAD: u16 = 0x4411;

pub(crate) fn install(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| settings.systems.companions;
    let extras = |settings: Res<GameConfig>| settings.systems.pet_extras;
    app.init_resource::<world::Companions>()
        .add_message::<crate::event::EntityDeath>()
        .init_resource::<commands::Pending>()
        .init_resource::<logout::Departures>()
        .add_message::<crate::event::ClientDisconnectedEvent>()
        .add_systems(Last, logout::dismiss.before(crate::net::despawn_disconnected).run_if(enabled))
        .add_message::<PlayerInputEvent<CompanionRequest>>()
        .add_message::<PlayerInputEvent<DismissPet>>()
        .add_message::<PlayerInputEvent<PetReleaseRequest>>()
        .add_message::<PlayerInputEvent<SellTransport>>()
        .add_message::<PlayerInputEvent<PetRenameRequest>>()
        .add_message::<PlayerInputEvent<PetSettingsRequest>>()
        .add_systems(
            Update,
            (
                commands::settle,
                logout::publish,
                raid::haul,
                raid::fall.run_if(robbery_enabled),
                commands::resume_pets,
                commands::use_items,
                commands::bag_operations,
                manage::pet_requests,
                charm::requests,
                transport_sale::requests,
                world::advance,
                combat::fight.before(super::damage::handle_damage),
                health::suffer.before(super::damage::handle_damage).run_if(extras),
            )
                .chain()
                .before(super::inventory::handle_inventory_input)
                .run_if(enabled),
        )
        // A kill counts in the frame of the last hit.
        .add_systems(Update, combat::grow.after(super::damage::handle_damage).run_if(enabled))
        .add_systems(PreUpdate, defence::bodies.run_if(enabled))
        .add_plugins(fellow::install)
        // Before the next frame can tick an effect on a transport.
        .add_systems(
            Update,
            raid::carts.after(super::damage::handle_damage).run_if(enabled).run_if(robbery_enabled),
        )
        .add_systems(
            PostUpdate,
            show::replicate
                .after(super::visibility::player_visibility_update)
                .after(super::join::load_finished)
                .before(SynchronizationStage::Distribution)
                .run_if(enabled),
        );
}

fn unix_now() -> i64 {
    super::inventory::current_unix_ms() / 1000
}

/// Any scroll that keeps a companion, whatever its kind.
fn is_companion_scroll(reference: &RefItemData) -> bool {
    matches!(reference.common.type_id, TypeId(3, 2, 1, _))
}

pub(crate) fn is_trade_goods(reference: &RefItemData) -> bool {
    matches!(reference.common.type_id, TypeId(3, 3, 8, _))
}

pub(crate) use cargo::may_buy;

#[cfg(test)]
fn is_pickup_pet_scroll(reference: &RefItemData) -> bool {
    reference.common.type_id == TypeId(3, 2, 1, 2)
}

/// The classic pet supplies exclude fellow-only items (Param5, 00885220).
fn is_pet_supply(reference: &RefItemData) -> bool {
    matches!(reference.common.type_id, TypeId(3, 3, 1, 4 | 6 | 9)) && reference.extra_params[0] != 1
}

/// Cures for pets. The columns of fellow supplies are states here.
fn is_cure(reference: &RefItemData) -> bool {
    reference.common.type_id == TypeId(3, 3, 2, 7)
}

fn is_pet_food(reference: &RefItemData) -> bool {
    reference.common.type_id == TypeId(3, 3, 1, 9) && reference.extra_params[0] != 1
}

fn is_time_extension(reference: &RefItemData) -> bool {
    reference.common.type_id == TypeId(3, 3, 13, 12)
}

/// The pet that a scroll belongs to. A scroll gets its number on first use and
/// keeps it in the variance column, which no scroll uses otherwise.
fn pet_id(item: &Item) -> Option<u64> {
    item.variance.filter(|&id| id != 0 && is_companion_scroll(item.reference))
}

/// Only a final NPC sale can retire a used scroll, after verifying the pet's bag.
pub(crate) fn is_used_scroll(item: &Item) -> bool {
    pet_id(item).is_some()
}

/// A pet and its scroll leave the character in the same merchant transaction.
#[derive(Clone, Copy)]
pub(in crate::game) struct PetSale {
    id: i64,
    scroll: i32,
    model: i32,
}

impl PetSale {
    pub(in crate::game) fn plan(
        item: &Item,
        pets: Option<(Entity, &PetKeeper, &Companions)>,
    ) -> Result<Option<Self>, silkroad_protocol::inventory::InventoryOperationError> {
        use silkroad_protocol::inventory::InventoryOperationError::Indisposable;
        if !is_companion_scroll(item.reference) {
            return Ok(None);
        }
        let (owner, keeper, active) = pets.ok_or(Indisposable)?;
        let pet = keeper.of_scroll(item).ok().flatten().ok_or(Indisposable)?;
        if keeper.locked || keeper.resume.contains(&pet.id)
            || !matches!(pet.kind, Kind::Pickup | Kind::Attack | Kind::Fellow)
            || Kind::of_scroll(item.reference) != Some(pet.kind)
            || active.active(owner, pet.kind) == Some(pet.id)
            || pet.bag.items().next().is_some() || item.stack_size() != 1
        {
            return Err(Indisposable);
        }
        Ok(Some(Self {
            id: i64::try_from(pet.id).map_err(|_| Indisposable)?,
            scroll: pet.scroll_ref as i32,
            model: pet.model.common.ref_id as i32,
        }))
    }

    pub(in crate::game) async fn write(
        self, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, character: i32,
    ) -> Result<bool, sqlx::Error> {
        // The bag has ON DELETE CASCADE. Never delete a pet with even one saved item.
        let deleted = sqlx::query(
            "DELETE FROM character_pets p
             WHERE id=$1 AND character_id=$2 AND scroll_ref=$3 AND model_ref=$4 AND NOT summoned
               AND NOT EXISTS (SELECT 1 FROM character_pet_items WHERE pet_id=p.id)
               AND (SELECT count(*) FROM character_items
                    WHERE character_id=$2 AND item_obj_id=$3 AND variance=$1) = 1",
        )
        .bind(self.id).bind(character).bind(self.scroll).bind(self.model)
        .execute(&mut **tx).await?;
        Ok(deleted.rows_affected() == 1)
    }

    pub(in crate::game) fn apply(self, keeper: &mut PetKeeper) {
        keeper.retire(self.id as u64);
    }
}

/// Whether this system answers the item use instead of the general handler.
/// `extras` is the switch for cures. Food, kits and revival need no switch.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest, extras: bool) -> bool {
    item_in_bag(bag, request.slot)
        .is_some_and(|(_, item)| {
            let reference = item.reference;
            Kind::of_scroll(reference).is_some()
                || is_time_extension(reference)
                || is_pet_supply(reference)
                || fellow::is_supply(reference)
                || (extras && is_cure(reference))
        })
}

fn item_in_bag(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    Some((slot, *bag.get_item_at(slot)?))
}
