//! The pet in the world. It has no entity of its own: the owner's session
//! drives it, and every player who sees the owner sees the pet.
use super::combat::Fight;
use super::health::Body;
use super::pet::{may_be_carried, Kind, Pet, PetKeeper};
use super::raid::Raid;
use super::way::{Searches, Step, Way};
use super::*;
use crate::agent::component::Agent;
use crate::agent::spacing::Space;
use crate::agent::system::{allows_bag_pickup, may_pick_up, receive_pickup};
use crate::comp::drop::Drop;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::ext::{DbPool, EntityIdPool};
use crate::game::exchange::Exchanges;
use crate::game::party::Parties;
use crate::game::recovery::Recovery;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use bevy::ecs::query::QueryData;
use cgmath::{InnerSpace, Vector2};
use silkroad_data::DataEntry;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, ItemTypeData, SpawningState};
use silkroad_protocol::inventory::{
    InventoryOperationResponseData as Reply, InventoryOperationResult, ItemInfo, ItemPickupData,
};
use silkroad_protocol::mounts::{CompanionResponse, COMPANION_PICKUP};
use silkroad_protocol::movement::PlayerMovementResponse;
use silkroad_protocol::world::JobType;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// The client looks for drops within 500 units of the pet (0075D060).
const PICKUP_RANGE: f32 = 500.0;
/// Local choices for how a pet walks.
const REACH: f32 = 15.0;
pub(super) const FOLLOW_FROM: f32 = 50.0;
const FOLLOW_TO: f32 = 20.0;
const RETARGET: f32 = 30.0;
pub(super) const LOST: f32 = 700.0;
/// Ten world units per metre. Keep the combat and XP checks independent.
const FOLLOW_RECALL: f32 = 700.0;
const COMBAT_RECALL: f32 = 1000.0;
/// Local choice: a drop that cannot be reached in this time is given up.
const PICKUP_TIME: Duration = Duration::from_secs(10);

// B0C5 failures for operation 8. 0075C310 stops the client on any reason that
// it does not list, so only these may be sent.
const NOT_POSSIBLE: u16 = 1;
const GONE: u16 = 3;
const LOCKED_BY_OTHERS: u16 = 0x1812;
const TRY_LATER: u16 = 0x1813;
const CANNOT_BE_PICKED: u16 = 0x1839;
const PLAYER_BAG_FULL: u16 = 0x1807;
const PET_BAG_FULL: u16 = 0x18b4;

pub(super) struct Job {
    drop: Entity,
    uid: u32,
    until: Duration,
}

pub(super) struct Active {
    pub pet: u64,
    pub kind: Kind,
    /// The outfit of the owner. Clients read the owner only at the first sight.
    pub side: Option<JobType>,
    /// Includes cargo being picked up until the store settles.
    pub owner: GameEntity,
    pub object: GameEntity,
    pub position: Position,
    /// Start of this tick's walk. Validate a detour as one client-visible step.
    pub before_step: Option<Position>,
    /// Outdoor tile where the current client model was created.
    pub spawn_region: silkroad_definitions::Region,
    blocked_until: Duration,
    pub destination: Option<GlobalPosition>,
    pub way: Way,
    pub speed: Agent,
    pub job: Option<Job>,
    pub viewers: HashSet<Entity>,
    /// The owner's client still has a window for this ID from before a reload.
    pub stale: Option<u32>,
    /// Not shown anywhere. Coming back needs a fresh ID.
    pub hidden: bool,
    /// Play the summon effect for everybody who sees the first spawn.
    pub fresh: bool,
    pub remembered: bool,
    pub ending: bool,
    pub lost: bool,
    /// Summoned after its time ran out, only to hand over its bag.
    pub farewell: bool,
    pub fight: Fight,
    pub body: Body,
    pub raid: Raid,
    pub fellow: super::fellow::Live,
}

#[derive(Resource, Default)]
pub(crate) struct Companions(pub(super) HashMap<(Entity, Kind), Active>, pub(super) Searches);

impl Companions {
    /// Mounted riders bypass the leash, but still obey town boundaries.
    pub(crate) fn town_blocked(&self, owner: Entity, from: &Position, next: GlobalLocation) -> bool {
        self.0.get(&(owner, Kind::Transport)).is_some_and(|cart| {
            !cart.ending && !cart.wrecked() && cart.blocks_town(from.location(), next)
        })
    }

    /// Clip a step to the 100 m circle around the actual cart. An owner already
    /// outside (e.g. after displacement) can always move closer. Ignore elevation.
    pub(crate) fn tether_limit(&self, owner: Entity, from: &Position, next: GlobalLocation) -> Option<GlobalLocation> {
        const RADIUS: f32 = 1000.0; // ten world units per metre
        let cart = self.0.get(&(owner, Kind::Transport))?;
        // A Thief can leave the cart outside and continue on foot.
        // The actual owner/cart separation is checked in advance().
        if cart.side == Some(JobType::Thief) && super::commands::town_blocks_transport(JobType::Thief, next.region()) {
            return None;
        }
        if cart.hidden || cart.ending || cart.farewell || cart.wrecked()
            || cart.position.copy_number() != from.copy_number()
        {
            return None;
        }
        let here = from.location();
        let center = cart.position.location().0;
        let offset = here.0 - center;
        let start_sq = offset.magnitude2();
        let end_sq = (next.0 - center).magnitude2();
        if end_sq <= RADIUS * RADIUS || end_sq < start_sq {
            return None;
        }
        let step = next.0 - here.0;
        let len_sq = step.magnitude2();
        if start_sq >= RADIUS * RADIUS || len_sq < f32::EPSILON {
            return Some(here);
        }
        // Intersect the path, keeping the original direction even for diagonal clicks.
        let dot = offset.dot(step);
        let t = ((dot * dot + len_sq * (RADIUS * RADIUS - start_sq)).sqrt() - dot) / len_sq;
        Some(here + step * t.clamp(0.0, 1.0))
    }

    pub(crate) fn has_transport(&self, owner: Entity) -> bool {
        self.0.contains_key(&(owner, Kind::Transport))
    }

    /// A target shipment requires the owner's actual visible transport.
    pub(crate) fn bugle_near(&self, owner: Entity, manager: &Position) -> bool {
        self.0.get(&(owner, Kind::Transport)).is_some_and(|cart| {
            cart.pet == super::summons::CALLED && matches!(cart.object.ref_id, 35752..=35754)
                && !cart.hidden && !cart.ending && !cart.wrecked() && cart.viewers.contains(&owner)
                && apart(&cart.position, manager) <= super::cargo::TRADE_RANGE
        })
    }

    /// A pet or transport of this player is in the world.
    pub(crate) fn accompany(&self, owner: Entity) -> bool {
        Kind::ALL.into_iter().any(|kind| self.0.contains_key(&(owner, kind)))
    }

    pub(super) fn active(&self, owner: Entity, kind: Kind) -> Option<u64> {
        self.0.get(&(owner, kind)).map(|active| active.pet)
    }

    fn known(&self, owner: Entity) -> impl Iterator<Item = &Active> {
        let known = move |active: &&Active| !active.ending && active.viewers.contains(&owner);
        Kind::ALL.into_iter().filter_map(move |kind| self.0.get(&(owner, kind))).filter(known)
    }

    /// The pet behind a world ID that the owner's client can talk about.
    pub(super) fn shown_to_owner(&self, owner: Entity, uid: u32) -> Option<u64> {
        let mut known = self.known(owner).filter(|active| !active.wrecked());
        known.find(|active| active.object.unique_id == uid).map(|active| active.pet)
    }

    /// A riding link borrows the existing transport. Its bag, health, visibility
    /// and world ID remain the responsibility of the companion system.
    #[cfg(feature = "riding-horses")]
    pub(crate) fn rideable(
        &self, owner: Entity, uid: u32, boarding: Option<&Position>,
    ) -> Option<(GameEntity, GameEntity, Agent, u32, &HashSet<Entity>)> {
        let cart = self.shown_active(owner, uid)?;
        if cart.kind == Kind::Fellow {
            return cart.saddled(boarding);
        }
        if cart.kind != Kind::Transport || cart.wrecked() || cart.farewell || cart.hidden
            || cart.side.is_none() || cart.speed.running_speed <= 0.0
            || boarding.is_some_and(|pos| !(apart(&cart.position, pos) <= FOLLOW_FROM) || cart.body.rooted()
                || cart.side.is_some_and(|side| super::commands::town_blocks_transport(side,pos.location().region())
                    || super::commands::town_blocks_transport(side,cart.position.location().region())))
        {
            return None;
        }
        Some((cart.owner, cart.object, cart.speed, cart.raid.hp, &cart.viewers))
    }

    pub(crate) fn is_fellow(&self, owner: Entity, uid: u32) -> bool {
        self.0.get(&(owner, Kind::Fellow)).is_some_and(|active| active.object.unique_id == uid)
    }

    /// The transport that a player leads, if it can still carry something.
    pub(super) fn usable_transport(&self, owner: Entity) -> Option<(u64, Position)> {
        self.known(owner)
            .find(|active| active.kind == Kind::Transport && !active.hidden && !active.farewell && !active.wrecked())
            .map(|active| (active.pet, active.position))
    }

    #[cfg(feature = "riding-horses")]
    pub(crate) fn boarding_blocked(&self, owner: Entity, uid: u32, now: std::time::Duration) -> bool {
        self.shown_active(owner, uid).and_then(|cart| cart.raid.pinned).is_some_and(|until| now < until)
    }

    /// Hit a short time ago, so it cannot be sent away.
    pub(super) fn pinned(&self, owner: Entity, uid: u32) -> bool {
        self.known(owner).any(|active| active.object.unique_id == uid && active.raid.pinned.is_some())
    }

    pub(super) fn end(&mut self, owner: Entity, pet: u64) {
        for kind in Kind::ALL {
            if let Some(active) = self.0.get_mut(&(owner, kind)).filter(|active| active.pet == pet) {
                active.ending = true;
            }
        }
    }

    pub(super) fn shown_active(&self, owner: Entity, uid: u32) -> Option<&Active> {
        self.known(owner).find(|active| active.object.unique_id == uid)
    }

    /// The world ID of a pet, if the owner's client knows it.
    pub(super) fn shown_pet(&self, owner: Entity, pet: u64) -> Option<u32> {
        self.known(owner).find(|active| active.pet == pet).map(|active| active.object.unique_id)
    }

    /// Whether the owner sees this pet, or will again after loading.
    pub(super) fn returns(&self, owner: Entity, pet: u64) -> bool {
        self.shown_pet(owner, pet).is_some()
            || Kind::ALL.iter().filter_map(|&kind| self.0.get(&(owner, kind))).any(|active| {
                active.pet == pet && !active.ending && !active.wrecked()
            })
    }

    pub(super) fn get_mut(&mut self, owner: Entity, kind: Kind) -> Option<&mut Active> {
        self.0.get_mut(&(owner, kind))
    }

    pub(super) fn of_kind(&mut self, kind: Kind) -> impl Iterator<Item = (&(Entity, Kind), &mut Active)> {
        self.with_searches(kind).0
    }

    /// The same together with the path searches that are left in this frame.
    pub(super) fn with_searches(
        &mut self, kind: Kind,
    ) -> (impl Iterator<Item = (&(Entity, Kind), &mut Active)>, &mut Searches) {
        (self.0.iter_mut().filter(move |((_, active), _)| *active == kind), &mut self.1)
    }

    /// Pets with states and health of their own.
    pub(super) fn fighters(&mut self) -> impl Iterator<Item = (&(Entity, Kind), &mut Active)> {
        self.0.iter_mut().filter(|((_, active), _)| active.fights())
    }

    /// The pet that fights for this player. There is only one at a time.
    pub(super) fn fighter(&mut self, owner: Entity) -> Option<&mut Active> {
        let kind = if self.0.contains_key(&(owner, Kind::Fellow)) { Kind::Fellow } else { Kind::Attack };
        self.get_mut(owner, kind)
    }

    pub(super) fn position(&self, owner: Entity, uid: u32) -> Option<Position> {
        self.known(owner).find(|active| active.object.unique_id == uid).map(|active| active.position)
    }

    pub(super) fn summon(
        &mut self,
        owner: Entity,
        entity: GameEntity,
        position: Position,
        pet: &Pet,
        ids: &mut EntityIdPool,
    ) -> bool {
        if pet.hp == 0 || self.0.contains_key(&(owner, pet.kind)) {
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
            before_step: None,
            spawn_region: position.location().region(),
            blocked_until: Duration::ZERO,
            destination: None,
            way: Way::default(),
            speed: pet.transport.speed(Agent::from_character_data(pet.model)),
            job: None,
            viewers: HashSet::new(),
            stale: None,
            hidden: false,
            fresh: true,
            remembered: false,
            ending: false,
            lost: false,
            farewell: pet.expired(),
            fight: Fight::default(),
            body: Body::default(),
            // Local choice: a transport starts healthy each time it is called.
            raid: Raid::new(pet),
            fellow: super::fellow::Live::new(pet),
        };
        self.0.insert((owner, pet.kind), active);
        true
    }

    pub(super) fn dismiss(&mut self, owner: Entity, uid: u32) {
        for kind in Kind::ALL {
            if let Some(active) = self.0.get_mut(&(owner, kind)).filter(|active| active.object.unique_id == uid) {
                active.ending = true;
            }
        }
    }
}

impl Active {
    pub(super) fn blocks_town(&self, from: GlobalLocation, to: GlobalLocation) -> bool {
        if self.kind != Kind::Transport || self.side != Some(JobType::Thief) || from.region() == to.region() {
            return false;
        }
        let blocked = |point: GlobalLocation| super::commands::town_blocks_transport(JobType::Thief, point.region());
        if blocked(to) {
            return true;
        }
        // A follow leg can cut across the corner of a town with both endpoints
        // outside. Inspect each outdoor region traversed by this segment.
        if from.region().is_dungeon() || to.region().is_dungeon() {
            return false;
        }
        let delta = to.0 - from.0;
        let mut cuts = vec![0.0, 1.0];
        for (start, end) in [(from.0.x, to.0.x), (from.0.y, to.0.y)] {
            let lo = (start.min(end) / 1920.0).floor() as i32;
            let hi = (start.max(end) / 1920.0).floor() as i32;
            for edge in lo + 1..=hi {
                cuts.push((edge as f32 * 1920.0 - start) / (end - start));
            }
        }
        cuts.sort_unstable_by(f32::total_cmp);
        cuts.windows(2).any(|pair| {
            let point = from + delta * ((pair[0] + pair[1]) * 0.5);
            pair[0] < pair[1] && point.region() != from.region() && blocked(point)
        })
    }

    /// A transport without health. It stays until its goods are stored as lost.
    pub(super) fn wrecked(&self) -> bool {
        self.kind == Kind::Transport && self.raid.hp == 0
    }

    /// Transports have their health only while they are in the world.
    pub(super) fn health(&self, pet: &Pet) -> u32 {
        if self.kind == Kind::Transport { self.raid.hp } else { pet.hp }
    }

    /// Set a new destination. Returns the message for everybody who sees it.
    pub(super) fn head_to(&mut self, target: GlobalPosition) -> PlayerMovementResponse {
        self.destination = Some(target);
        let (from, to) = (self.position.position().to_local(), target.to_local());
        PlayerMovementResponse::new(
            self.object.unique_id,
            crate::comp::pos::destination(to),
            Some(crate::comp::pos::source(from)),
        )
    }

    fn step(&mut self, seconds: f32, nav: Option<&crate::ext::Navmesh>) {
        let Some(target) = self.destination else { return };
        if let Some(nav) = nav.filter(|_| self.in_dungeon()) {
            return self.step_in_dungeon(target, seconds, nav);
        }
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
        let target = beside(owner.position(), self.position.position(), FOLLOW_TO);
        if !self.blocks_town(self.position.location(), target.to_location()) {return Some(target);}
        // Approach the first boundary without crossing the region, even on
        // diagonal walks. Do not repeatedly start a zero length leg.
        let start = self.position.position();
        let (mut lo,mut hi)=(0.,1.);
        for _ in 0..16 {
            let mid=(lo+hi)*0.5;
            let step=GlobalPosition(start.0+(target.0-start.0)*mid);
            if self.blocks_town(start.to_location(),step.to_location()) {hi=mid;}else{lo=mid;}
        }
        let edge=GlobalPosition(start.0+(target.0-start.0)*lo);
        (flat(start,edge)>1.).then_some(edge)
    }
}

/// A place at this distance from `goal` on the side of `from`.
pub(super) fn beside(goal: GlobalPosition, from: GlobalPosition, distance: f32) -> GlobalPosition {
    let back = from.0 - goal.0;
    // Both can be the same place, and that has no side.
    if back.magnitude2() < 1.0 { goal } else { GlobalPosition(goal.0 + back.normalize_to(distance)) }
}

/// The distance on the ground, infinite between copies of a map.
pub(super) fn apart(a: &Position, b: &Position) -> f32 {
    a.distance_to(b).sqrt()
}

pub(super) fn flat(a: GlobalPosition, b: GlobalPosition) -> f32 {
    Vector2::new(a.0.x - b.0.x, a.0.z - b.0.z).magnitude()
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(super) struct Collector {
    claims: Option<&'static crate::game::events::claims::Claims>,
    hunt: Option<&'static crate::game::macro_settings::hunt::Run>,
    pub(super) client: &'static Client,
    pub(super) entity: &'static GameEntity,
    pub(super) player: &'static Player,
    pub(super) health: &'static Health,
    pub(super) position: &'static Position,
    pub(super) inventory: &'static mut PlayerInventory,
    pub(super) gold: &'static mut GoldPouch,
    pub(super) keeper: Option<&'static mut PetKeeper>,
}

pub(super) fn advance(
    season: Option<Res<crate::game::events::seasonal::Seasonal>>,
    mut requests: MessageReader<PlayerInputEvent<CompanionRequest>>,
    nav: Option<Res<crate::ext::Navmesh>>,
    mut spots: Local<Space>,
    mut companions: ResMut<Companions>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
    mut players: Query<Collector, Without<Recovery>>,
    viewers: Query<&Client, Without<Recovery>>,
    mut drops: Query<(&mut Drop, &Position, Has<crate::game::drop::MonsterGold>, Has<crate::game::drop::Released>)>,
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
        let near = drops.get(target).is_ok_and(|(drop, position, ..)| {
            owner.hunt.is_none_or(|h|h.pet_allows(drop,position,owner.position)) &&
            apart(position, &active.position) <= PICKUP_RANGE
                && apart(position, owner.position) <= PICKUP_RANGE
        });
        if !near {
            refuse(GONE);
            continue;
        }
        active.job = Some(Job { drop: target, uid, until: time.elapsed() + PICKUP_TIME });
    }

    let Companions(active, searches) = &mut *companions;
    searches.deal(active.values_mut());
    spots.clear();
    if !active.is_empty() {
        for player in players.iter() {
            spots.reserve(u64::MAX, player.position, player.position.position());
        }
        for pet in active.values().filter(|p| !p.ending && !p.hidden && !p.wrecked()) {
            let id = u64::from(pet.object.unique_id);
            spots.reserve(id, &pet.position, pet.position.position());
            if let Some(end) = pet.destination {
                spots.reserve(id, &pet.position, end);
            }
        }
    }
    for (&(entity, _), active) in active {
        if active.ending || active.hidden || active.wrecked() {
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
        if active.kind == Kind::Transport {
            if active.side == Some(JobType::Thief)
                && super::commands::town_blocks_transport(JobType::Thief,owner_position.location().region())
                && flat(active.position.position(),owner_position.position())>1000. {
                // Reuse the normal wreck path. Physical cargo is only published
                // after storage commits. Never move the drop to the town.
                if active.pet==super::summons::CALLED && matches!(active.object.ref_id,35752..=35754) {
                    commands.entity(entity).try_insert(crate::game::jobs::sack::Wreck(active.position));
                }
                active.raid.hp=0;
                active.destination=None;
                continue;
            }
            if active.destination.is_some_and(|goal| active.blocks_town(active.position.location(), goal.to_location())) {
                let stop = active.head_to(active.position.position());
                active.destination = None;
                for client in active.viewers.iter().filter_map(|&viewer| viewers.get(viewer).ok()) {
                    client.send(stop.clone());
                }
            }
        }
        // Movement while linked is already simulated once by the rider.
        #[cfg(feature = "riding-horses")]
        {
            active.fellow.ridden = rides.as_ref().is_some_and(|r| r.has_vehicle(entity, active.object.unique_id));
        }
        #[cfg(feature = "riding-horses")]
        if matches!(active.kind, Kind::Transport | Kind::Fellow) && rides.as_ref().is_some_and(|r| r.has_vehicle(entity, active.object.unique_id)) {
            if !active.blocks_town(active.position.location(),owner_position.location()) {
                active.position = owner_position;
            }
            active.destination = None;
            continue;
        }
        // Check both ends of a step. A returning pet may already be at the limit,
        // and a pet chasing an old target can cross it during this tick.
        let beyond_limit = |pet: &Active| {
            let leash = if pet.fight.prey.is_some() { COMBAT_RECALL } else { FOLLOW_RECALL };
            pet.kind != Kind::Transport && pet.position.distance_to(&owner_position) >= leash * leash
        };
        if !beyond_limit(active) {
            active.before_step = active.destination.map(|_| active.position);
            active.step(time.delta_secs(), nav.as_deref());
        }
        // Global 1.696 can retain a follower's old navigation cell after a
        // blocked path. Once that tile unloads, a B021 source correction
        // dereferences the missing mesh. Renew the model before sending
        // another follow command beyond the adjacent outdoor tiles.
        let here = owner_position.location().region();
        let origin = active.spawn_region;
        let refresh = matches!(active.kind, Kind::Pickup | Kind::Attack | Kind::Fellow)
            && !origin.is_dungeon() && !here.is_dungeon()
            && (here.x().abs_diff(origin.x()) > 1 || here.y().abs_diff(origin.y()) > 1)
            && active.job.is_none() && active.fight.prey.is_none()
            && !active.body.rooted() && !active.viewers.is_empty();
        if beyond_limit(active) || refresh {
            // Replication retires the old ID and spawns at the owner for all viewers.
            active.lost = true;
            active.fight.prey = None;
            active.fight.engaged = None;
            continue;
        }

        let mut target = None;
        if let Some(job) = active.job.take() {
            let place = drops.get(job.drop).ok().filter(|(_, position, ..)| apart(position, &active.position).is_finite())
                .map(|(_, position, ..)| position.position());
            let result = match place {
                None => Some(Err(GONE)),
                Some(_) if owner.health.is_dead() || time.elapsed() >= job.until => Some(Err(NOT_POSSIBLE)),
                Some(place) if flat(place, active.position.position()) <= REACH
                    && nav.as_deref().is_none_or(|nav| !nav.separated(&active.position, &active.position.beside(place, active.position.rotation()))) => Some(if exchanges.busy(entity) {
                    Err(TRY_LATER)
                } else { collect(
                    entity,
                    active,
                    &job,
                    season.as_deref(),
                    &mut players,
                    &mut drops,
                    &mut parties,
                    (&mut writes, &mut vitals, &tasks, &pool),
                    &mut commands,
                ) }),
                // The next leg around the walls. Without a way the drop is given up.
                Some(place) if active.in_dungeon() && nav.is_some() => {
                    match active.approach(nav.as_deref().unwrap(), place, 0.0, 1.0, time.elapsed(), searches) {
                        Step::Go(message) => {
                            tell(active, &viewers, &message);
                            None
                        },
                        Step::Stay => None,
                        Step::NoWay => Some(Err(NOT_POSSIBLE)),
                    }
                },
                Some(place) => {
                    if active.destination.is_none_or(|goal| flat(goal, place) > 1.0) {
                        target = Some(place);
                    }
                    None
                },
            };
            match (result, viewers.get(entity)) {
                (None, _) => active.job = Some(job),
                (Some(Ok(Collection::QuestPending)), _) => {}
                (Some(result), Ok(client)) => client.send(match result {
                    Ok(_) => CompanionResponse::Success {
                        operation: COMPANION_PICKUP,
                        vehicle: active.object.unique_id,
                        item: Some(job.uid),
                    },
                    Err(reason) => pickup_failure(active.object.unique_id, job.uid, reason),
                }),
                (Some(_), Err(_)) => {},
            }
        } else if active.fight.prey.is_none() && !active.body.rooted() {
            if let Some(nav) = nav.as_deref().filter(|_| active.in_dungeon()) {
                let Some(owner) = active.follow_in_dungeon(nav, &owner_position) else { continue };
                match active.approach(nav, owner, FOLLOW_TO, RETARGET, time.elapsed(), searches) {
                    Step::Go(message) => tell(active, &viewers, &message),
                    // Like the leash: it leaves its place and appears beside the owner.
                    Step::NoWay => active.lost |= active.way.is_hopeless(time.elapsed()),
                    Step::Stay => {},
                }
                continue;
            }
            target = active.follow(&owner_position);
            if let (Some(end), Some(nav)) = (target, nav.as_deref()) {
                let id = u64::from(active.object.unique_id);
                if !spots.free(id, &active.position, end) {
                    target = spots.nearby(id, &active.position, end, 2, nav,
                        |p| !active.blocks_town(active.position.location(), p));
                }
                if let Some(end) = target {
                    spots.reserve(id, &active.position, end);
                }
            }
        }
        if let Some(mut target) = target {
            // A straight line through a wall leaves the client model behind
            // while the server thinks it is beside the owner. Keep the last
            // reachable leg and retry until the way opens or the leash trips.
            if active.kind != Kind::Transport && !active.in_dungeon() {
                if let Some(nav) = nav.as_deref() {
                    if time.elapsed() < active.blocked_until {
                        continue;
                    }
                    let Some(y) = nav.raider_walk(active.position.position(), target.to_location(), |_| true) else {
                        active.blocked_until = time.elapsed() + Duration::from_millis(250);
                        continue;
                    };
                    target = target.to_location().with_y(y);
                }
            }
            let message = active.head_to(target);
            tell(active, &viewers, &message);
        }
    }
}

fn tell(active: &Active, viewers: &Query<&Client, Without<Recovery>>, message: &PlayerMovementResponse) {
    for client in active.viewers.iter().filter_map(|&viewer| viewers.get(viewer).ok()) {
        client.send(message.clone());
    }
}

fn pickup_failure(vehicle: u32, item: u32, reason: u16) -> CompanionResponse {
    CompanionResponse::Failure { operation: COMPANION_PICKUP, reason, vehicle, item: Some(item) }
}

type Saves<'a> = (&'a mut ProgressionWrites, &'a mut VitalWrites, &'a TaskCreator, &'a DbPool);

enum Collection {
    Done,
    QuestPending,
}

/// Quest and event counters read the player's bag. Ordinary items go to the pet.
fn collect(
    entity: Entity,
    active: &Active,
    job: &Job,
    season: Option<&crate::game::events::seasonal::Seasonal>,
    players: &mut Query<Collector, Without<Recovery>>,
    drops: &mut Query<(&mut Drop, &Position, Has<crate::game::drop::MonsterGold>, Has<crate::game::drop::Released>)>,
    parties: &mut Parties,
    (writes, vitals, tasks, pool): Saves,
    commands: &mut Commands,
) -> Result<Collection, u16> {
    let (mut drop, at, monster_gold, released) = drops.get_mut(job.drop).map_err(|_| GONE)?;
    if drop.claimed {
        return Err(GONE);
    }
    let mut owner = players.get_mut(entity).map_err(|_| NOT_POSSIBLE)?;
    if owner.hunt.is_some_and(|h|!h.pet_allows(&drop,at,owner.position)){return Err(CANNOT_BE_PICKED)}
    let locked = owner.keeper.as_ref().is_none_or(|keeper| keeper.locked);
    if owner.inventory.busy() || locked {
        return Err(TRY_LATER);
    }
    if !may_pick_up(&drop, entity, owner.entity, owner.player.character.id, parties) {
        return Err(LOCKED_BY_OTHERS);
    }
    let pet = active.object.unique_id;
    if drop.quest_id.is_some() {
        if !drop.owned_by(owner.entity, owner.player.character.id) || drop.shared_party.is_some() {
            return Err(LOCKED_BY_OTHERS);
        }
        // The journal validates the objective and confirms the order after commit.
        commands.write_message(crate::game::quest::QuestPickup {
            player: entity, drop: job.drop, pet: Some((pet, job.uid)),
        });
        return Ok(Collection::QuestPending);
    }
    let shared = drop.shared_party.filter(|&party| parties.active_loot_party(party));
    if is_trade_goods(drop.item.reference) || !allows_bag_pickup(&drop.item, season, owner.claims) {
        return Err(CANNOT_BE_PICKED);
    }
    // Party loot has no individual owner. A restriction on pet storage must
    // not prevent delivery to the player whose turn it is.
    let collectible = crate::game::events::seasonal::collectible(&drop.item)
        || crate::game::events::is_carnival_rubber(&drop.item)
        || crate::game::treasure_boxes::is_key(&drop.item);
    let player_bag = collectible || may_be_carried(&drop.item).is_err();
    if player_bag && shared.is_none() {
        if !collectible {
            return Err(CANNOT_BE_PICKED);
        }
        if !drop.owned_by(owner.entity, owner.player.character.id) || drop.shared_party.is_some() {
            return Err(LOCKED_BY_OTHERS);
        }
    }
    if let ItemTypeData::Gold { amount } = drop.item.type_data {
        let (origin, locked) = (*owner.position, vitals.held(owner.player.character.id));
        let mut mates = parties.gold_mates(entity, &drop);
        mates.retain(|&mate| !locked && players.get(mate).is_ok_and(|row| {
            row.player.character.state == SpawningState::Finished
                && !row.health.is_dead()
                && !row.inventory.busy()
                && !vitals.held(row.player.character.id)
                && crate::game::party::in_range(&origin, row.position)
        }));
        let part = crate::game::party::gold_part(amount, mates.len() + 1);
        let mut left = amount;
        let mut paid = Vec::new();
        for mate in mates {
            let Ok(mut row) = players.get_mut(mate) else { continue };
            let after = row.gold.amount().saturating_add(u64::from(part));
            let (account, character) = (row.player.user.id, row.player.character.id);
            if writes.ground_gold(vitals, tasks, pool, account, character, &mut row.gold, after, monster_gold) {
                left -= part;
                paid.push((mate, part));
            }
        }
        let mut owner = players.get_mut(entity).map_err(|_| NOT_POSSIBLE)?;
        let after = owner.gold.amount().saturating_add(u64::from(left));
        let (account, character) = (owner.player.user.id, owner.player.character.id);
        if !writes.ground_gold(vitals, tasks, pool, account, character, &mut owner.gold, after, monster_gold) {
            return Err(CANNOT_BE_PICKED);
        }
        owner.client.send(InventoryOperationResult::Success(Reply::PetPickupForOwner {
            pet,
            received: ItemPickupData::gold(left),
        }));
        if !paid.is_empty() {
            paid.push((entity, left));
        }
        for (member, amount) in paid {
            let part = Item { type_data: ItemTypeData::Gold { amount }, ..drop.item };
            parties.tell_loot(member, &part, |member| {
                let row = players.get(member).ok()?;
                (row.player.character.state == SpawningState::Finished).then_some((row.client, row.entity.unique_id))
            });
        }
    } else {
        let item = drop.item;
        let full = if player_bag { PLAYER_BAG_FULL } else { PET_BAG_FULL };
        let mut receive = |owner: &mut CollectorItem| {
            if player_bag {
                return receive_pickup(owner.client, &mut owner.inventory, item);
            }
            let Some(record) = owner.keeper.as_deref_mut().and_then(|keeper| keeper.get_mut(active.pet)) else {
                return false;
            };
            let Some(stacks) = record.bag.add(item) else { return false };
            crate::chat::web::picked(owner.client,&item);
            store::save(writes, tasks, pool, owner.player, record);
            for (slot, stack) in stacks {
                let content = crate::game::chest::build_item_content_data(&stack);
                let item = ItemInfo { rent: crate::game::devil::rent(&stack), content };
                owner.client.send(InventoryOperationResult::Success(Reply::PetPickup { pet, slot, item }));
            }
            true
        };
        let mut finder = entity;
        if let Some(party) = shared {
            if parties.loot_party(entity) != Some(party) {
                return Err(CANNOT_BE_PICKED);
            }
            let origin = *owner.position;
            let recipient = parties.assign_shared_item(party, |member| {
                let Ok(mut member_row) = players.get_mut(member) else { return false };
                if member_row.player.character.state != SpawningState::Finished
                    || member_row.health.is_dead()
                    || member_row.inventory.busy()
                    || !crate::game::party::in_range(&origin, member_row.position)
                {
                    return false;
                }
                if player_bag && !allows_bag_pickup(&item, season, member_row.claims) {
                    return false;
                }
                if member == entity {
                    receive(&mut member_row)
                } else {
                    receive_pickup(member_row.client, &mut member_row.inventory, item)
                }
            });
            let Some(recipient) = recipient else { return Err(full) };
            finder = recipient;
            parties.tell_loot(recipient, &item, |member| {
                let row = players.get(member).ok()?;
                (row.player.character.state == SpawningState::Finished).then_some((row.client, row.entity.unique_id))
            });
        } else if !receive(&mut owner) {
            return Err(full);
        }
        let news = players.get(finder).ok()
            .and_then(|row| crate::game::announcements::found(&drop, released, &row.player.character.name, at));
        if let Some(news) = news {
            commands.write_message(news);
        }
    }
    drop.claimed = true;
    commands.entity(job.drop).despawn();
    Ok(Collection::Done)
}
