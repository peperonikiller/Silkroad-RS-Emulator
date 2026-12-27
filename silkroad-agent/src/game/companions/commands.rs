//! Requests of the owner. A change of the main bag and the pet bag is one
//! transaction: both stay locked and unchanged until it is stored.
use super::cargo::{self, Deal, TRADE_RANGE};
use super::health::Care;
use super::pet::{may_be_carried, transfer, Kind, Pet, PetKeeper};
use super::store::{self, Payment, PetWrite};
use super::world::{apart, Active, Companions};
use super::*;
use crate::comp::drop::Drop;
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
use crate::game::jobs::{for_goods, side_of, Career, Gain, BUYER_OF_STOLEN_GOODS};
use crate::game::recovery::Recovery;
use crate::game::target::{OpenShop, Target};
use crate::persistence::{
    flush_inventory, flush_progress, BalanceWrite, HeldForReload, ProgressHold, ProgressItem, ProgressionWrites,
    VitalWrites, WriteOutcome,
};
use crate::tasks::TaskCreator;
use crate::world::{monster_data::is_town, EntityLookup, WorldData};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use silkroad_game_base::{InventoryChange, SpawningState};
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationError as Error, InventoryOperationRequest as Operation,
    InventoryOperationResponseData as Reply, InventoryOperationResult, ItemInfo, ItemUseResponse, PetScrollState,
};
use silkroad_protocol::world::JobType;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Local choice: the pause between two cures or transport kits of one kind, as for other items.
const CARE_PAUSE: Duration = Duration::from_secs(1);
/// Local choice: extensions stop adding up at one year ahead.
const LONGEST_LIFETIME: i64 = 365 * 24 * 60 * 60;

#[derive(Clone, Copy)]
pub(super) struct Escort {
    entity: Entity,
    account: i32,
    character: u32,
    gain: Gain,
}

pub(super) enum Effect {
    /// The first use of a scroll. It brings the pet into the world.
    Summon { slot: u8, type_id: [u8; 4] },
    /// Only a change inside the two bags.
    Move(Operation),
    /// An item that leaves the character. It appears once it is stored.
    Drop { operation: Operation, spawn: Option<SpawnDrop> },
    ScrollChange { slot: u8, remaining: u16, type_id: [u8; 4], scroll: MainInventorySlot },
    /// Food or a recovery potion for a living attack pet.
    Feed { slot: u8, remaining: u16, type_id: [u8; 4] },
    /// A cure for an attack pet or a kit for a transport.
    Care { slot: u8, remaining: u16, type_id: [u8; 4], care: Care },
    /// Goods bought or sold. The answer already names slot and count.
    Trade { payment: Payment, gain: Option<Gain>, escorts: Vec<Escort>, reply: Reply },
    /// A destroyed or released transport loses its goods. They appear once that is stored.
    Raid { spoils: Vec<SpawnDrop>, rewards: Vec<Escort>, manual: bool },
    /// Goods from the ground for the bag of a transport. The drop is claimed
    /// until the answer.
    Haul { drop: Option<Entity>, stacks: Vec<(u8, Item)> },
    Fellow(super::fellow::Act),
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
    pub(super) fn save_pet(&mut self, player: &Player, pet: &mut Pet) {
        store::save(&mut self.writes, &self.tasks, &self.pool, player, pet);
    }

    /// Before a change that holds the skill points. See `ProgressHold`.
    pub(super) fn flush_progress(
        &mut self, player: &Player, progress: Option<ProgressItem>, masteries: Option<&crate::comp::mastery::MasteryKnowledge>,
    ) {
        flush_progress(&mut self.writes, &self.tasks, &self.pool, player, progress, masteries);
    }

    /// Lock an eligible attacker's progression only if the cargo write was queued.
    pub(super) fn submit_raid(
        &mut self, owners: &mut Query<Owner>, trader: Entity, killer: Option<Entity>,
        pet: Pet, spoils: Vec<SpawnDrop>,
    ) {
        let Ok(victim) = owners.get(trader) else { return };
        let mut rewards = Vec::new();
        if let Some(entity) = killer {
            if let Ok(attacker) = owners.get(entity) {
                if let Some(career) = attacker.career.filter(|c| c.alias().is_some()) {
                    let opposing = attacker.player.user.id != victim.player.user.id
                        && side_of(attacker.inventory) == Some(JobType::Thief)
                        && side_of(victim.inventory) == Some(JobType::Hunter)
                        && !attacker.recovering && attacker.player.character.state == SpawningState::Finished;
                    if opposing {
                        if attacker.inventory.busy() { return; }
                        if let Some(gain) = crate::game::jobs::for_transport(career, attacker.level.current_level()) {
                            rewards.push(Escort { entity, account: attacker.player.user.id,
                                character: attacker.player.character.id, gain });
                        }
                    }
                }
            }
        }
        let mut owner = owners.get_mut(trader).expect("checked owner");
        let next = self.pending.0.len();
        self.submit(trader, &mut owner, vec![], pet, Effect::Raid { spoils, rewards, manual: false });
        if let Some(Change { effect: Effect::Raid { rewards, .. }, .. }) = self.pending.0.get(next) {
            for reward in rewards {
                if let Ok(mut peer) = owners.get_mut(reward.entity) {
                    peer.inventory.quest_pending = true;
                }
            }
        }
    }

    pub(super) fn submit(&mut self, entity: Entity, owner: &mut OwnerItem, bag: Vec<InventoryChange>, mut pet: Pet, effect: Effect) {
        let Some(keeper) = owner.keeper.as_deref_mut() else { return };
        flush_inventory(&mut self.writes, &self.tasks, &self.pool, owner.player, &mut owner.inventory);
        let bag: Arc<[_]> = bag.into();
        let mut write = PetWrite::of(owner.player.character.id, &mut pet);
        if let Effect::Fellow(act) = &effect {
            write.also = act.also(owner.player.character.id);
        }
        let (pool, stored) = ((**self.pool).clone(), bag.clone());
        let account = owner.player.user.id;
        let nobody = vec![];
        let settlement = match &effect {
            Effect::Fellow(act) if act.payment().is_some() => Some((act.payment(), None, &nobody)),
            Effect::Trade { payment, gain, escorts, .. } => Some((Some(*payment), *gain, escorts)),
            Effect::Raid { rewards, .. } if !rewards.is_empty() => Some((None, None, rewards)),
            _ => None,
        };
        let result = if let Some((payment, gain, escorts)) = settlement {
            let character = owner.player.character.id;
            let accounts = std::iter::once(account).chain(escorts.iter().map(|e| e.account)).collect();
            let shares: Vec<_> = escorts.iter().map(|e| (e.character, e.gain)).collect();
            let work = async move { store::commit_sale(&pool, &write, &stored, payment, gain, &shares).await };
            let Some(write) = self.writes.enqueue_sale(&mut self.vitals, &self.tasks, accounts, character, work) else {
                refuse(owner.client, &effect);
                return;
            };
            Ticket::Wallet(write)
        } else {
            let work = async move { store::commit(&pool, &write, &stored, None, None).await };
            Ticket::Bag(self.writes.enqueue(&self.tasks, account, work))
        };
        owner.inventory.quest_pending = true;
        keeper.locked = true;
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
    pub(super) client: &'static Client,
    entity: &'static GameEntity,
    pub(super) player: &'static Player,
    pub(super) level: &'static Leveled,
    pub(super) health: &'static Health,
    pub(super) position: &'static Position,
    pub(super) inventory: &'static mut PlayerInventory,
    pub(super) gold: &'static mut GoldPouch,
    career: Option<&'static mut Career>,
    pub(super) shop: (Option<&'static Target>, Option<&'static OpenShop>),
    pub(super) keeper: Option<&'static mut PetKeeper>,
    recovering: Has<Recovery>,
    status: Option<&'static ActiveStatusEffects>,
    pub(super) points: Option<&'static mut crate::comp::exp::SP>,
    pub(super) points_held: super::fellow::Held,
}

impl OwnerItem<'_, '_> {
    /// Hunter or thief while the outfit is worn. None while `jobs` is off.
    pub(super) fn side(&self) -> Option<JobType> {
        self.career.as_ref().and_then(|_| side_of(&self.inventory))
    }

    /// The name that everybody else sees.
    pub(super) fn shown_name(&self) -> &str {
        let alias = self.side().and(self.career.as_ref()).and_then(|career| career.alias());
        alias.unwrap_or(&self.player.character.name)
    }

    fn present(&self) -> bool {
        self.player.character.state == SpawningState::Finished && !self.recovering
    }

    /// Bags may only change while nothing else is changing or showing them.
    pub(super) fn may_change(&self, trading: bool) -> bool {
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
    mut ground: Query<&mut Drop>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut commands: Commands,
) {
    let waiting = std::mem::take(&mut pending.0);
    for mut change in waiting {
        if settle_one(&mut change, &mut owners, &mut companions, &mut ids, (&mut drops, &mut ground, &mut commands), &mut disconnect) {
            pending.0.push(change);
        } else if change.outcome == Some(WriteOutcome::Uncertain)
            && owners.get(change.player).is_ok_and(|owner| owner.player.character.id == change.character)
        {
            tracing::warn!(character = change.character, "Pet change was not acknowledged. Reload required.");
            if let Ticket::Wallet(write) = change.result {
                commands.entity(change.player).try_insert(HeldForReload(write.into_parts().1));
            }
            disconnect.write(ClientDisconnectedEvent(change.player));
        } else if change.outcome != Some(WriteOutcome::Uncertain)
            && matches!(&change.effect, Effect::Fellow(act) if act.holds_points())
        {
            commands.entity(change.player).try_remove::<ProgressHold>();
        }
    }
}

/// True while the change has to wait.
fn settle_one(
    change: &mut Change,
    owners: &mut Query<Owner>,
    companions: &mut Companions,
    ids: &mut EntityIdPool,
    (drops, ground, commands): (&mut MessageWriter<SpawnDrop>, &mut Query<&mut Drop>, &mut Commands),
    disconnect: &mut MessageWriter<ClientDisconnectedEvent>,
) -> bool {
    if change.outcome.is_none() {
        change.outcome = match change.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            result => Some(result.unwrap_or(WriteOutcome::Uncertain)),
        };
    }
    let outcome = change.outcome.unwrap_or(WriteOutcome::Uncertain);
    // Resolve each escort once, even if the seller logged out or is teleporting.
    if let Effect::Trade { escorts, .. } | Effect::Raid { rewards: escorts, .. } = &mut change.effect {
        for escort in escorts.drain(..) {
            let Ok(mut peer) = owners.get_mut(escort.entity) else { continue };
            if peer.player.character.id != escort.character { continue; }
            if outcome == WriteOutcome::Uncertain || (outcome == WriteOutcome::Stored && !peer.present()) {
                disconnect.write(ClientDisconnectedEvent(escort.entity));
                continue;
            }
            peer.inventory.quest_pending = false;
            if outcome == WriteOutcome::Stored {
                if let Some(career) = peer.career.as_deref_mut() {
                    peer.client.send(career.grown(escort.gain));
                }
            }
        }
    }
    if outcome == WriteOutcome::Stored {
        // A committed drop exists even if its former owner is gone.
        if let Effect::Drop { spawn, .. } = &mut change.effect {
            if let Some(spawn) = spawn.take() {
                drops.write(spawn);
            }
        }
        if let Effect::Raid { spoils, .. } = &mut change.effect {
            drops.write_batch(std::mem::take(spoils));
        }
    }
    if let Effect::Haul { drop, .. } = &mut change.effect {
        // An unknown commit may have stored the goods, so nobody else gets them.
        super::raid::release(drop.take(), outcome == WriteOutcome::Rejected, ground, commands);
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
    let bag_operation = matches!(change.effect, Effect::Move(_) | Effect::Drop { .. })
        || matches!(&change.effect, Effect::Fellow(act) if act.moves_gear());
    // The client cannot learn of a change in the bag of a pet that never returns.
    let moved = bag_operation && outcome == WriteOutcome::Stored;
    let gone = moved && !companions.returns(change.player, change.pet.id);
    if trade && (!owner.present() || shown.is_none()) || gone {
        // The shop that the answer refers to is closed by now.
        change.outcome = Some(WriteOutcome::Uncertain);
        return false;
    }
    // Nothing is sent about a destroyed transport, so it does not wait.
    let raid = matches!(change.effect, Effect::Raid { .. });
    if !raid && !owner.present() || (moved && shown.is_none()) {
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
        Effect::Fellow(act) => act.settled(&mut owner, companions.get_mut(change.player, Kind::Fellow), &change.pet, shown),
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
        Effect::ScrollChange { slot, remaining, type_id, scroll } => {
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
                if type_id[3] == 4 {
                    use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarsUpdate};
                    owner.client.send(EntityBarsUpdate::hp(companion, EntityBarUpdateSource::Potion, change.pet.hp));
                } else {
                    let change = CompanionChange::Hunger(change.pet.hunger);
                    owner.client.send(CompanionUpdate { companion, change });
                }
            }
        },
        Effect::Care { slot, remaining, type_id, care } => {
            owner.client.send(ItemUseResponse::Success {
                slot: *slot,
                remaining_amount: *remaining,
                type_id: *type_id,
            });
            let active = companions.get_mut(change.player, change.pet.kind).filter(|active| active.pet == change.pet.id);
            if let Some(active) = active {
                active.treat(*care);
            }
        },
        Effect::Trade { payment, gain, reply, .. } => {
            *owner.gold = GoldPouch::new(payment.after);
            owner.client.send(InventoryOperationResult::Success(reply.clone()));
            if let Some((career, gain)) = owner.career.as_deref_mut().zip(*gain) {
                owner.client.send(career.grown(gain));
            }
        },
        Effect::Raid { manual, .. } => {
            if *manual {
                owner.client.send(PetReleaseResponse::Success);
            }
            companions.end(change.player, change.pet.id);
        }
        Effect::Haul { stacks, .. } => {
            for (slot, stack) in shown.is_some().then_some(stacks).into_iter().flatten() {
                let mut content = crate::game::chest::build_item_content_data(stack);
                if let Some(name) = &mut content.trade_owner {
                    name.clone_from(&owner.player.character.name);
                }
                let item = ItemInfo { rent: crate::game::devil::rent(stack), content };
                let pet = shown.unwrap_or_default();
                owner.client.send(InventoryOperationResult::Success(Reply::PetPickup { pet, slot: *slot, item }));
            }
        },
    }
    false
}

fn refuse(client: &Client, effect: &Effect) {
    match effect {
        Effect::Summon { .. } | Effect::ScrollChange { .. } | Effect::Feed { .. } | Effect::Care { .. } => {
            client.send(ItemUseResponse::Failure { error_code: BUSY })
        },
        Effect::Move(_) | Effect::Drop { .. } | Effect::Trade { .. } | Effect::Haul { .. } => {
            client.send(InventoryOperationResult::Failure(Error::Busy));
        },
        Effect::Fellow(act) => act.refused(client),
        Effect::Raid { manual: true, .. } => client.send(PetReleaseResponse::Failure { reason: BUSY }),
        // Tried again by `raid::fall`.
        Effect::Raid { .. } => {},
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

fn check_scroll(owner: &OwnerItem, item: &Item, summoned: impl Fn(Kind) -> bool) -> Result<Kind, u16> {
    let reference = item.reference;
    let kind = Kind::of_scroll(reference).ok_or(INVALID_ITEM)?;
    if !reference.common.service || item.stack_size() != 1 {
        return Err(INVALID_ITEM);
    }
    if owner.status.is_some_and(ActiveStatusEffects::is_action_blocked) {
        return Err(BUSY);
    }
    if kind == Kind::Transport {
        let region = owner.position.location().region();
        // Nobody comes into a fortress with one, and the war sends people away.
        if owner.position.copy_number() != 0 || region.is_dungeon() || crate::game::fortress::catalog::at(region).is_some() {
            return Err(NO_VEHICLE_IN_DUNGEON);
        }
        if owner.keeper.as_ref().is_some_and(|keeper| keeper.target_trade) {
            return Err(TRANSPORT_OUT);
        }
        may_lead(owner, reference)?;
        if summoned(kind) {
            return Err(TRANSPORT_OUT);
        }
    } else if summoned(kind) {
        return Err(INVALID_ITEM);
    } else if kind.fights() && (summoned(Kind::Attack) || summoned(Kind::Fellow)) {
        return Err(super::fellow::ONE_FIGHTER);
    } else if reference.required_level.is_some_and(|level| owner.level.current_level() < level.get()) {
        return Err(LEVEL_TOO_LOW);
    }
    Ok(kind)
}

/// Consume the persisted list once the owner can receive pet windows.
pub(super) fn resume_pets(
    mut owners: Query<(Entity, Owner), With<PetKeeper>>,
    mut companions: ResMut<Companions>,
    mut ids: ResMut<EntityIdPool>,
    exchanges: Res<Exchanges>,
    settings: Res<GameConfig>,
    mut store: Store,
) {
    for (entity, mut owner) in &mut owners {
        if owner.keeper.as_ref().is_none_or(|k| k.resume.is_empty())
            || !owner.may_change(exchanges.busy(entity))
        {
            continue;
        }
        let Some(keeper) = owner.keeper.as_deref_mut() else { continue };
        for id in std::mem::take(&mut keeper.resume) {
            let candidate = owner.inventory.items().find(|(_, item)| pet_id(item) == Some(id));
            let restored = candidate.is_some_and(|(slot, item)| {
                let Some(pet) = owner.keeper.as_ref().and_then(|k| k.of_scroll(item).ok().flatten()) else {
                    return false;
                };
                let busy = |kind| companions.active(entity, kind).is_some();
                if u8::from(slot) < 17 || pet.expired() || pet.is_dead() || !pet.model.common.service
                    || pet.model.run_speed == 0 || check_scroll(&owner, item, busy) != Ok(pet.kind)
                    || (pet.kind == Kind::Fellow && !settings.systems.fellow_pets)
                    || pet.fellow.as_ref().is_some_and(|fellow| fellow.may_return(owner.level.current_level()).is_err())
                {
                    return false;
                }
                if !companions.summon(entity, *owner.entity, *owner.position, pet, &mut ids) {
                    return false;
                }
                if let Some(active) = companions.get_mut(entity, pet.kind) {
                    active.remembered = true;
                }
                true
            });
            if !restored {
                store::remember(&mut store.writes, &store.tasks, &store.pool, owner.player, id, false);
            }
        }
    }
}

pub(super) fn use_items(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    mut companions: ResMut<Companions>,
    mut ids: ResMut<EntityIdPool>,
    mut store: Store,
    settings: Res<GameConfig>,
    time: Res<Time>,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let extras = settings.systems.pet_extras;
        if !claims_item_use(&owner.inventory, &event.input, extras) {
            continue;
        }
        if super::fellow::concerns(&owner.inventory, &event.input) {
            if !settings.systems.fellow_pets {
                owner.client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
                continue;
            } else if super::fellow::supplies::claims(&owner.inventory, &event.input) {
                continue;
            }
        }
        if !owner.may_change(exchanges.busy(event.player)) {
            owner.client.send(ItemUseResponse::Failure { error_code: BUSY });
            continue;
        }
        let shown = |uid| companions.shown_active(event.player, uid);
        let result = plan_use(&owner, &event.input, (extras, now), |kind| companions.active(event.player, kind).is_some(), shown);
        match result {
            Err(error_code) => {
                tracing::info!(slot = event.input.slot, kind = ?event.input.type_id, extra = event.input.extra.len(),
                    error_code, "704C companion item refused");
                owner.client.send(ItemUseResponse::Failure { error_code });
            },
            Ok(Use::Store { bag, pet, effect }) => {
                if let (Effect::Care { .. }, Some(keeper)) = (&effect, owner.keeper.as_deref_mut()) {
                    keeper.next_care.insert(event.input.kind(), now + CARE_PAUSE);
                }
                store.submit(event.player, &mut owner, bag, pet, effect);
            },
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

fn plan_use<'a>(
    owner: &OwnerItem,
    request: &ItemUseRequest,
    (extras, now): (bool, Duration),
    summoned: impl Fn(Kind) -> bool,
    shown: impl Fn(u32) -> Option<&'a Active>,
) -> Result<Use, u16> {
    let keeper = owner.keeper.as_deref().ok_or(BUSY)?;
    let (slot, item) = item_in_bag(&owner.inventory, request.slot).ok_or(INVALID_ITEM)?;
    let reference = item.reference;
    // Keep the original word with its flags for B04C.
    if !reference.common.service || !request.is_for(reference.common.type_id) {
        return Err(INVALID_ITEM);
    }
    let mut bag = owner.inventory.merchant_preview();
    let revival = reference.common.type_id == TypeId(3, 3, 1, 6);
    if is_time_extension(reference) || revival {
        let &[target] = request.extra.as_slice() else { return Err(INVALID_ITEM) };
        let (scroll, target) = item_in_bag(&owner.inventory, target).ok_or(INVALID_ITEM)?;
        let mut pet = keeper.of_scroll(&target).ok().flatten().ok_or(INVALID_ITEM)?.clone();
        if revival {
            // 00885220 accepts only a state-4 scroll of the correct family.
            if pet.kind != Kind::Attack || pet.hp != 0 || summoned(Kind::Attack) {
                return Err(INVALID_ITEM);
            }
            pet.hp = pet.model.hp.max(1);
        } else {
            if pet.kind != Kind::Pickup {
                return Err(INVALID_ITEM);
            }
            pet.expires_at = extended(pet.expires_at, unix_now(), reference.params[0] as i64).ok_or(INVALID_ITEM)?;
        }
        bag.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
        let effect = Effect::ScrollChange {
            slot: request.slot,
            remaining: bag.get_item_at(slot).map_or(0, Item::stack_size),
            type_id: request.type_id,
            scroll,
        };
        return Ok(Use::Store { bag: bag.take_final_slots(), pet, effect });
    }
    if is_pet_supply(reference) || (extras && is_cure(reference)) {
        if reference.required_level.is_some_and(|needed| owner.level.current_level() < needed.get()) {
            return Err(LEVEL_TOO_LOW);
        }
        // The world ID of the pet (00885220).
        let uid = request.extra.as_slice().try_into().map(u32::from_le_bytes).map_err(|_| INVALID_ITEM)?;
        let active = shown(uid).ok_or(INVALID_ITEM)?;
        if active.pet == summons::CALLED {
            return Err(INVALID_ITEM);
        }
        let mut pet = keeper.get(active.pet).ok_or(INVALID_ITEM)?.clone();
        // Only an attack pet eats, falls ill and keeps its health.
        let care = if is_cure(reference) || pet.kind != Kind::Attack {
            Some(super::health::plan(active, &pet, reference).filter(|_| extras).ok_or(INVALID_ITEM)?)
        } else {
            None
        };
        if active.health(&pet) == 0 {
            return Err(INVALID_ITEM);
        }
        if care.is_some() && keeper.next_care.get(&request.kind()).is_some_and(|&next| now < next) {
            return Err(REUSE_DELAY);
        }
        let amount = u32::try_from(reference.params[0]).unwrap_or(0);
        if care.is_some() {
            // The pet itself does not change. `Active` does after the commit.
        } else if is_pet_food(reference) {
            if amount == 0 {
                return Err(INVALID_ITEM);
            }
            pet.feed(amount).ok_or(NOT_HUNGRY)?;
        } else {
            let max = pet.model.hp.max(1);
            // Zombies take harm from it, as players do.
            let percent = reference.params[1].clamp(0, 100) as u32;
            let gain = amount.saturating_add((u64::from(max) * u64::from(percent) / 100) as u32);
            if gain == 0 || pet.hp >= max {
                return Err(INVALID_ITEM);
            }
            pet.hp = active.body.healed(pet.hp, gain).min(max);
        }
        bag.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
        let (slot, remaining, type_id) =
            (request.slot, bag.get_item_at(slot).map_or(0, Item::stack_size), request.type_id);
        let effect = match care {
            Some(care) => Effect::Care { slot, remaining, type_id, care },
            None => Effect::Feed { slot, remaining, type_id },
        };
        return Ok(Use::Store { bag: bag.take_final_slots(), pet, effect });
    }
    if !request.extra.is_empty() {
        return Err(INVALID_ITEM);
    }
    let kind = check_scroll(owner, &item, summoned)?;
    if let Some(pet) = keeper.of_scroll(&item).map_err(|()| INVALID_ITEM)? {
        if pet.is_dead() {
            return Err(PET_IS_DEAD);
        }
        if let Some(fellow) = &pet.fellow {
            fellow.may_return(owner.level.current_level())?;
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
        Kind::Transport | Kind::Attack | Kind::Fellow => i64::MAX,
    };
    // This also replaces a stray number. The new pet starts empty.
    let id = keeper.fresh_id();
    let mut pet = Pet::new(id, reference.common.ref_id, kind, model, expires_at);
    super::fellow::gear::outfit(&mut pet, reference);
    if pet.bag.size() == 0 && kind != Kind::Attack {
        return Err(INVALID_ITEM);
    }
    bag.put_item_at(slot, Item { variance: Some(id), ..item }).map_err(|_| INVALID_ITEM)?;
    let effect = Effect::Summon { slot: request.slot, type_id: request.type_id };
    Ok(Use::Store { bag: bag.take_final_slots(), pet, effect })
}

// Local rule: a Thief can bring a saved load back to the village buyer.
// This exception does not change the town's protection against attacks.
pub(super) fn town_blocks_transport(side: JobType, region: silkroad_definitions::Region) -> bool {
    side == JobType::Thief && is_town(region) && crate::world::monster_data::town_name(region) != Some("Town_Thief")
}

#[test]
fn only_thief_village_allows_thieves_to_summon_in_town() {
    assert!(is_town(24758u16.into()));
    assert!(!town_blocks_transport(JobType::Thief, 24758u16.into()));
    assert!(town_blocks_transport(JobType::Thief, 26265u16.into()));
    assert!(!town_blocks_transport(JobType::Hunter, 26265u16.into()));
    assert!(!town_blocks_transport(JobType::Thief, 26009u16.into()));
}

/// Only a hunter or thief in the outfit leads a transport.
/// The level of a transport scroll is a job level (requirement type 6).
fn may_lead(owner: &OwnerItem, reference: &RefItemData) -> Result<(), u16> {
    let side = owner.side().ok_or(TRANSPORT_NOT_USABLE)?;
    if town_blocks_transport(side, owner.position.location().region()) {
        return Err(TRANSPORT_NOT_USABLE);
    }
    let level = owner.career.as_deref().map_or(0, Career::level);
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

/// A dressed Hunter carrying goods is the trader in 1.696. Award other
/// active Hunters within 50 metres in town, regardless of monster EXP settings.
fn escorts_for_sale(
    owners: &Query<Owner>, parties: Option<&crate::game::party::Parties>, seller: Entity, units: u16,
) -> Result<Vec<Escort>, Error> {
    let mut shares = Vec::new();
    let Some(members) = parties.and_then(|p| p.members(seller)) else { return Ok(shares) };
    let Ok(trader) = owners.get(seller) else { return Ok(shares) };
    if !is_town(trader.position.location().region()) || side_of(trader.inventory) != Some(JobType::Hunter) {
        return Ok(shares);
    }
    for &entity in members {
        let Ok(peer) = owners.get(entity) else { continue };
        let Some(career) = peer.career else { continue };
        if peer.player.user.id == trader.player.user.id
            || shares.iter().any(|e: &Escort| e.account == peer.player.user.id)
            || peer.recovering || peer.health.is_dead() || peer.player.character.state != SpawningState::Finished
            || !is_town(peer.position.location().region())
            || peer.position.gap_to(trader.position) >= crate::game::target::MAX_TARGET_DISTANCE
            || side_of(peer.inventory) != Some(JobType::Hunter) || career.alias().is_none()
        { continue; }
        if let Some(gain) = for_goods(career, units, peer.level.current_level(), false) {
            if peer.inventory.busy() { return Err(Error::Busy); }
            shares.push(Escort { entity, account: peer.player.user.id, character: peer.player.character.id, gain });
        }
    }
    Ok(shares)
}

pub(super) fn bag_operations(
    parties: Option<Res<crate::game::party::Parties>>,
    mut requests: MessageReader<PlayerInputEvent<InventoryOperation>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    settings: Res<GameConfig>,
    mut store: Store,
) {
    for event in requests.read() {
        let mut operation = event.input.data;
        // The 1.696 shop can leave the transport ID at zero for 7034/13.
        // Resolve it before validation so B034/13 names the actual animal.
        if let Operation::BuyCargo { pet, .. } = &mut operation {
            if *pet == 0 {
                if let Some((id, _)) = companions.usable_transport(event.player) {
                    *pet = companions.shown_pet(event.player, id).unwrap_or(0);
                }
            }
        }
        let Some(uid) = operation.companion() else { continue };
        // `fellow::gear` answers these.
        if matches!(operation, Operation::EquipFellow { .. } | Operation::UnequipFellow { .. }) {
            continue;
        }
        let shares = match operation {
            Operation::SellCargo { amount, .. } if settings.systems.job_progress =>
                escorts_for_sale(&owners, parties.as_deref(), event.player, amount),
            _ => Ok(vec![]),
        };
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let pet = companions.shown_to_owner(event.player, uid);
        let pet = pet.filter(|&id| id != summons::CALLED || matches!(operation, Operation::BuyCargo { .. } | Operation::SellCargo { .. }))
            .and_then(|id| owner.keeper.as_ref()?.get(id).cloned());
        let result = if !owner.may_change(exchanges.busy(event.player)) {
            Err(Error::Busy)
        } else if let Operation::BuyCargo { npc_unique_id, .. } | Operation::SellCargo { npc_unique_id, .. } = operation {
            let place = companions.position(event.player, uid);
            pet.zip(place).ok_or(Error::NoTransport).and_then(|(pet, place)| {
                if owner.keeper.as_ref().is_some_and(|keeper| keeper.target_trade) {
                    return Err(Error::Busy);
                }
                let side = owner.side().ok_or(Error::NoTransport)?;
                let context = (owner.health, owner.shop.0, owner.shop.1);
                let shop = merchant::shop_id(&lookup, &npcs, owner.position, npc_unique_id, context)
                    .ok_or(Error::InvalidTarget)?;
                if !owner.career.as_ref().is_some_and(|career| !career.target_trade && career.shop_enabled(shop)) {
                    return Err(Error::NoTradeGoodsDealer);
                }
                if apart(&place, owner.position) > TRADE_RANGE {
                    return Err(Error::TransportTooFar);
                }
                let before = owner.gold.amount();
                // Local choice: with robbery on, thieves have a buyer of their own.
                let shop = crate::game::jobs::merchants::catalog(shop, Some(side), settings.systems.job_robbery);
                let fence = settings.systems.job_robbery && shop == BUYER_OF_STOLEN_GOODS;
                if settings.systems.job_robbery && fence != (side == JobType::Thief) {
                    return Err(Error::NoTradeGoodsDealer);
                }
                let sold = match operation {
                    Operation::SellCargo { slot, amount, .. } => pet.bag.get(slot).map(|item| (item.reference.common.ref_id, amount)),
                    _ => None,
                };
                let Deal { pet, gold, reply } = if fence {
                    cargo::sell(pet, before, operation, shop)?
                } else {
                    cargo::plan(owner.player.character.id, pet, before, operation, shop, |tab, slot| {
                        let offer = WorldData::get_npc_shop_item(shop, tab, slot)?;
                        Some((offer, WorldData::items().find_id(offer.item_id)?))
                    })?
                };
                let eligible = sold.filter(|(goods, _)| settings.systems.job_progress && !cargo::sold_here(shop, *goods));
                let gain = eligible.zip(owner.career.as_deref())
                    .and_then(|((_, units), career)| for_goods(career, units, owner.level.current_level(), fence));
                let escorts = if eligible.is_some() && side == JobType::Hunter { shares? } else { vec![] };
                Ok((vec![], pet, Effect::Trade { payment: Payment { before, after: gold }, gain, escorts, reply }))
            })
        } else {
            pet.ok_or(Error::InvalidTarget).and_then(|pet| plan_operation(&owner.inventory, *owner.position, pet, operation))
        };
        match result {
            Ok((bag, pet, effect)) => {
                let next = store.pending.0.len();
                store.submit(event.player, &mut owner, bag, pet, effect);
                if let Some(Change { effect: Effect::Trade { escorts, .. }, .. }) = store.pending.0.get(next) {
                    for escort in escorts {
                        if let Ok(mut peer) = owners.get_mut(escort.entity) {
                            peer.inventory.quest_pending = true;
                        }
                    }
                }
            },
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
    if pet.kind == Kind::Fellow {
        return Err(Error::InvalidTarget);
    }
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
            let mut spawn = SpawnDrop::new(item, &position, None);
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

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn town_sale_rewards_only_present_hunter_escorts_once() {
    use super::tests::Game;
    use crate::game::jobs::{dress_for_test, load_tables};
    use crate::game::party::Parties;
    use bevy::ecs::system::RunSystemOnce;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
        .unwrap();
    load_tables(&media).unwrap();
    let mut game = Game::bare();
    let (trader, _a) = game.join(1, &[]);
    let (escort, _b) = game.join(2, &[]);
    let (far, _c) = game.join(3, &[]);
    let (thief, _d) = game.join(4, &[]);
    let (idle, _e) = game.join(5, &[]);
    let (outsider, _f) = game.join(6, &[]);
    let world = game.app.world_mut();
    let party = Parties::for_test(&[trader, escort, far, thief, idle], 0);
    for e in [trader, escort, far, thief, idle, outsider] {
        let x = if e == far { 1600. } else { 500. };
        let town = silkroad_game_base::LocalPosition(25000.into(), cgmath::Vector3::new(x, 0., 500.)).to_global();
        world
            .entity_mut(e)
            .insert(Position::new(town, silkroad_game_base::Heading(0.)));
        if e != idle {
            dress_for_test(world, e, if e == thief { 2 } else { 7 });
        }
    }
    world
        .run_system_once(move |owners: Query<Owner>| {
            let shares = escorts_for_sale(&owners, Some(&party), trader, 10).unwrap();
            assert_eq!(shares.len(), 1);
            assert_eq!(shares[0].entity, escort);
            assert_eq!(shares[0].gain.after, (2, 101));
            assert!(escorts_for_sale(&owners, None, trader, 10).unwrap().is_empty());
            assert!(escorts_for_sale(&owners, Some(&party), thief, 10).unwrap().is_empty());
        })
        .unwrap();
}
