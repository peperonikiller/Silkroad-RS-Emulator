//! Requests of the owner. A change of the main bag and the pet bag is one
//! transaction: both stay locked and unchanged until it is stored.
use super::cargo::{self, Deal, TRADE_RANGE};
use super::health::{self, Care};
use super::pet::{may_be_carried, transfer, Kind, Pet, PetKeeper};
use super::store::{self, Landed, Payment, PetWrite};
use super::world::{flat, Companions};
use super::*;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, EntityIdPool};
use crate::game::drop::SpawnDrop;
use crate::game::exchange::Exchanges;
use crate::game::inventory::merchant;
use crate::game::jobs::{side_of, Career};
use crate::game::recovery::Recovery;
use crate::game::target::{OpenShop, Target};
use crate::persistence::{
    flush_inventory, BalanceWrite, HeldForReload, ProgressionWrites, VitalWrites, WriteOutcome,
};
use crate::tasks::TaskCreator;
use crate::world::{monster_data::is_town, EntityLookup, WorldData};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use rand::RngExt;
use silkroad_game_base::{InventoryChange, SpawningState};
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationError as Error, InventoryOperationRequest as Operation,
    InventoryOperationResponseData as Reply, InventoryOperationResult, ItemUseResponse, PetScrollState,
};
use silkroad_protocol::world::JobType;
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
    /// An attack pet ate something.
    Feed { slot: u8, remaining: u16, type_id: [u8; 4] },
    /// A kit, a cure or a revival item.
    Care { slot: u8, remaining: u16, type_id: [u8; 4], care: Care },
    /// Goods bought or sold. The answer already names slot and count.
    Trade { payment: Payment, reply: Reply },
}

pub(super) enum Ticket {
    Bag(Receiver<WriteOutcome>),
    /// Holds the wallet until the answer is applied.
    Wallet(BalanceWrite<WriteOutcome, 1>),
}

impl Ticket {
    fn try_recv(&mut self) -> Result<WriteOutcome, TryRecvError> {
        match self {
            Self::Bag(result) => result.try_recv(),
            Self::Wallet(write) => write.result.try_recv(),
        }
    }
}

pub(super) struct Change {
    pub player: Entity,
    pub character: u32,
    pub result: Ticket,
    pub outcome: Option<WriteOutcome>,
    /// The same answer for the last save of a player who leaves.
    pub landed: Landed,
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
    vitals: ResMut<'w, VitalWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

impl Store<'_> {
    fn submit(&mut self, entity: Entity, owner: &mut OwnerItem, bag: Vec<InventoryChange>, mut pet: Pet, effect: Effect) {
        let Some(keeper) = owner.keeper.as_deref_mut() else { return };
        flush_inventory(&mut self.writes, &self.tasks, &self.pool, owner.player, &mut owner.inventory);
        let bag: Arc<[_]> = bag.into();
        let write = PetWrite::of(owner.player.character.id, &mut pet);
        let (pool, stored) = ((**self.pool).clone(), bag.clone());
        let account = owner.player.user.id;
        let landed = Landed::default();
        let result = if let Effect::Trade { payment, .. } = &effect {
            let (payment, character) = (*payment, owner.player.character.id);
            let work = async move { store::commit(&pool, &write, &stored, Some(payment)).await };
            let Some(write) = self.writes.enqueue_wallet(&mut self.vitals, &self.tasks, account, character, work) else {
                refuse(owner.client, &effect);
                return;
            };
            Ticket::Wallet(write)
        } else {
            let landed = landed.clone();
            let work = async move {
                let outcome = store::commit(&pool, &write, &stored, None).await;
                let _ = landed.set(outcome);
                outcome
            };
            Ticket::Bag(self.writes.enqueue(&self.tasks, account, work))
        };
        owner.inventory.quest_pending = true;
        keeper.locked = true;
        self.pending.0.push(Change {
            player: entity,
            character: owner.player.character.id,
            result,
            outcome: None,
            landed,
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
    gold: &'static mut GoldPouch,
    career: Option<&'static Career>,
    shop: (Option<&'static Target>, Option<&'static OpenShop>),
    keeper: Option<&'static mut PetKeeper>,
    recovering: Has<Recovery>,
    status: Option<&'static ActiveStatusEffects>,
}

impl OwnerItem<'_, '_> {
    /// Hunter or thief while the outfit is worn. None while `jobs` is off.
    fn side(&self) -> Option<JobType> {
        self.career.and_then(|_| side_of(&self.inventory))
    }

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
    mut commands: Commands,
) {
    let waiting = std::mem::take(&mut pending.0);
    for mut change in waiting {
        if settle_one(&mut change, &mut owners, &mut companions, &mut ids, &mut drops) {
            pending.0.push(change);
        } else if change.outcome == Some(WriteOutcome::Uncertain)
            && owners.get(change.player).is_ok_and(|owner| owner.player.character.id == change.character)
        {
            tracing::warn!(character = change.character, "Pet change was not acknowledged. Reload required.");
            if let Ticket::Wallet(write) = change.result {
                commands.entity(change.player).try_insert(HeldForReload(write.into_parts().1));
            }
            disconnect.write(ClientDisconnectedEvent(change.player));
        }
    }
}

/// True while the change has to wait.
fn settle_one(
    change: &mut Change,
    owners: &mut Query<Owner>,
    companions: &mut Companions,
    ids: &mut EntityIdPool,
    drops: &mut MessageWriter<SpawnDrop>,
) -> bool {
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
        return false;
    }
    let shown = companions.shown_pet(change.player, change.pet.id);
    let trade = matches!(change.effect, Effect::Trade { .. });
    if trade && (!owner.present() || shown.is_none()) {
        // The shop that the answer refers to is closed by now.
        change.outcome = Some(WriteOutcome::Uncertain);
        return false;
    }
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
    let active = companions.get_mut(change.player, change.pet.kind).filter(|active| active.pet == change.pet.id);
    if let Some(active) = active {
        active.body.stored_as(change.pet.hp);
    }
    match &change.effect {
        Effect::Summon { slot, type_id } => {
            let reply = if companions.summon(change.player, *owner.entity, *owner.position, &change.pet, ids) {
                ItemUseResponse::Success { slot: *slot, remaining_amount: 1, type_id: *type_id }
            } else {
                ItemUseResponse::Failure { error_code: BUSY }
            };
            owner.client.send(reply);
        },
        Effect::Move(operation) | Effect::Drop { operation, .. } => {
            if let Some(reply) = shown.and_then(|uid| accepted(*operation, uid)) {
                owner.client.send(InventoryOperationResult::Success(reply));
            }
        },
        Effect::Extend { slot, remaining, type_id, scroll } => {
            owner.client.send(ItemUseResponse::Success {
                slot: *slot,
                remaining_amount: *remaining,
                type_id: *type_id,
            });
            let state = if shown.is_some() {
                PetScrollState::Summoned(state)
            } else {
                PetScrollState::Dismissed(state)
            };
            owner.client.send(PetScrollUpdate::new((*scroll).into(), &state));
        },
        Effect::Feed { slot, remaining, type_id } => {
            owner.client.send(ItemUseResponse::Success {
                slot: *slot,
                remaining_amount: *remaining,
                type_id: *type_id,
            });
            if let Some(companion) = shown {
                let change = CompanionChange::Hunger(change.pet.hunger);
                owner.client.send(CompanionUpdate { companion, change });
            }
        },
        Effect::Care { slot, remaining, type_id, care } => {
            owner.client.send(ItemUseResponse::Success {
                slot: *slot,
                remaining_amount: *remaining,
                type_id: *type_id,
            });
            let active = companions.get_mut(change.player, change.pet.kind).filter(|active| active.pet == change.pet.id);
            if let Care::Revive(scroll) = *care {
                owner.client.send(PetScrollUpdate::new(scroll.into(), &change.pet.resting()));
            } else if let Some(active) = active {
                active.treat(*care, change.pet.full_hp());
            }
        },
        Effect::Trade { payment, reply } => {
            *owner.gold = GoldPouch::new(payment.after);
            owner.client.send(InventoryOperationResult::Success(reply.clone()));
        },
    }
    false
}

fn refuse(client: &Client, effect: &Effect) {
    match effect {
        Effect::Summon { .. } | Effect::Extend { .. } | Effect::Feed { .. } | Effect::Care { .. } => {
            client.send(ItemUseResponse::Failure { error_code: BUSY })
        },
        Effect::Move(_) | Effect::Drop { .. } | Effect::Trade { .. } => client.send(InventoryOperationResult::Failure(Error::Busy)),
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
    (settings, time): (Res<GameConfig>, Res<Time>),
) {
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let extras = settings.systems.pet_extras;
        if !claims_item_use(&owner.inventory, &event.input, extras) {
            continue;
        }
        if !owner.may_change(exchanges.busy(event.player)) {
            owner.client.send(ItemUseResponse::Failure { error_code: BUSY });
            continue;
        }
        if extras && item_in_bag(&owner.inventory, event.input.slot).is_some_and(|(_, item)| health::is_care(item.reference)) {
            let Some(keeper) = owner.keeper.as_deref_mut() else { continue };
            let context = (event.player, owner.level.current_level(), time.elapsed());
            match health::plan(&owner.inventory, keeper, &companions, context, &event.input) {
                Ok((bag, pet, effect)) => store.submit(event.player, &mut owner, bag, pet, effect),
                Err(error_code) => owner.client.send(ItemUseResponse::Failure { error_code }),
            }
            continue;
        }
        let shown = |uid| companions.shown_to_owner(event.player, uid);
        let result = plan_use(&owner, &event.input, |kind| companions.active(event.player, kind).is_some(), shown);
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

fn plan_use(
    owner: &OwnerItem,
    request: &ItemUseRequest,
    summoned: impl Fn(Kind) -> bool,
    shown: impl Fn(u32) -> Option<u64>,
) -> Result<Use, u16> {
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
        let pet = keeper.of_scroll(&target).ok().flatten().filter(|pet| pet.kind == Kind::Pickup);
        let mut pet = pet.ok_or(INVALID_ITEM)?.clone();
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
    if is_pet_food(reference) {
        // The world ID of the pet (00885220).
        let uid = request.extra.as_slice().try_into().map(u32::from_le_bytes).map_err(|_| INVALID_ITEM)?;
        let pet = shown(uid).and_then(|id| keeper.get(id)).filter(|pet| pet.kind == Kind::Attack);
        let mut pet = pet.ok_or(INVALID_ITEM)?.clone();
        let percent = u32::try_from(reference.params[0]).ok().filter(|&percent| percent > 0).ok_or(INVALID_ITEM)?;
        pet.feed(percent).ok_or(NOT_HUNGRY)?;
        bag.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
        let effect = Effect::Feed {
            slot: request.slot,
            remaining: bag.get_item_at(slot).map_or(0, Item::stack_size),
            type_id: request.type_id,
        };
        return Ok(Use::Store { bag: bag.take_final_slots(), pet, effect });
    }
    let kind = Kind::of_scroll(reference).ok_or(INVALID_ITEM)?;
    if item.stack_size() != 1 || !request.extra.is_empty() {
        return Err(INVALID_ITEM);
    }
    if owner.status.is_some_and(ActiveStatusEffects::is_action_blocked) {
        return Err(BUSY);
    }
    if kind == Kind::Transport {
        may_lead(owner, reference)?;
        if summoned(kind) {
            return Err(TRANSPORT_OUT);
        }
    } else if summoned(kind) {
        return Err(INVALID_ITEM);
    } else if reference.required_level.is_some_and(|level| owner.level.current_level() < level.get()) {
        return Err(LEVEL_TOO_LOW);
    }
    if let Some(pet) = keeper.of_scroll(&item).map_err(|()| INVALID_ITEM)? {
        if pet.is_dead() {
            return Err(PET_IS_DEAD);
        }
        // An expired pet only comes back to hand over what it still carries.
        return if pet.expired() && pet.bag.items().next().is_none() { Err(INVALID_ITEM) } else { Ok(Use::Return(pet.id)) };
    }
    let model = reference.linked_skill.as_deref().and_then(|code| WorldData::characters().find_code(code));
    let model = model
        .filter(|model| model.common.service && Kind::of_model(model) == Some(kind) && model.run_speed > 0)
        .ok_or(INVALID_ITEM)?;
    let expires_at = match kind {
        Kind::Pickup => extended(0, unix_now(), reference.params[0] as i64).ok_or(INVALID_ITEM)?,
        // The client shows no time for a transport, so it has no end.
        Kind::Transport | Kind::Attack => i64::MAX,
    };
    // This also replaces a stray number. The new pet starts empty.
    let id = loop {
        let id = rand::rng().random_range(1..=i64::MAX as u64);
        if keeper.get(id).is_none() && !keeper.unreadable.contains(&id) {
            break id;
        }
    };
    let pet = Pet::new(id, reference.common.ref_id, kind, model, expires_at);
    if pet.bag.size() == 0 && kind != Kind::Attack {
        return Err(INVALID_ITEM);
    }
    bag.put_item_at(slot, Item { variance: Some(id), ..item }).map_err(|_| INVALID_ITEM)?;
    let effect = Effect::Summon { slot: request.slot, type_id: request.type_id };
    Ok(Use::Store { bag: bag.take_final_slots(), pet, effect })
}

/// Only a hunter or thief in the outfit leads a transport, and a thief not from
/// a town. The level of a transport scroll is a job level: requirement type 6
/// is on these scrolls and on nothing else.
fn may_lead(owner: &OwnerItem, reference: &RefItemData) -> Result<(), u16> {
    let side = owner.side().ok_or(TRANSPORT_NOT_USABLE)?;
    if side == JobType::Thief && is_town(owner.position.location().region()) {
        return Err(TRANSPORT_NOT_USABLE);
    }
    let level = owner.career.map_or(0, Career::level);
    if reference.required_level.is_some_and(|needed| level < needed.get()) {
        return Err(JOB_LEVEL_TOO_LOW);
    }
    Ok(())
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
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut store: Store,
) {
    for event in requests.read() {
        let operation = event.input.data;
        let Some(uid) = operation.companion() else { continue };
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let pet = companions.shown_to_owner(event.player, uid);
        let pet = pet.and_then(|id| owner.keeper.as_ref()?.get(id).cloned());
        let result = if !owner.may_change(exchanges.busy(event.player)) {
            Err(Error::Busy)
        } else if let Operation::BuyCargo { npc_unique_id, .. } | Operation::SellCargo { npc_unique_id, .. } = operation {
            let place = companions.position(event.player, uid);
            pet.zip(place).ok_or(Error::NoTransport).and_then(|(pet, place)| {
                if owner.side().is_none() {
                    return Err(Error::NoTransport);
                }
                let context = (owner.health, owner.shop.0, owner.shop.1);
                let shop = merchant::shop_id(&lookup, &npcs, owner.position, npc_unique_id, context)
                    .ok_or(Error::InvalidTarget)?;
                if flat(place, owner.position.position()) > TRADE_RANGE {
                    return Err(Error::TransportTooFar);
                }
                let before = owner.gold.amount();
                let Deal { pet, gold, reply } = cargo::plan(pet, before, operation, |tab, slot| {
                    let offer = WorldData::get_npc_shop_item(shop, tab, slot)?;
                    Some((offer, WorldData::items().find_id(offer.item_id)?))
                })?;
                Ok((vec![], pet, Effect::Trade { payment: Payment { before, after: gold }, reply }))
            })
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
    if pet.kind == Kind::Transport && !matches!(operation, Operation::MovePetItem { .. }) {
        // Goods leave a transport only at a merchant.
        return Err(Error::CannotBeStored);
    }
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
    mut dismissals: MessageReader<PlayerInputEvent<DismissPet>>,
    mut releases: MessageReader<PlayerInputEvent<PetReleaseRequest>>,
    #[cfg(feature = "riding-horses")] rides: Res<crate::game::mounts::Rides>,
    mut names: MessageReader<PlayerInputEvent<PetRenameRequest>>,
    mut settings: MessageReader<PlayerInputEvent<PetSettingsRequest>>,
    mut owners: Query<Owner>,
    mut companions: ResMut<Companions>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    // The client sends one request for transports and one for all other pets.
    let dismissals = dismissals.read().map(|event| (event.player, event.input.unique_id, false));
    let releases = releases.read().map(|event| (event.player, event.input.pet, true));
    for (player, uid, transport) in dismissals.chain(releases) {
        // The riding system answers for its horses.
        #[cfg(feature = "riding-horses")]
        if transport && rides.has_vehicle(player, uid) {
            continue;
        }
        let Ok(owner) = owners.get_mut(player) else { continue };
        let pet = companions
            .shown_to_owner(player, uid)
            .and_then(|id| owner.keeper.as_ref()?.get(id))
            .filter(|pet| (pet.kind == Kind::Transport) == transport);
        let error = if pet.is_none() {
            Some(INVALID_ITEM)
        } else if owner.keeper.as_ref().is_none_or(|keeper| keeper.locked) {
            Some(BUSY)
        } else {
            None
        };
        if let Some(reason) = error {
            if transport {
                owner.client.send(PetReleaseResponse::Failure { reason });
            } else {
                owner.client.send(DismissPetResult::Failure { reason });
            }
            continue;
        }
        if transport {
            owner.client.send(PetReleaseResponse::Success);
        } else {
            owner.client.send(DismissPetResult::Success);
        }
        companions.dismiss(player, uid);
    }
    for event in names.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let shown = companions.shown_to_owner(event.player, event.input.pet);
        let pet = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let pet = pet.zip(shown).and_then(|(keeper, id)| keeper.get_mut(id));
        let Some(pet) = pet.filter(|pet| pet.kind != Kind::Transport).filter(|_| valid_name(&event.input.name)) else {
            let reason = if valid_name(&event.input.name) { INVALID_ITEM } else { NAME_NOT_ALLOWED };
            owner.client.send(PetRenameResponse::Failure { reason });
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
        let shown = companions.shown_to_owner(event.player, uid);
        let pet = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let pet = pet.zip(shown).and_then(|(keeper, id)| keeper.get_mut(id));
        let Some(pet) = pet.filter(|pet| matches!((pet.kind, kind), (Kind::Pickup, PICKUP_SETTINGS) | (Kind::Attack, COMMAND_SETTINGS))) else {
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
