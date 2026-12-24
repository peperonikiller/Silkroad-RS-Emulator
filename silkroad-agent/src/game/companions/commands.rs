//! Requests of the owner. A change of the main bag and the pet bag is one
//! transaction: both stay locked and unchanged until it is stored.
use super::pet::{may_be_carried, transfer, Pet, PetKeeper};
use super::store::{self, PetWrite};
use super::world::Companions;
use super::*;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, EntityIdPool};
use crate::game::drop::SpawnDrop;
use crate::game::exchange::Exchanges;
use crate::game::recovery::Recovery;
use crate::persistence::{flush_inventory, ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use rand::RngExt;
use silkroad_game_base::{InventoryChange, SpawningState};
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationError as Error, InventoryOperationRequest as Operation,
    InventoryOperationResponseData as Reply, InventoryOperationResult, ItemUseResponse, PetScrollState,
};
use std::sync::Arc;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Local choice: extensions stop adding up at one year ahead.
const LONGEST_LIFETIME: i64 = 365 * 24 * 60 * 60;
/// Local choice: the client shows longer names, but nothing needs them.
const LONGEST_NAME: usize = 12;

pub(super) enum Effect {
    /// The first use of a scroll. It brings the pet into the world.
    Summon { slot: u8, type_id: [u8; 4] },
    /// Only a change inside the two bags.
    Move(Operation),
    /// An item that leaves the character. It appears once it is stored.
    Drop { operation: Operation, spawn: Option<SpawnDrop> },
    Extend { slot: u8, remaining: u16, type_id: [u8; 4], scroll: MainInventorySlot },
}

pub(super) struct Change {
    pub player: Entity,
    pub character: u32,
    pub result: Receiver<WriteOutcome>,
    pub outcome: Option<WriteOutcome>,
    pub bag: Arc<[InventoryChange]>,
    pub pet: Pet,
    pub effect: Effect,
}

#[derive(Resource, Default)]
pub(crate) struct Pending(pub(super) Vec<Change>);

#[derive(SystemParam)]
pub(crate) struct Store<'w> {
    pending: ResMut<'w, Pending>,
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

impl Store<'_> {
    fn submit(&mut self, entity: Entity, owner: &mut OwnerItem, bag: Vec<InventoryChange>, mut pet: Pet, effect: Effect) {
        let Some(keeper) = owner.keeper.as_deref_mut() else { return };
        flush_inventory(&mut self.writes, &self.tasks, &self.pool, owner.player, &mut owner.inventory);
        owner.inventory.quest_pending = true;
        keeper.locked = true;
        let bag: Arc<[_]> = bag.into();
        let write = PetWrite::of(owner.player.character.id, &mut pet);
        let (pool, stored) = ((**self.pool).clone(), bag.clone());
        let result = self.writes.enqueue(&self.tasks, owner.player.user.id, async move {
            store::commit(&pool, &write, &stored).await
        });
        self.pending.0.push(Change {
            player: entity,
            character: owner.player.character.id,
            result,
            outcome: None,
            bag,
            pet,
            effect,
        });
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Owner {
    client: &'static Client,
    entity: &'static GameEntity,
    player: &'static Player,
    level: &'static Leveled,
    health: &'static Health,
    position: &'static Position,
    inventory: &'static mut PlayerInventory,
    keeper: Option<&'static mut PetKeeper>,
    recovering: Has<Recovery>,
}

impl OwnerItem<'_, '_> {
    fn present(&self) -> bool {
        self.player.character.state == SpawningState::Finished && !self.recovering
    }

    /// Bags may only change while nothing else is changing or showing them.
    fn may_change(&self, trading: bool) -> bool {
        self.present()
            && !self.health.is_dead()
            && !trading
            && !self.inventory.busy()
            && self.keeper.as_ref().is_some_and(|keeper| !keeper.locked)
    }
}

/// Apply finished transactions. The answer waits until the client knows the
/// pet, because a teleport can begin between the request and the commit. The
/// bags stay locked for that time, so the client's snapshot stays true.
pub(super) fn settle(
    mut pending: ResMut<Pending>,
    mut owners: Query<Owner>,
    mut companions: ResMut<Companions>,
    mut ids: ResMut<EntityIdPool>,
    mut drops: MessageWriter<SpawnDrop>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    pending.0.retain_mut(|change| {
        if change.outcome.is_none() {
            change.outcome = match change.result.try_recv() {
                Err(TryRecvError::Empty) => return true,
                result => Some(result.unwrap_or(WriteOutcome::Uncertain)),
            };
        }
        let outcome = change.outcome.unwrap_or(WriteOutcome::Uncertain);
        if outcome == WriteOutcome::Stored {
            // A committed drop exists even if its former owner is gone.
            if let Effect::Drop { spawn, .. } = &mut change.effect {
                if let Some(spawn) = spawn.take() {
                    drops.write(spawn);
                }
            }
        }
        let Ok(mut owner) = owners.get_mut(change.player) else { return false };
        if owner.player.character.id != change.character {
            return false;
        }
        if outcome == WriteOutcome::Uncertain {
            tracing::warn!(character = change.character, "Pet change was not acknowledged. Reload required.");
            disconnect.write(ClientDisconnectedEvent(change.player));
            return false;
        }
        let shown = companions.shown_to_owner(change.player);
        let bag_operation = matches!(change.effect, Effect::Move(_) | Effect::Drop { .. });
        if !owner.present() || (bag_operation && shown.is_none()) {
            return true;
        }
        let Some(keeper) = owner.keeper.as_deref_mut() else { return false };
        keeper.locked = false;
        owner.inventory.quest_pending = false;
        if outcome == WriteOutcome::Rejected {
            refuse(owner.client, &change.effect);
            return false;
        }
        for bag_change in change.bag.iter() {
            // These values are stored. Saving them once more is harmless.
            match bag_change {
                InventoryChange::AddItem { slot, item } => {
                    let _ = owner.inventory.put_item_at(*slot, *item);
                },
                InventoryChange::RemoveItem { slot } => {
                    owner.inventory.remove_from_slot(*slot);
                },
                _ => {},
            }
        }
        let state = change.pet.record();
        keeper.put(change.pet.clone());
        match &change.effect {
            Effect::Summon { slot, type_id } => {
                let reply = if companions.summon(change.player, *owner.entity, *owner.position, &change.pet, &mut ids) {
                    ItemUseResponse::Success { slot: *slot, remaining_amount: 1, type_id: *type_id }
                } else {
                    ItemUseResponse::Failure { error_code: BUSY }
                };
                owner.client.send(reply);
            },
            Effect::Move(operation) | Effect::Drop { operation, .. } => {
                if let Some(reply) = shown.and_then(|(uid, _)| accepted(*operation, uid)) {
                    owner.client.send(InventoryOperationResult::Success(reply));
                }
            },
            Effect::Extend { slot, remaining, type_id, scroll } => {
                owner.client.send(ItemUseResponse::Success {
                    slot: *slot,
                    remaining_amount: *remaining,
                    type_id: *type_id,
                });
                let state = if shown.is_some_and(|(_, pet)| pet == change.pet.id) {
                    PetScrollState::Summoned(state)
                } else {
                    PetScrollState::Dismissed(state)
                };
                owner.client.send(PetScrollUpdate::new((*scroll).into(), &state));
            },
        }
        false
    });
}

fn refuse(client: &Client, effect: &Effect) {
    match effect {
        Effect::Summon { .. } | Effect::Extend { .. } => client.send(ItemUseResponse::Failure { error_code: BUSY }),
        Effect::Move(_) | Effect::Drop { .. } => client.send(InventoryOperationResult::Failure(Error::Busy)),
    }
}

/// The reply repeats the request. A teleport in between gave the pet a new ID.
fn accepted(operation: Operation, pet: u32) -> Option<Reply> {
    Some(match operation {
        Operation::MovePetItem { source, target, amount, .. } => Reply::MovePetItem { pet, source, target, amount },
        Operation::DropPetItem { slot, .. } => Reply::DropPetItem { pet, slot },
        Operation::WithdrawPetItem { pet_slot, inventory_slot, .. } => {
            Reply::WithdrawPetItem { pet, pet_slot, inventory_slot }
        },
        Operation::DepositPetItem { inventory_slot, pet_slot, .. } => {
            Reply::DepositPetItem { pet, inventory_slot, pet_slot }
        },
        _ => return None,
    })
}

pub(super) fn use_items(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    mut companions: ResMut<Companions>,
    mut ids: ResMut<EntityIdPool>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        if !claims_item_use(&owner.inventory, &event.input) {
            continue;
        }
        if !owner.may_change(exchanges.busy(event.player)) {
            owner.client.send(ItemUseResponse::Failure { error_code: BUSY });
            continue;
        }
        let result = plan_use(&owner, &event.input, companions.active(event.player).is_some());
        match result {
            Err(error_code) => owner.client.send(ItemUseResponse::Failure { error_code }),
            Ok(Use::Store { bag, pet, effect }) => store.submit(event.player, &mut owner, bag, pet, effect),
            Ok(Use::Return(id)) => {
                let summoned = owner.keeper.as_ref().and_then(|keeper| keeper.get(id)).is_some_and(|pet| {
                    companions.summon(event.player, *owner.entity, *owner.position, pet, &mut ids)
                });
                owner.client.send(if summoned {
                    ItemUseResponse::Success {
                        slot: event.input.slot,
                        remaining_amount: 1,
                        type_id: event.input.type_id,
                    }
                } else {
                    ItemUseResponse::Failure { error_code: BUSY }
                });
            },
        }
    }
}

enum Use {
    /// Bring back a pet that is already stored.
    Return(u64),
    Store { bag: Vec<InventoryChange>, pet: Pet, effect: Effect },
}

fn plan_use(owner: &OwnerItem, request: &ItemUseRequest, summoned: bool) -> Result<Use, u16> {
    let keeper = owner.keeper.as_deref().ok_or(BUSY)?;
    let (slot, item) = item_in_bag(&owner.inventory, request.slot).ok_or(INVALID_ITEM)?;
    let reference = item.reference;
    if !reference.common.service || reference.common.type_id.to_packed_le_bytes() != request.type_id {
        return Err(INVALID_ITEM);
    }
    let mut bag = owner.inventory.merchant_preview();
    if is_time_extension(reference) {
        let &[target] = request.extra.as_slice() else { return Err(INVALID_ITEM) };
        let (scroll, target) = item_in_bag(&owner.inventory, target).ok_or(INVALID_ITEM)?;
        let mut pet = pet_id(&target).and_then(|id| keeper.get(id)).ok_or(INVALID_ITEM)?.clone();
        pet.expires_at = extended(pet.expires_at, unix_now(), reference.params[0] as i64).ok_or(INVALID_ITEM)?;
        bag.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
        let effect = Effect::Extend {
            slot: request.slot,
            remaining: bag.get_item_at(slot).map_or(0, Item::stack_size),
            type_id: request.type_id,
            scroll,
        };
        return Ok(Use::Store { bag: bag.take_final_slots(), pet, effect });
    }
    if summoned || !is_pickup_pet_scroll(reference) || item.stack_size() != 1 || !request.extra.is_empty() {
        return Err(INVALID_ITEM);
    }
    if reference.required_level.is_some_and(|level| owner.level.current_level() < level.get()) {
        return Err(LEVEL_TOO_LOW);
    }
    if let Some(id) = pet_id(&item) {
        let pet = keeper.get(id).ok_or(INVALID_ITEM)?;
        // An expired pet only comes back to hand over what it still carries.
        return if pet.expired() && pet.bag.items().next().is_none() { Err(INVALID_ITEM) } else { Ok(Use::Return(id)) };
    }
    let model = reference.linked_skill.as_deref().and_then(|code| WorldData::characters().find_code(code));
    let model = model
        .filter(|model| model.common.service && model.common.type_id == TypeId(1, 2, 3, 4) && model.run_speed > 0)
        .ok_or(INVALID_ITEM)?;
    let expires_at = extended(0, unix_now(), reference.params[0] as i64).ok_or(INVALID_ITEM)?;
    let id = loop {
        let id = rand::rng().random_range(1..=i64::MAX as u64);
        if keeper.get(id).is_none() {
            break id;
        }
    };
    let pet = Pet::new(id, reference.common.ref_id, model, expires_at);
    if pet.bag.size() == 0 {
        return Err(INVALID_ITEM);
    }
    bag.put_item_at(slot, Item { variance: Some(id), ..item }).map_err(|_| INVALID_ITEM)?;
    let effect = Effect::Summon { slot: request.slot, type_id: request.type_id };
    Ok(Use::Store { bag: bag.take_final_slots(), pet, effect })
}

/// Item data counts pet time in minutes. Time that already ran out is not owed.
pub(super) fn extended(expires_at: i64, now: i64, minutes: i64) -> Option<i64> {
    let until = expires_at.max(now).checked_add(minutes.checked_mul(60).filter(|&seconds| seconds > 0)?)?;
    (until - now <= LONGEST_LIFETIME).then_some(until)
}

pub(super) fn bag_operations(
    mut requests: MessageReader<PlayerInputEvent<InventoryOperation>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    mut store: Store,
) {
    for event in requests.read() {
        let operation = event.input.data;
        let Some(uid) = operation.companion() else { continue };
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let pet = companions.shown_to_owner(event.player).filter(|&(shown, _)| shown == uid);
        let pet = pet.and_then(|(_, id)| owner.keeper.as_ref()?.get(id).cloned());
        let result = if !owner.may_change(exchanges.busy(event.player)) {
            Err(Error::Busy)
        } else {
            pet.ok_or(Error::InvalidTarget).and_then(|pet| plan_operation(&owner.inventory, *owner.position, pet, operation))
        };
        match result {
            Ok((bag, pet, effect)) => store.submit(event.player, &mut owner, bag, pet, effect),
            Err(error) => owner.client.send(InventoryOperationResult::Failure(error)),
        }
    }
}

pub(super) fn plan_operation(
    inventory: &PlayerInventory,
    position: Position,
    mut pet: Pet,
    operation: Operation,
) -> Result<(Vec<InventoryChange>, Pet, Effect), Error> {
    let mut bag = inventory.merchant_preview();
    let cell = |raw| match inventory.slot_from_raw(raw) {
        Ok(slot @ MainInventorySlot::Bag(_)) => Ok(slot),
        _ => Err(Error::InvalidTarget),
    };
    let effect = match operation {
        Operation::MovePetItem { source, target, amount, .. } => {
            pet.bag.move_item(source, target, amount)?;
            Effect::Move(operation)
        },
        Operation::DepositPetItem { inventory_slot, pet_slot, .. } => {
            let slot = cell(inventory_slot)?;
            let item = *inventory.get_item_at(slot).ok_or(Error::InvalidTarget)?;
            may_be_carried(&item)?;
            if pet_slot >= pet.bag.size() {
                return Err(Error::InvalidTarget);
            }
            if pet.expired() {
                return Err(Error::Unusable);
            }
            let (left, placed) = transfer(item, pet.bag.get(pet_slot).copied(), item.stack_size())?;
            replace(&mut bag, slot, left)?;
            pet.bag.set(pet_slot, Some(placed));
            Effect::Move(operation)
        },
        Operation::WithdrawPetItem { pet_slot, inventory_slot, .. } => {
            let slot = cell(inventory_slot)?;
            let item = *pet.bag.get(pet_slot).ok_or(Error::InvalidTarget)?;
            let (left, placed) = transfer(item, inventory.get_item_at(slot).copied(), item.stack_size())?;
            // An exchange puts the item from the main bag into the pet.
            if let Some(back) = left.filter(|back| !back.same_stack_kind(&item)) {
                may_be_carried(&back)?;
                if pet.expired() {
                    return Err(Error::Unusable);
                }
            }
            replace(&mut bag, slot, Some(placed))?;
            pet.bag.set(pet_slot, left);
            Effect::Move(operation)
        },
        Operation::DropPetItem { slot, .. } => {
            let item = *pet.bag.get(slot).ok_or(Error::InvalidTarget)?;
            crate::game::inventory::check_public_drop(&item)?;
            pet.bag.set(slot, None);
            let mut spawn = SpawnDrop::new(item, position.location(), None);
            spawn.fallback_y = position.as_protocol().pos_y;
            Effect::Drop { operation, spawn: Some(spawn) }
        },
        _ => return Err(Error::InvalidTarget),
    };
    Ok((bag.take_final_slots(), pet, effect))
}

fn replace(bag: &mut PlayerInventory, slot: MainInventorySlot, item: Option<Item>) -> Result<(), Error> {
    match item {
        Some(item) => bag.put_item_at(slot, item).map_err(|_| Error::InvalidTarget),
        None => {
            bag.remove_from_slot(slot);
            Ok(())
        },
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    (1..=LONGEST_NAME).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(super) fn pet_requests(
    mut dismissals: MessageReader<PlayerInputEvent<PetDismissRequest>>,
    mut names: MessageReader<PlayerInputEvent<PetRenameRequest>>,
    mut settings: MessageReader<PlayerInputEvent<PetSettingsRequest>>,
    mut owners: Query<Owner>,
    mut companions: ResMut<Companions>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for event in dismissals.read() {
        let Ok(owner) = owners.get_mut(event.player) else { continue };
        let pet = companions.shown_to_owner(event.player).filter(|&(uid, _)| uid == event.input.pet);
        let error = if pet.is_none() {
            Some(INVALID_ITEM)
        } else if owner.keeper.as_ref().is_none_or(|keeper| keeper.locked) {
            Some(BUSY)
        } else {
            None
        };
        if let Some(reason) = error {
            owner.client.send(PetDismissResponse::Failure { reason });
            continue;
        }
        owner.client.send(PetDismissResponse::Success);
        companions.dismiss(event.player);
    }
    for event in names.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let shown = companions.shown_to_owner(event.player).filter(|&(uid, _)| uid == event.input.pet);
        let pet = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let pet = pet.zip(shown).and_then(|(keeper, (_, id))| keeper.get_mut(id));
        let Some(pet) = pet.filter(|_| valid_name(&event.input.name)) else {
            owner.client.send(PetRenameResponse::Failure { reason: INVALID_ITEM });
            continue;
        };
        if pet.name != event.input.name {
            pet.name = event.input.name.clone();
            store::save(&mut writes, &tasks, &pool, owner.player, pet);
        }
        owner.client.send(PetRenameResponse::Success);
        owner.client.send(CompanionUpdate {
            companion: event.input.pet,
            change: CompanionChange::Renamed(event.input.name.clone()),
        });
    }
    for event in settings.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let PetSettingsRequest { pet: uid, kind, settings } = event.input;
        let shown = companions.shown_to_owner(event.player).filter(|&(shown, _)| shown == uid && kind == PICKUP_SETTINGS);
        let pet = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let Some(pet) = pet.zip(shown).and_then(|(keeper, (_, id))| keeper.get_mut(id)) else {
            owner.client.send(PetSettingsResponse::Failure { reason: INVALID_ITEM });
            continue;
        };
        if pet.settings != settings {
            pet.settings = settings;
            store::save(&mut writes, &tasks, &pool, owner.player, pet);
        }
        owner.client.send(PetSettingsResponse::Success { pet: uid, kind, settings });
    }
}
