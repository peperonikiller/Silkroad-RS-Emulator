//! Slots 0 to 13: claw, charm, saddle, scale, amulet, choker, two tattoos and
//! six skill books. Operations 0x31 and 0x32, wear, and repair with 7547.
use super::super::commands::{Effect, Owner, Store};
use super::super::pet::Pet;
use super::super::store::Payment;
use super::super::world::Companions;
use super::*;
use crate::comp::npc::NPC;
use crate::game::damage::HITS_PER_POINT;
use crate::game::exchange::Exchanges;
use crate::game::inventory::merchant;
use crate::world::{EntityLookup, WorldData};
use silkroad_game_base::{InventoryChange, Item, ItemTypeData};
use silkroad_protocol::inventory::{InventoryItemData, InventoryOperation, InventoryOperationError as Error};
use silkroad_protocol::mounts::PetBagItems;
use std::ops::RangeInclusive;

const SADDLE: u8 = 2;

/// Where an item belongs. A tattoo has two places, a book six.
fn places(reference: &RefItemData) -> Option<RangeInclusive<u8>> {
    match reference.common.type_id {
        TypeId(3, 5, kind @ 1..=6, _) => Some(kind - 1..=kind - 1),
        TypeId(3, 5, 7, _) => Some(6..=7),
        TypeId(3, 3, 16, 1) => Some(FIRST_BOOK..=SLOTS - 1),
        _ => None,
    }
}

fn high_enough(reference: &RefItemData, level: u8) -> bool {
    reference.required_level.is_none_or(|needed| needed.get() <= level)
}

/// Gear that counts. A level transfer can leave pieces that are too good.
pub(super) fn worn(pet: &Pet) -> impl Iterator<Item = &Item> + '_ {
    let level = pet.level();
    (0..FIRST_BOOK).filter_map(|slot| pet.bag.get(slot)).filter(move |item| !item.broken() && high_enough(item.reference, level))
}

pub(super) fn saddle(pet: &Pet) -> Option<[f32; 2]> {
    let item = pet.fellow.as_ref().and_then(|_| pet.bag.get(SADDLE))?;
    let speeds = item.reference.combat.ride_speed;
    (speeds[1] > 0 && !item.broken() && high_enough(item.reference, pet.level())).then(|| speeds.map(f32::from))
}

/// The simple gear that the scroll names in columns 121 to 129. That a new pet
/// wears it is inferred.
pub(in crate::game::companions) fn outfit(pet: &mut Pet, scroll: &RefItemData) {
    let Some(names) = scroll.processing.as_deref().filter(|_| pet.fellow.is_some()) else { return };
    for reference in names.iter().filter_map(|name| WorldData::items().find_code(name)) {
        let Some(places) = places(reference).filter(|_| Some(reference.biological_type) == line(pet.model)) else { continue };
        pet.bag.set(*places.start(), Some(Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference,
            variance: Some(0),
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        }));
    }
}

fn may_wear(pet: &Pet, item: &Item, slot: u8) -> Result<(), Error> {
    let reference = item.reference;
    let fits = places(reference).is_some_and(|places| places.contains(&slot));
    if !fits || !reference.common.service || item.stack_size() != 1 || Some(reference.biological_type) != line(pet.model) {
        return Err(Error::InvalidTarget);
    }
    if item.broken() {
        return Err(Error::BrokenEquipment);
    }
    if !high_enough(reference, pet.level()) || (slot >= FIRST_BOOK && !skills::place_open(slot, pet.level())) {
        return Err(Error::TooLowLevel);
    }
    Ok(())
}

/// Both directions exchange what is in the two slots.
pub(super) fn plan(bag: &Inventory, mut pet: Pet, operation: Operation) -> Result<(Vec<InventoryChange>, Pet), Error> {
    let (raw, slot, equip) = match operation {
        Operation::EquipFellow { inventory_slot, pet_slot, .. } => (inventory_slot, pet_slot, true),
        Operation::UnequipFellow { pet_slot, inventory_slot, .. } => (inventory_slot, pet_slot, false),
        _ => return Err(Error::InvalidTarget),
    };
    let cell = bag.slot_from_raw(raw).ok().filter(|cell| matches!(cell, MainInventorySlot::Bag(_))).ok_or(Error::InvalidTarget)?;
    if slot >= SLOTS || slot >= pet.bag.size() {
        return Err(Error::InvalidTarget);
    }
    let (outside, inside) = (bag.get_item_at(cell).copied(), pet.bag.get(slot).copied());
    if (if equip { outside } else { inside }).is_none() {
        return Err(Error::InvalidTarget);
    }
    if let Some(item) = &outside {
        may_wear(&pet, item, slot)?;
    }
    let change = match inside {
        Some(item) => InventoryChange::AddItem { slot: cell, item },
        None => InventoryChange::RemoveItem { slot: cell },
    };
    pet.bag.set(slot, outside);
    // The client switches a new book on by itself.
    if let Some(fellow) = pet.fellow.as_mut().filter(|_| slot >= FIRST_BOOK) {
        let bit = 1 << (OWN_SKILLS + slot - FIRST_BOOK);
        fellow.auto_skills = if outside.is_some() { fellow.auto_skills | bit } else { fellow.auto_skills & !bit };
    }
    Ok((vec![change], pet))
}

pub(super) fn operations(
    mut requests: MessageReader<PlayerInputEvent<InventoryOperation>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    mut store: Store,
) {
    for event in requests.read() {
        let operation = event.input.data;
        let (Operation::EquipFellow { pet: uid, .. } | Operation::UnequipFellow { pet: uid, .. }) = operation else { continue };
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let active = skills::shown_fellow(&companions, event.player, uid);
        let pet = active.zip(owner.keeper.as_deref()).and_then(|(active, keeper)| keeper.get(active.pet)).cloned();
        let result = if !owner.may_change(exchanges.busy(event.player)) || active.is_some_and(|active| active.fellow.ridden) {
            Err(Error::Busy)
        } else {
            pet.ok_or(Error::InvalidTarget).and_then(|pet| plan(&owner.inventory, pet, operation))
        };
        match result {
            Ok((bag, pet)) => store.submit(event.player, &mut owner, bag, pet, Effect::Fellow(Act::Gear(operation))),
            Err(error) => owner.client.send(InventoryOperationResult::Failure(error)),
        }
    }
}

/// Every slot for the window. The client has no message for one worn piece.
pub(super) fn slots(pet: &Pet) -> CompanionChange {
    let items = pet.bag.items().map(|(slot, item)| {
        let content = crate::game::chest::build_item_content_data(item);
        InventoryItemData::new(slot, crate::game::devil::rent(item), content)
    });
    CompanionChange::Slots { size: pet.bag.size(), items: PetBagItems { items: items.collect() } }
}

/// Local choice: gear wears like that of a player. If it returns true, the
/// caller has to store the pet.
pub(in crate::game::companions) fn wear(uid: u32, pet: &mut Pet, attacking: bool, client: Option<&Client>) -> bool {
    let Some(fellow) = pet.fellow.as_mut() else { return false };
    let count = &mut fellow.worn[usize::from(!attacking)];
    *count += 1;
    if *count < HITS_PER_POINT {
        return false;
    }
    *count = 0;
    let slots: &[u8] = if attacking { &[0, 6, 7] } else { &[1, 3] };
    let whole: Vec<_> = slots.iter().filter_map(|&slot| Some((slot, *pet.bag.get(slot)?)))
        .filter(|(_, item)| item.repairable() && !item.broken()).collect();
    if whole.is_empty() {
        return false;
    }
    let (slot, mut item) = whole[rand::rng().random_range(0..whole.len())];
    let left = item.durability() - 1;
    if let ItemTypeData::Equipment { durability, .. } = &mut item.type_data {
        *durability = Some(left);
    }
    pet.bag.set(slot, Some(item));
    if let Some(client) = client {
        client.send(CompanionUpdate { companion: uid, change: self::slots(pet) });
    }
    true
}

/// The price of a repair and the whole piece.
fn restored(item: &Item, highest_level: u8) -> Option<(u64, Item)> {
    if !item.repairable() || item.durability() >= item.max_durability() {
        return None;
    }
    let price = item.reference.repair_price_for_max(item.durability(), item.max_durability());
    let mut whole = *item;
    if let ItemTypeData::Equipment { durability, .. } = &mut whole.type_data {
        *durability = None;
    }
    Some((silkroad_data::itemdata::npc_repair_fee(highest_level, price), whole))
}

pub(super) fn repairs(
    mut requests: MessageReader<PlayerInputEvent<FellowRepairRequest>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let context = (owner.health, owner.shop.0, owner.shop.1);
        let smith = merchant::shop_id(&lookup, &npcs, owner.position, event.input.npc, context)
            .and_then(|id| WorldData::characters().find_id(id))
            .is_some_and(|npc| merchant::can_repair(&npc.common.id));
        let highest = owner.level.max_level_reached().max(owner.level.current_level());
        let result = if !smith || !owner.may_change(exchanges.busy(event.player)) {
            Err(CANNOT_CONTROL)
        } else {
            let active = skills::shown_fellow(&companions, event.player, event.input.pet);
            let pet = active.zip(owner.keeper.as_deref()).and_then(|(active, keeper)| keeper.get(active.pet));
            let slot = u8::try_from(event.input.slot).ok();
            pet.ok_or(NO_ACTIVE_PET).and_then(|pet| {
                let (slot, item) = slot.and_then(|slot| Some((slot, pet.bag.get(slot)?))).ok_or(CANNOT_CONTROL)?;
                // Match the smith's bag check, including free repairs through level 72.
                if crate::game::alchemy::stones::bonuses(item.magic_options()).repair_invalid {
                    return Err(0x03);
                }
                let Some((price, whole)) = restored(item, highest) else { return Ok(None) };
                let before = owner.gold.amount();
                let after = before.checked_sub(price).ok_or(NOT_ENOUGH_GOLD)?;
                let mut pet = pet.clone();
                pet.bag.set(slot, Some(whole));
                Ok(Some((pet, (price > 0).then_some(Payment { before, after }))))
            })
        };
        match result {
            Ok(Some((pet, payment))) => {
                store.submit(event.player, &mut owner, vec![], pet, Effect::Fellow(Act::Repair { payment }));
            },
            // Nothing to repair.
            Ok(None) => owner.client.send(FellowRepairResponse::Success),
            Err(reason) => owner.client.send(FellowRepairResponse::Failure { reason }),
        }
    }
}
