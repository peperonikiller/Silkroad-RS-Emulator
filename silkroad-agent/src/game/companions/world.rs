//! The pet in the world. It has no entity of its own: the owner's session
//! drives it, and every player who sees the owner sees the pet.
use super::pet::{may_be_carried, Kind, Pet, PetKeeper};
use super::*;
use crate::agent::component::Agent;
use crate::agent::system::{may_pick_up, receive_pickup, PARTY_PICKUP_RANGE_SQUARED};
use crate::comp::drop::Drop;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::ext::{DbPool, EntityIdPool};
use crate::game::exchange::Exchanges;
use crate::game::jobs::Dress;
use crate::game::party::Parties;
use crate::game::recovery::Recovery;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use bevy::ecs::query::QueryData;
use cgmath::{InnerSpace, Vector2};
use silkroad_data::DataEntry;
use silkroad_game_base::{GlobalPosition, Heading, ItemTypeData, SpawningState};
use silkroad_protocol::inventory::{
    InventoryItemData, InventoryOperationResponseData as Reply, InventoryOperationResult, ItemInfo, ItemPickupData,
    PetScrollState, RentInfo,
};
use silkroad_protocol::mounts::{CompanionResponse, COMPANION_PICKUP};
use silkroad_protocol::movement::{
    EntityMovementState, MovementDestination, MovementSource, MovementType, PlayerMovementResponse,
};
use silkroad_protocol::spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData};
use silkroad_protocol::world::{ActionState, AliveState, BodyState, EntityState, InteractOptions, JobType};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// The client looks for drops within 500 units of the pet (0075D060).
const PICKUP_RANGE: f32 = 500.0;
/// Local choices for how a pet walks.
const REACH: f32 = 15.0;
const FOLLOW_FROM: f32 = 50.0;
const FOLLOW_TO: f32 = 20.0;
const RETARGET: f32 = 30.0;
const LOST: f32 = 700.0;
/// Local choice: a drop that cannot be reached in this time is given up.
const PICKUP_TIME: Duration = Duration::from_secs(10);

// B0C5 failures for operation 8. 0075C310 stops the client on any reason that
// it does not list, so only these may be sent.
const NOT_POSSIBLE: u16 = 1;
const GONE: u16 = 3;
const LOCKED_BY_OTHERS: u16 = 0x1812;
const TRY_LATER: u16 = 0x1813;
const CANNOT_BE_PICKED: u16 = 0x1839;
const PET_BAG_FULL: u16 = 0x18b4;

struct Job {
    drop: Entity,
    uid: u32,
    until: Duration,
}

struct Active {
    pet: u64,
    kind: Kind,
    /// The outfit of the owner. Clients read the owner only at the first sight.
    side: Option<JobType>,
    owner: GameEntity,
    object: GameEntity,
    position: Position,
    destination: Option<GlobalPosition>,
    speed: Agent,
    hp: u32,
    job: Option<Job>,
    viewers: HashSet<Entity>,
    /// The owner's client still has a window for this ID from before a reload.
    stale: Option<u32>,
    /// Not shown anywhere. Coming back needs a fresh ID.
    hidden: bool,
    /// Play the summon effect for everybody who sees the first spawn.
    fresh: bool,
    ending: bool,
    lost: bool,
    /// Summoned after its time ran out, only to hand over its bag.
    farewell: bool,
}

#[derive(Resource, Default)]
pub(crate) struct Companions(HashMap<(Entity, Kind), Active>);

impl Companions {
    pub(super) fn active(&self, owner: Entity, kind: Kind) -> Option<u64> {
        self.0.get(&(owner, kind)).map(|active| active.pet)
    }

    fn known(&self, owner: Entity) -> impl Iterator<Item = &Active> {
        let known = move |active: &&Active| !active.ending && active.viewers.contains(&owner);
        [Kind::Pickup, Kind::Transport].into_iter().filter_map(move |kind| self.0.get(&(owner, kind))).filter(known)
    }

    /// The pet behind a world ID that the owner's client can talk about.
    pub(super) fn shown_to_owner(&self, owner: Entity, uid: u32) -> Option<u64> {
        self.known(owner).find(|active| active.object.unique_id == uid).map(|active| active.pet)
    }

    /// The world ID of a pet, if the owner's client knows it.
    pub(super) fn shown_pet(&self, owner: Entity, pet: u64) -> Option<u32> {
        self.known(owner).find(|active| active.pet == pet).map(|active| active.object.unique_id)
    }

    pub(super) fn position(&self, owner: Entity, uid: u32) -> Option<GlobalPosition> {
        self.known(owner).find(|active| active.object.unique_id == uid).map(|active| active.position.position())
    }

    pub(super) fn summon(
        &mut self,
        owner: Entity,
        entity: GameEntity,
        position: Position,
        pet: &Pet,
        ids: &mut EntityIdPool,
    ) -> bool {
        if self.0.contains_key(&(owner, pet.kind)) {
            return false;
        }
        let Some(unique_id) = ids.request_id() else { return false };
        let active = Active {
            pet: pet.id,
            kind: pet.kind,
            side: None,
            owner: entity,
            object: GameEntity { unique_id, ref_id: pet.model.ref_id() },
            position,
            destination: None,
            speed: Agent::from_character_data(pet.model),
            hp: pet.model.hp.max(1),
            job: None,
            viewers: HashSet::new(),
            stale: None,
            hidden: false,
            fresh: true,
            ending: false,
            lost: false,
            farewell: pet.expired(),
        };
        self.0.insert((owner, pet.kind), active);
        true
    }

    pub(super) fn dismiss(&mut self, owner: Entity, uid: u32) {
        for kind in [Kind::Pickup, Kind::Transport] {
            if let Some(active) = self.0.get_mut(&(owner, kind)).filter(|active| active.object.unique_id == uid) {
                active.ending = true;
            }
        }
    }
}

impl Active {
    /// Set a new destination. Returns the message for everybody who sees it.
    fn head_to(&mut self, target: GlobalPosition) -> PlayerMovementResponse {
        self.destination = Some(target);
        let (from, to) = (self.position.position().to_local(), target.to_local());
        PlayerMovementResponse::new(
            self.object.unique_id,
            MovementDestination::location(
                to.0.id(),
                to.1.x.round().clamp(0.0, 1920.0) as u16,
                to.1.y.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16,
                to.1.z.round().clamp(0.0, 1920.0) as u16,
            ),
            Some(MovementSource::new(
                from.0.id(),
                (from.1.x * 10.).round().clamp(0.0, 19200.0) as u16,
                from.1.y,
                (from.1.z * 10.).round().clamp(0.0, 19200.0) as u16,
            )),
        )
    }

    fn step(&mut self, seconds: f32) {
        let Some(target) = self.destination else { return };
        let way = target.0 - self.position.position().0;
        let reach = self.speed.running_speed * seconds;
        let heading = Heading::from(Vector2::new(way.x, way.z));
        if way.magnitude2() <= reach * reach {
            self.position.step(target, self.position.rotation());
            self.destination = None;
        } else {
            self.position.step(GlobalPosition(self.position.position().0 + way.normalize_to(reach)), heading);
        }
    }

    /// Where to walk to stay with the owner, if that changed enough.
    fn follow(&self, owner: &Position) -> Option<GlobalPosition> {
        let goal = self.destination.unwrap_or(self.position.position());
        let limit = if self.destination.is_some() { RETARGET + FOLLOW_TO } else { FOLLOW_FROM };
        if flat(goal, owner.position()) <= limit {
            return None;
        }
        let back = self.position.position().0 - owner.position().0;
        Some(GlobalPosition(owner.position().0 + back.normalize_to(FOLLOW_TO)))
    }
}

pub(super) fn flat(a: GlobalPosition, b: GlobalPosition) -> f32 {
    Vector2::new(a.0.x - b.0.x, a.0.z - b.0.z).magnitude()
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Collector {
    client: &'static Client,
    entity: &'static GameEntity,
    player: &'static Player,
    health: &'static Health,
    position: &'static Position,
    inventory: &'static mut PlayerInventory,
    gold: &'static mut GoldPouch,
    keeper: Option<&'static mut PetKeeper>,
}

pub(super) fn advance(
    mut requests: MessageReader<PlayerInputEvent<CompanionRequest>>,
    mut companions: ResMut<Companions>,
    mut players: Query<Collector, Without<Recovery>>,
    viewers: Query<&Client, Without<Recovery>>,
    mut drops: Query<(&mut Drop, &Position)>,
    lookup: Res<EntityLookup>,
    (mut parties, exchanges): (ResMut<Parties>, Res<Exchanges>),
    (mut writes, mut vitals): (ResMut<ProgressionWrites>, ResMut<VitalWrites>),
    (tasks, pool): (Res<TaskCreator>, Res<DbPool>),
    time: Res<Time>,
    mut commands: Commands,
) {
    for event in requests.read() {
        let Some(uid) = event.input.pickup() else { continue };
        let Ok(owner) = players.get(event.player) else { continue };
        let vehicle = event.input.vehicle;
        let refuse = |reason| owner.client.send(pickup_failure(vehicle, uid, reason));
        // The client's own lookup fails for ID zero, whatever the reason.
        if uid == 0 {
            continue;
        }
        let shown = companions.shown_to_owner(event.player, vehicle);
        let pet = companions.0.get_mut(&(event.player, Kind::Pickup));
        let Some(active) = pet.filter(|active| Some(active.pet) == shown) else {
            refuse(NOT_POSSIBLE);
            continue;
        };
        if owner.health.is_dead() || active.farewell {
            refuse(NOT_POSSIBLE);
            continue;
        }
        if active.job.is_some() {
            refuse(TRY_LATER);
            continue;
        }
        let Some(target) = lookup.get_entity_for_id(uid) else {
            refuse(GONE);
            continue;
        };
        let near = drops.get(target).is_ok_and(|(_, position)| {
            flat(position.position(), active.position.position()) <= PICKUP_RANGE
                && flat(position.position(), owner.position.position()) <= PICKUP_RANGE
        });
        if !near {
            refuse(GONE);
            continue;
        }
        active.job = Some(Job { drop: target, uid, until: time.elapsed() + PICKUP_TIME });
    }

    for (&(entity, _), active) in &mut companions.0 {
        if active.ending || active.hidden {
            continue;
        }
        let Ok(owner) = players.get(entity) else { continue };
        let Some(keeper) = owner.keeper else { continue };
        let expired = keeper.get(active.pet).is_none_or(Pet::expired);
        // An extension makes it a normal pet again.
        active.farewell &= expired;
        if expired && !active.farewell && !keeper.locked {
            active.ending = true;
            continue;
        }
        let owner_position = *owner.position;
        if flat(active.position.position(), owner_position.position()) > LOST {
            active.lost = true;
        }
        active.step(time.delta_secs());

        let mut target = None;
        if let Some(job) = active.job.take() {
            let place = drops.get(job.drop).ok().map(|(_, position)| position.position());
            let result = match place {
                None => Some(Err(GONE)),
                Some(_) if owner.health.is_dead() || time.elapsed() >= job.until => Some(Err(NOT_POSSIBLE)),
                Some(place) if flat(place, active.position.position()) <= REACH => Some(if exchanges.busy(entity) {
                    Err(TRY_LATER)
                } else { collect(
                    entity,
                    active,
                    &job,
                    &mut players,
                    &mut drops,
                    &mut parties,
                    (&mut writes, &mut vitals, &tasks, &pool),
                    &mut commands,
                ) }),
                Some(place) => {
                    if active.destination.is_none_or(|goal| flat(goal, place) > 1.0) {
                        target = Some(place);
                    }
                    None
                },
            };
            match (result, viewers.get(entity)) {
                (None, _) => active.job = Some(job),
                (Some(result), Ok(client)) => client.send(match result {
                    Ok(()) => CompanionResponse::Success {
                        operation: COMPANION_PICKUP,
                        vehicle: active.object.unique_id,
                        item: Some(job.uid),
                    },
                    Err(reason) => pickup_failure(active.object.unique_id, job.uid, reason),
                }),
                (Some(_), Err(_)) => {},
            }
        } else {
            target = active.follow(&owner_position);
        }
        if let Some(target) = target {
            let message = active.head_to(target);
            for client in active.viewers.iter().filter_map(|&viewer| viewers.get(viewer).ok()) {
                client.send(message.clone());
            }
        }
    }
}

fn pickup_failure(vehicle: u32, item: u32, reason: u16) -> CompanionResponse {
    CompanionResponse::Failure { operation: COMPANION_PICKUP, reason, vehicle, item: Some(item) }
}

type Saves<'a> = (&'a mut ProgressionWrites, &'a mut VitalWrites, &'a TaskCreator, &'a DbPool);

/// The same rules as a pickup by hand (`agent::system::pickup`), except that
/// items for the owner go into the pet bag.
fn collect(
    entity: Entity,
    active: &Active,
    job: &Job,
    players: &mut Query<Collector, Without<Recovery>>,
    drops: &mut Query<(&mut Drop, &Position)>,
    parties: &mut Parties,
    (writes, vitals, tasks, pool): Saves,
    commands: &mut Commands,
) -> Result<(), u16> {
    let (mut drop, place) = drops.get_mut(job.drop).map_err(|_| GONE)?;
    if drop.claimed {
        return Err(GONE);
    }
    let mut owner = players.get_mut(entity).map_err(|_| NOT_POSSIBLE)?;
    let locked = owner.keeper.as_ref().is_none_or(|keeper| keeper.locked);
    if owner.inventory.busy() || locked {
        return Err(TRY_LATER);
    }
    // Quest drops need the quest dialogue of a pickup by hand.
    if drop.quest_id.is_some() {
        return Err(CANNOT_BE_PICKED);
    }
    if !may_pick_up(&drop, entity, owner.entity, owner.player.character.id, parties) {
        return Err(LOCKED_BY_OTHERS);
    }
    may_be_carried(&drop.item).map_err(|_| CANNOT_BE_PICKED)?;
    let pet = active.object.unique_id;
    if let ItemTypeData::Gold { amount } = drop.item.type_data {
        let after = owner.gold.amount().saturating_add(u64::from(amount));
        let (account, character) = (owner.player.user.id, owner.player.character.id);
        if !writes.ground_gold(vitals, tasks, pool, account, character, &mut owner.gold, after) {
            return Err(CANNOT_BE_PICKED);
        }
        owner.client.send(InventoryOperationResult::Success(Reply::PetPickupForOwner {
            pet,
            received: ItemPickupData::gold(amount),
        }));
    } else {
        let item = drop.item;
        let mut receive = |owner: &mut CollectorItem| {
            let Some(record) = owner.keeper.as_deref_mut().and_then(|keeper| keeper.get_mut(active.pet)) else {
                return false;
            };
            let Some(stacks) = record.bag.add(item) else { return false };
            store::save(writes, tasks, pool, owner.player, record);
            for (slot, stack) in stacks {
                let content = crate::game::chest::build_item_content_data(&stack);
                let item = ItemInfo { rent: RentInfo::Empty, content };
                owner.client.send(InventoryOperationResult::Success(Reply::PetPickup { pet, slot, item }));
            }
            true
        };
        if let Some(party) = drop.shared_party.filter(|&party| parties.active_loot_party(party)) {
            if parties.loot_party(entity) != Some(party) {
                return Err(CANNOT_BE_PICKED);
            }
            let received = parties.assign_shared_item(party, |member| {
                let Ok(mut member_row) = players.get_mut(member) else { return false };
                if member_row.player.character.state != SpawningState::Finished
                    || member_row.health.is_dead()
                    || member_row.inventory.busy()
                    || place.distance_to(member_row.position) > PARTY_PICKUP_RANGE_SQUARED
                {
                    return false;
                }
                if member == entity {
                    receive(&mut member_row)
                } else {
                    receive_pickup(member_row.client, &mut member_row.inventory, item)
                }
            });
            if !received {
                return Err(PET_BAG_FULL);
            }
        } else if !receive(&mut owner) {
            return Err(PET_BAG_FULL);
        }
    }
    drop.claimed = true;
    commands.entity(job.drop).despawn();
    Ok(())
}

type OwnerView<'a> = (
    &'a Position, &'a GameEntity, &'a Player, &'a PlayerInventory, Option<&'a mut PetKeeper>, Has<Recovery>, Dress,
);

/// Show, hide and remove pets. Loading players see nothing: the client builds
/// its world first, and the pet follows once loading is finished.
pub(super) fn replicate(
    mut companions: ResMut<Companions>,
    mut ids: ResMut<EntityIdPool>,
    mut owners: Query<OwnerView>,
    clients: Viewers,
) {
    companions.0.retain(|&(entity, kind), active| {
        let owner = owners.get_mut(entity).ok().filter(|(_, object, ..)| **object == active.owner);
        let Some((position, _, player, inventory, mut keeper, recovering, dress)) = owner else {
            active.hide(&clients);
            let _ = ids.return_id(active.object.unique_id);
            return false;
        };
        let scroll = inventory
            .items()
            .find(|(_, item)| pet_id(item) == Some(active.pet))
            .map(|(slot, _)| u8::from(slot));
        let transport = kind == Kind::Transport;
        // Nobody leads a transport without the outfit.
        active.ending |= transport && dress.side().is_none();
        if let Some(keeper) = keeper.as_deref_mut().filter(|_| transport) {
            keeper.leading = !active.ending && scroll.is_some();
        }
        let pet = keeper.as_deref().and_then(|keeper| keeper.get(active.pet));
        let (Some(pet), Some(scroll)) = (pet, scroll) else {
            active.hide_from_owner(entity, &clients);
            active.hide(&clients);
            let _ = ids.return_id(active.object.unique_id);
            return false;
        };
        if active.ending {
            if let Some(client) = active.hide_from_owner(entity, &clients) {
                client.send(PetScrollUpdate::new(scroll, &PetScrollState::Dismissed(pet.record())));
            }
            active.hide(&clients);
            let _ = ids.return_id(active.object.unique_id);
            return false;
        }
        if recovering || player.character.state != SpawningState::Finished {
            if active.viewers.remove(&entity) {
                active.stale = Some(active.object.unique_id);
            }
            active.hide(&clients);
            return true;
        }
        if active.side != dress.side() {
            active.side = dress.side();
            active.lost |= !active.viewers.is_empty();
        }
        if active.lost {
            active.hide_from_owner(entity, &clients);
            active.hide(&clients);
        }
        if active.hidden {
            // Ask for the new ID first. The old one could come straight back.
            let Some(unique_id) = ids.request_id() else { return true };
            let _ = ids.return_id(active.object.unique_id);
            active.object.unique_id = unique_id;
            active.position = *position;
            (active.hidden, active.lost) = (false, false);
        }
        let reference = EntityReference(entity, active.owner);
        let mut visible = HashSet::new();
        for (viewer, client, view, viewing) in &clients {
            let sees = viewing.character.state == SpawningState::Finished
                && (viewer == entity || view.entities_in_radius.contains(&reference));
            if sees {
                visible.insert(viewer);
                if !active.viewers.contains(&viewer) {
                    if viewer == entity {
                        active.open_window(client, pet, player, scroll);
                    }
                    client.send(active.spawn(pet, dress.alias().unwrap_or(&player.character.name)));
                }
            } else if active.viewers.contains(&viewer) {
                client.send(EntityDespawn::new(active.object.unique_id));
            }
        }
        if visible.contains(&entity) {
            active.fresh = false;
        }
        active.viewers = visible;
        true
    });
}

type Viewers<'w, 's> =
    Query<'w, 's, (Entity, &'static Client, &'static Visibility, &'static Player), Without<Recovery>>;

impl Active {
    fn hide(&mut self, clients: &Viewers) {
        for viewer in self.viewers.drain() {
            if let Ok((_, client, ..)) = clients.get(viewer) {
                client.send(EntityDespawn::new(self.object.unique_id));
            }
        }
        self.job = None;
        self.destination = None;
        self.hidden = true;
    }

    /// Close the pet window, then remove the model.
    fn hide_from_owner<'c>(&mut self, owner: Entity, clients: &'c Viewers) -> Option<&'c Client> {
        if !self.viewers.remove(&owner) {
            return None;
        }
        let (_, client, ..) = clients.get(owner).ok()?;
        let companion = self.object.unique_id;
        client.send(CompanionUpdate { companion, change: CompanionChange::Removed });
        client.send(EntityDespawn::new(companion));
        Some(client)
    }

    fn open_window(&mut self, client: &Client, pet: &Pet, owner: &Player, scroll_slot: u8) {
        if let Some(companion) = self.stale.take() {
            client.send(CompanionUpdate { companion, change: CompanionChange::Removed });
        }
        client.send(PetScrollUpdate::new(scroll_slot, &PetScrollState::Summoned(pet.record())));
        let items = pet.bag.items().map(|(slot, item)| {
            let mut content = crate::game::chest::build_item_content_data(item);
            if let Some(name) = &mut content.trade_owner {
                name.clone_from(&owner.character.name);
            }
            InventoryItemData::new(slot, RentInfo::Empty, content)
        });
        let named = pet.kind == Kind::Pickup;
        client.send(CompanionInfo {
            companion: self.object.unique_id,
            reference: self.object.ref_id,
            hp: self.hp,
            max_hp: self.hp,
            growth: None,
            settings: named.then_some(pet.settings),
            name: named.then(|| pet.name.clone()),
            inventory_size: pet.bag.size(),
            items: Some(PetBagItems { items: items.collect() }),
            unused: Some(0),
            scroll_slot: named.then_some(scroll_slot),
        });
    }

    fn spawn(&self, pet: &Pet, owner_name: &str) -> EntitySpawn {
        let movement = match self.destination {
            Some(target) => {
                let local = target.to_local();
                EntityMovementState::moving(
                    MovementType::Running,
                    local.0.id(),
                    local.1.x.round().clamp(0.0, 1920.0) as u16,
                    local.1.y.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16,
                    local.1.z.round().clamp(0.0, 1920.0) as u16,
                )
            },
            None => self.position.as_standing(),
        };
        let entity_state = EntityState {
            alive: AliveState::Alive,
            unknown1: 0,
            action_state: ActionState::None,
            body_state: BodyState::None,
            unknown2: 0,
            walk_speed: self.speed.walking_speed,
            run_speed: self.speed.running_speed,
            berserk_speed: self.speed.berserk_speed,
            active_buffs: vec![],
        };
        let GameEntity { ref_id, unique_id } = self.object;
        let position = self.position.as_protocol();
        let interaction_options = InteractOptions::None;
        let owner_name = owner_name.to_owned();
        let owner_job = self.side.map_or(0, |side| side as u8);
        let owner = self.owner.unique_id;
        let spawn_event = u8::from(self.fresh);
        EntitySpawn::new(match self.kind {
            Kind::Pickup => EntityTypeSpawnData::AbilityPet {
                ref_id, unique_id, position, movement, entity_state, interaction_options,
                name: pet.name.clone(), owner_name, owner_job, owner, spawn_event,
            },
            Kind::Transport => EntityTypeSpawnData::Transport {
                ref_id, unique_id, position, movement, entity_state, interaction_options,
                owner_name, owner_job, state: 0, owner, spawn_event,
            },
        })
    }
}
