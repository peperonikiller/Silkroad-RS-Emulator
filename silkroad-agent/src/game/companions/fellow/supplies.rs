//! 704C for items that belong to fellow pets, and the name reset scroll. The
//! client adds the world ID of the pet, or the slot of the scroll of a dead one
//! (00885220).
use super::super::commands::{Effect, Owner, OwnerItem, Store};
use super::super::pet::Pet;
use super::super::world::Companions;
use super::super::{item_in_bag, BUSY, INVALID_ITEM, LEVEL_TOO_LOW, NOT_HUNGRY, REUSE_DELAY};
use super::*;
use crate::game::exchange::Exchanges;
use silkroad_game_base::{InventoryChange, Item};

/// Local choice, as for the potions of a player.
const PAUSE: Duration = Duration::from_secs(1);
const LONGEST: i64 = 365 * 24 * 60 * 60;

pub(in crate::game::companions) fn claims(bag: &Inventory, request: &ItemUseRequest) -> bool {
    item_in_bag(bag, request.slot).is_some_and(|(_, item)| is_supply(item.reference))
}

/// The first two requirements of kind 1026 are a span of levels of the pet.
fn suits(reference: &RefItemData, level: u8) -> Result<(), u16> {
    if reference.required_level.is_some_and(|lowest| level < lowest.get()) {
        return Err(LEVEL_TOO_LOW);
    }
    if reference.equip_requirements.up_to.is_some_and(|highest| level > highest.get()) {
        return Err(LEVEL_TOO_HIGH);
    }
    Ok(())
}

type Plan = (Vec<InventoryChange>, Pet, Act);

fn plan(owner: &OwnerItem, player: Entity, request: &ItemUseRequest, companions: &Companions) -> Result<Plan, u16> {
    let keeper = owner.keeper.as_deref().ok_or(BUSY)?;
    let (slot, item) = item_in_bag(&owner.inventory, request.slot).ok_or(INVALID_ITEM)?;
    let reference = item.reference;
    let kind = reference.common.type_id;
    if !reference.common.service || !request.is_for(kind) {
        return Err(INVALID_ITEM);
    }
    let (pet, told) = if kind == TypeId(3, 3, 1, 6) {
        let &[target] = request.extra.as_slice() else { return Err(INVALID_ITEM) };
        let (scroll, target) = item_in_bag(&owner.inventory, target).ok_or(INVALID_ITEM)?;
        let mut pet = keeper.of_scroll(&target).ok().flatten().ok_or(INVALID_ITEM)?.clone();
        if pet.kind != Kind::Fellow || !pet.is_dead() || companions.active(player, Kind::Fellow) == Some(pet.id) {
            return Err(INVALID_ITEM);
        }
        suits(reference, pet.level())?;
        // Param1 is a part of the lost experience. Death takes none here.
        pet.hp = pet.full_hp();
        (pet, Told::Scroll(scroll))
    } else {
        let uid = request.extra.as_slice().try_into().map(u32::from_le_bytes).map_err(|_| INVALID_ITEM)?;
        let active = companions.shown_active(player, uid).ok_or(INVALID_ITEM)?;
        let mut pet = keeper.get(active.pet).ok_or(INVALID_ITEM)?.clone();
        if kind == TypeId(3, 3, 16, 3) {
            // 00754B50 and the pickup pets.
            if !matches!(pet.kind, Kind::Fellow | Kind::Pickup) || pet.name.is_empty() {
                return Err(INVALID_ITEM);
            }
            pet.name.clear();
            (pet, Told::Name)
        } else {
            let level = pet.level();
            let (full_hp, full) = (pet.full_hp(), Growth::of(pet.model).satiety);
            if pet.is_dead() {
                return Err(INVALID_ITEM);
            }
            let fellow = pet.fellow.as_mut().ok_or(INVALID_ITEM)?;
            suits(reference, level)?;
            let part = |whole: u32, percent: isize| (u64::from(whole) * percent.clamp(0, 100) as u64 / 100) as u32;
            match kind {
                TypeId(3, 3, 1, 4) => {
                    let points = u32::try_from(reference.params[0]).unwrap_or(0);
                    let gain = points.saturating_add(part(full_hp, reference.params[1]));
                    if gain == 0 || pet.hp >= full_hp {
                        return Err(INVALID_ITEM);
                    }
                    pet.hp = active.body.healed(pet.hp, gain).min(full_hp);
                    (pet, Told::Health)
                },
                TypeId(3, 3, 1, 9) => {
                    let gain = part(full, reference.params[0]);
                    if gain == 0 {
                        return Err(INVALID_ITEM);
                    }
                    // The client counts 99 percent and more as full.
                    if fellow.satiety >= part(full, 99) {
                        return Err(NOT_HUNGRY);
                    }
                    fellow.satiety = (fellow.satiety + gain).min(full);
                    (pet, Told::Satiety)
                },
                TypeId(3, 3, 1, 12) => {
                    let now = unix_now();
                    let seconds = i64::try_from(reference.params[0]).ok().filter(|&seconds| seconds > 0).ok_or(INVALID_ITEM)?;
                    let until = fellow.full_until.max(now).saturating_add(seconds);
                    if until - now > LONGEST {
                        return Err(INVALID_ITEM);
                    }
                    (fellow.satiety, fellow.full_until) = (full, until);
                    (pet, Told::Satiety)
                },
                _ => return Err(INVALID_ITEM),
            }
        }
    };
    let mut bag = owner.inventory.merchant_preview();
    bag.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    let remaining = bag.get_item_at(slot).map_or(0, Item::stack_size);
    let act = Act::Supply { slot: request.slot, remaining, type_id: request.type_id, told };
    Ok((bag.take_final_slots(), pet, act))
}

pub(super) fn use_items(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    mut store: Store,
    time: Res<Time>,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        if !claims(&owner.inventory, &event.input) {
            continue;
        }
        let kind = event.input.kind();
        let result = if !owner.may_change(exchanges.busy(event.player)) {
            Err(BUSY)
        } else if owner.keeper.as_ref().and_then(|keeper| keeper.next_care.get(&kind)).is_some_and(|&next| now < next) {
            Err(REUSE_DELAY)
        } else {
            plan(&owner, event.player, &event.input, &companions)
        };
        match result {
            Ok((bag, pet, act)) => {
                if let Some(keeper) = owner.keeper.as_deref_mut() {
                    keeper.next_care.insert(kind, now + PAUSE);
                }
                store.submit(event.player, &mut owner, bag, pet, Effect::Fellow(act));
            },
            Err(error_code) => owner.client.send(ItemUseResponse::Failure { error_code }),
        }
    }
}
