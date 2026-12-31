//! Short-lived, single-seat riding vehicles. The rider is the sole authority
//! for position. No second pathfinder or persisted companion inventory.
use super::recovery::Recovery;
use super::companions::Companions;
use crate::{
    agent::{component::Agent, AgentSet},
    comp::{
        net::Client, player::Player, pos::Position, status::ActiveStatusEffects, visibility::Visibility,
        EntityReference, GameEntity, Health,
    },
    ext::EntityIdPool,
    input::PlayerInputEvent,
    sync::SynchronizationStage,
};
use bevy::prelude::*;
use silkroad_data::{characterdata::RefCharacterData, itemdata::RefItemData, DataEntry, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, ItemTypeData, MainInventorySlot};
use silkroad_protocol::{
    companions::{CompanionChange, CompanionUpdate, PetReleaseRequest, PetReleaseResponse},
    mounts::*,
    movement::{MovementTarget, PlayerMovementRequest, Rotation, StopMovement},
    spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData},
    world::{ActionState, AliveState, BodyState, EntityState, InteractOptions},
};
use std::collections::{HashMap, HashSet};

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Rides>()
        .init_resource::<super::logout::Combats>()
        .add_message::<PlayerInputEvent<RideRequest>>()
        .add_message::<PlayerInputEvent<PetReleaseRequest>>()
        .add_message::<PlayerInputEvent<CompanionRequest>>()
        .add_message::<PlayerInputEvent<Rotation>>()
        .add_systems(PreUpdate, commands.before(AgentSet::Input))
        .add_systems(
            PostUpdate,
            unlink_transports.before(super::visibility::player_visibility_update)
                .before(super::companions::replicate_companions),
        )
        .add_systems(
            PostUpdate,
            replicate
                .after(super::visibility::player_visibility_update)
                .after(super::companions::replicate_companions)
                .before(SynchronizationStage::Distribution),
        );
}

const INVALID: u16 = 0x1803;
const LEVEL: u16 = 0x1810;
/// "The selected item is unusable." (00CDE6F9). `INVALID` has no text.
const UNUSABLE: u16 = 0x183e;

/// B0CB category 14, 00CD7F85: UIIT_MSG_CMSERR_CANT_RIDE_ON_IT.
const CANNOT_RIDE_IT: u16 = 0xE408;

const SCROLL: TypeId = TypeId(3, 3, 3, 2);
const RIDDEN: TypeId = TypeId(1, 2, 3, 1);

/// The mule and the camels. The text data has them and no shop sells them, but
/// Data.pk2 holds no `res/cos/c_donkey.bsr` or `c_camel1.bsr` to `c_camel3.bsr`.
/// Nobody could see them, and what the client does without the file is unknown.
const NOT_IN_CLIENT: [&str; 4] = ["COS_C_DONKEY", "COS_C_CAMEL1", "COS_C_CAMEL2", "COS_C_CAMEL3"];

/// The levels in column 121 of every scroll whose animal grows with its rider.
const STAGES: [u8; 10] = [5, 10, 20, 30, 45, 60, 75, 90, 105, 120];

#[derive(Clone, Copy)]
struct Horse {
    object: GameEntity,
    hp: u32,
    speeds: Agent,
}

#[derive(Clone, Copy, PartialEq)]
enum Steed {
    Horse,
    /// With goods for a job.
    Transport,
    /// A fellow pet with a saddle.
    Fellow,
    /// A catapult or a battering ram. See `fortress::siege`.
    Engine,
}

impl Steed {
    /// It belongs to the companions and already has a spawn, window and world
    /// ID. Never allocate, despawn or recycle it through the horse subsystem.
    fn borrowed(self) -> bool {
        matches!(self, Self::Transport | Self::Fellow)
    }
}

struct Ride {
    steed: Steed,
    rider: GameEntity,
    horse: Horse,
    ending: bool,
    viewers: HashSet<Entity>,
}

#[derive(Resource, Default)]
pub(crate) struct Rides(HashMap<Entity, Ride>);

/// The animal that a scroll calls. Some scrolls of the same item type call an
/// animal for trade, which has another vehicle type. See `companions`.
fn resolve<'a>(item: &RefItemData, level: u8, models: &'a DataMap<RefCharacterData>) -> Option<&'a RefCharacterData> {
    if !item.common.service || item.common.type_id != SCROLL {
        return None;
    }
    // Column 119. Other kinds of scrolls name a trade animal or a monster there.
    let code = item.linked_skill.as_deref().filter(|code| code.starts_with("COS_C_"))?;
    if NOT_IN_CLIENT.contains(&code) {
        return None;
    }
    // Some name only the kind, and column 121 lists the levels of its animals.
    // That the rider gets the highest one within reach is inferred.
    let model = models.find_code(code).or_else(|| {
        STAGES.iter().rev().filter(|&&stage| stage <= level).find_map(|stage| models.find_code(&format!("{code}_{stage}")))
    })?;
    (model.common.service && model.hp > 0 && model.run_speed > 0 && model.common.type_id == RIDDEN).then_some(model)
}

impl Rides {
    #[cfg(test)]
    pub(crate) fn mount_for_test(&mut self, owner: Entity, speed: f32) {
        let object = GameEntity { unique_id: 900, ref_id: 900 };
        let horse = Horse { object, hp: 1, speeds: Agent::new(speed, speed, speed) };
        self.0.insert(owner, Ride { rider: object, horse, ending: false, viewers: HashSet::new(), steed: Steed::Horse });
    }

    #[cfg(test)]
    pub(crate) fn mount_transport_for_test(&mut self, owner: Entity) {
        self.mount_for_test(owner, 50.0);
        self.0.get_mut(&owner).unwrap().steed = Steed::Transport;
    }

    #[cfg(test)]
    pub(crate) fn mount_rider_for_test(&mut self, owner: Entity, rider: GameEntity) {
        let horse = Horse { object: rider, hp: 1, speeds: Agent::default() };
        self.0.insert(owner, Ride { rider, horse, ending: false, viewers: HashSet::default(), steed: Steed::Horse });
    }

    /// Puts a player on a siege vehicle, which behaves like a horse for everybody.
    pub(crate) fn board_engine(&mut self, owner: Entity, rider: GameEntity, object: GameEntity, hp: u32, speeds: Agent) {
        let horse = Horse { object, hp, speeds };
        self.0.insert(owner, Ride { steed: Steed::Engine, rider, horse, ending: false, viewers: HashSet::new() });
    }

    /// The siege vehicle under this player.
    pub(crate) fn engine(&self, owner: Entity) -> Option<GameEntity> {
        self.0.get(&owner).filter(|ride| ride.steed == Steed::Engine && !ride.ending).map(|ride| ride.horse.object)
    }

    pub(crate) fn drivers(&self) -> Vec<Entity> {
        self.0.keys().copied().filter(|&owner| self.engine(owner).is_some()).collect()
    }

    pub(crate) fn abandon_engine(&mut self, owner: Entity) {
        if let Some(ride) = self.0.get_mut(&owner).filter(|ride| ride.steed == Steed::Engine) {
            ride.ending = true;
        }
    }

    /// The existing unlink system tells rider and observers before the walking leg.
    pub(crate) fn leave_at_gate(&mut self, owner: Entity) {
        if let Some(ride)=self.0.get_mut(&owner).filter(|r|r.steed==Steed::Transport) {
            ride.ending = true;
        }
    }

    pub(crate) fn on_transport(&self, owner: Entity) -> bool {
        self.0.get(&owner).is_some_and(|ride| ride.steed == Steed::Transport && !ride.ending)
    }

    pub(crate) fn mounted(&self, owner: Entity) -> bool {
        self.0.contains_key(&owner)
    }

    pub(crate) fn actor(&self, owner: Entity, rider: GameEntity) -> GameEntity {
        self.0.get(&owner).filter(|ride| !ride.ending).map_or(rider, |ride| ride.horse.object)
    }

    /// Also true while the horse is leaving.
    pub(crate) fn has_vehicle(&self, owner: Entity, vehicle: u32) -> bool {
        self.0.get(&owner).is_some_and(|ride| ride.horse.object.unique_id == vehicle)
    }

    pub(crate) fn speed(&self, owner: Entity) -> Option<f32> {
        self.0.get(&owner).filter(|ride| !ride.ending).map(|ride| ride.horse.speeds.running_speed)
    }

    // Reserve a world ID before taking the item. No fallible work after
    // consumption. Duplicate requests in this same tick see the reservation.
    pub(crate) fn summon(
        &mut self,
        owner: Entity,
        rider: GameEntity,
        bag: &mut Inventory,
        slot: MainInventorySlot,
        level: u8,
        vehicles: &DataMap<RefCharacterData>,
        ids: &mut EntityIdPool,
    ) -> Result<u16, u16> {
        if self.mounted(owner) || !matches!(slot, MainInventorySlot::Bag(_)) {
            return Err(INVALID);
        }
        let item = bag.get_item_at(slot).ok_or(INVALID)?;
        if !matches!(item.type_data, ItemTypeData::Consumable { amount: 1.. }) {
            return Err(INVALID);
        }
        if item.reference.required_level.is_some_and(|min| level < min.get()) {
            return Err(LEVEL);
        }
        let model = resolve(item.reference, level, vehicles).ok_or(UNUSABLE)?;
        let uid = ids.request_id().ok_or(INVALID)?;
        let horse = Horse {
            object: GameEntity {
                unique_id: uid,
                ref_id: model.ref_id(),
            },
            hp: model.hp,
            speeds: Agent::from_character_data(model),
        };
        if bag.take_from_slot(slot, 1).is_err() {
            let _ = ids.return_id(uid);
            return Err(INVALID);
        }
        self.0.insert(
            owner,
            Ride {
                steed: Steed::Horse,
                rider,
                horse,
                viewers: HashSet::new(),
                ending: false,
            },
        );
        Ok(bag.get_item_at(slot).map_or(0, |item| item.stack_size()))
    }

    fn controlled(&mut self, owner: Entity, vehicle: u32) -> Option<&mut Ride> {
        self.0
            .get_mut(&owner)
            .filter(|ride| !ride.ending && ride.horse.object.unique_id == vehicle)
    }
}

pub(crate) fn halt(player: Entity, pos: &Position) -> PlayerInputEvent<PlayerMovementRequest> {
    PlayerInputEvent::new(player, PlayerMovementRequest { kind: MovementTarget::direction(0, pos.rotation().into()) })
}

fn commands(
    mut rides: ResMut<Rides>,
    players: Query<(&Client, &Position, &Health, &ActiveStatusEffects), Without<Recovery>>,
    companions: Option<Res<Companions>>,
    combats: Res<super::logout::Combats>,
    time: Res<Time>,
    mut requests: MessageReader<PlayerInputEvent<RideRequest>>,
    mut releases: MessageReader<PlayerInputEvent<PetReleaseRequest>>,
    mut moves: MessageReader<PlayerInputEvent<CompanionRequest>>,
    mut motion: MessageWriter<PlayerInputEvent<PlayerMovementRequest>>,
    idle: Query<(), With<crate::agent::state::Idle>>,
    mut turns: MessageWriter<PlayerInputEvent<Rotation>>,
) {
    for request in requests.read() {
        let Ok((client, pos, hp, status)) = players.get(request.player) else {
            continue;
        };
        // A monster does not ride, as nobody on a mount turns into one.
        let able = !hp.is_dead() && !status.is_movement_blocked() && !super::disguise::is_monster(status);
        if request.input.mounted && !rides.mounted(request.player) && able {
            if let Some((rider, object, speeds, hp, _)) = companions.as_deref()
                .and_then(|pets| pets.rideable(request.player, request.input.vehicle, Some(pos)))
            {
                let fellow = companions.as_deref().is_some_and(|pets| pets.is_fellow(request.player, object.unique_id));
                let steed = if fellow { Steed::Fellow } else { Steed::Transport };
                // The rule for horses, see `NO_VEHICLE_IN_DUNGEON`. That code has no text here.
                if fellow && (pos.copy_number() != 0 || pos.location().region().is_dungeon()) {
                    client.send(RideResponse::Failure { reason: CANNOT_RIDE_IT });
                    continue;
                }
                if combats.just_fought(request.player, time.elapsed())
                    || companions.as_deref().is_some_and(|pets|
                        pets.boarding_blocked(request.player, request.input.vehicle, time.elapsed()))
                {
                    // B0CB category 14, 00CD7F9B: UIIT_MSG_COS_CAN_NOT_RIDE_BATTLE.
                    client.send(RideResponse::Failure { reason: 0xE40B });
                    continue;
                }
                rides.0.insert(request.player, Ride {
                    steed, rider, horse: Horse { object, speeds, hp },
                    viewers: HashSet::new(), ending: false,
                });
                motion.write(halt(request.player, pos));
                continue;
            }
        }
        let Some(ride) = rides.controlled(request.player, request.input.vehicle) else {
            client.send(RideResponse::Failure { reason: INVALID });
            continue;
        };
        if request.input.mounted {
            client.send(ride.link(true)); // idempotent re-attach
        } else {
            tracing::info!(vehicle = request.input.vehicle, "70CB dismount");
            ride.ending = true;
            motion.write(halt(request.player, pos));
        }
    }
    // The dismiss button of the horse's window. The companion system answers
    // for transports and unknown pets.
    for request in releases.read() {
        let Ok((client, pos, ..)) = players.get(request.player) else {
            continue;
        };
        if let Some(ride) = rides.controlled(request.player, request.input.pet) {
            // The companion handler commits cargo loss before detaching the rider.
            if ride.steed == Steed::Transport {
                continue;
            }
            if ride.steed.borrowed() {
                client.send(PetReleaseResponse::Failure { reason: INVALID });
                continue;
            }
            // Getting off with 70CB stays possible, and so does leaving a siege vehicle.
            if ride.steed == Steed::Horse && combats.just_fought(request.player, time.elapsed()) {
                client.send(PetReleaseResponse::Failure { reason: super::companions::DISMISS_IN_FIGHT });
                continue;
            }
            ride.ending = true;
            client.send(PetReleaseResponse::Success);
            motion.write(halt(request.player, pos));
        }
    }
    for request in moves.read() {
        let Ok((client, pos, hp, status)) = players.get(request.player) else {
            continue;
        };
        let CompanionRequest { vehicle, operation, .. } = request.input;
        // The companion system answers the orders for pets.
        if matches!(operation, COMPANION_ATTACK | COMPANION_FOLLOW | COMPANION_PICKUP | COMPANION_SKILL | COMPANION_CHARM) {
            continue;
        }
        let controlled = rides.controlled(request.player, vehicle).is_some()
            && !hp.is_dead() && !status.is_movement_blocked();
        let target = request
            .input
            .movement()
            .filter(|_| controlled)
            .filter(|target| match target {
                MovementTarget::TargetLocation { region, .. } => {
                    let here = pos.as_protocol().region;
                    (here & 255).abs_diff(*region & 255) <= 1 && (here >> 8).abs_diff(*region >> 8) <= 1
                },
                _ => true,
            });
        let heading = request.input.mounted_heading().filter(|_| controlled);
        if let Some(kind) = target {
            motion.write(PlayerInputEvent::new(request.player, PlayerMovementRequest { kind }));
        } else if let (MOUNT_STOP, Some(heading)) = (operation, heading) {
            motion.write(PlayerInputEvent::new(request.player, StopMovement { heading }.into()));
        } else if let (MOUNT_TURN, Some(heading), true) = (operation, heading, idle.contains(request.player)) {
            turns.write(PlayerInputEvent::new(request.player, Rotation { heading }));
        } else {
            // A zero reason shows no message. The client still reads the vehicle.
            client.send(CompanionResponse::Failure {
                operation,
                reason: 0,
                vehicle,
                item: None,
            });
            continue;
        }
        client.send(CompanionResponse::Success { operation, vehicle, item: None });
    }
}

#[test]
fn mounted_heading_controls_require_a_live_ride_and_exact_payload() {
    use crate::agent::state::Idle;
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Rides>()
        .init_resource::<super::logout::Combats>()
        .add_message::<PlayerInputEvent<RideRequest>>()
        .add_message::<PlayerInputEvent<PetReleaseRequest>>()
        .add_message::<PlayerInputEvent<CompanionRequest>>()
        .add_message::<PlayerInputEvent<PlayerMovementRequest>>()
        .add_message::<PlayerInputEvent<Rotation>>()
        .add_systems(Update, commands);
    let (connection, peer) = skrillax_server::Connection::detached();
    let here = silkroad_game_base::GlobalLocation::from_ingame_location(6450., 959.).with_y(0.);
    let owner = app.world_mut().spawn((
        Client(connection), Position::new(here, silkroad_game_base::Heading(0.)),
        Health::new(100), ActiveStatusEffects::default(), Idle,
    )).id();
    app.world_mut().resource_mut::<Rides>().mount_for_test(owner, 50.);
    let send = |app: &mut App, vehicle, operation, bytes: &[u8]| {
        let request = CompanionRequest { vehicle, operation, payload: bytes.to_vec() };
        app.world_mut().write_message(PlayerInputEvent::new(owner, request));
        app.update();
        peer.sent().unwrap().into_packet::<CompanionResponse>().unwrap()
    };
    let heading = [0x34, 0xab];
    assert!(matches!(send(&mut app, 900, 3, &heading), CompanionResponse::Success { vehicle: 900, operation: 3, .. }));
    let stop = app.world_mut().resource_mut::<Messages<PlayerInputEvent<PlayerMovementRequest>>>().drain().next().unwrap();
    assert!(matches!(stop.input.kind, MovementTarget::Direction { unknown: 0, angle: 0xab34 }));
    assert!(matches!(send(&mut app, 900, 4, &heading), CompanionResponse::Success { vehicle: 900, operation: 4, .. }));
    let turn = app.world_mut().resource_mut::<Messages<PlayerInputEvent<Rotation>>>().drain().next().unwrap();
    assert_eq!(turn.input.heading, 0xab34);
    app.world_mut().entity_mut(owner).remove::<Idle>();
    for (id, op, bytes) in [(900, 4, &heading[..]), (901, 3, &heading), (900, 3, &[1]), (900, 3, &[1, 2, 3])] {
        assert!(matches!(send(&mut app, id, op, bytes), CompanionResponse::Failure { reason: 0, .. }));
        assert!(app.world().resource::<Messages<PlayerInputEvent<PlayerMovementRequest>>>().is_empty());
        assert!(app.world().resource::<Messages<PlayerInputEvent<Rotation>>>().is_empty());
    }
    app.world_mut().resource_mut::<Rides>().controlled(owner, 900).unwrap().ending = true;
    assert!(matches!(send(&mut app, 900, 3, &heading), CompanionResponse::Failure { .. }));
}

impl Ride {
    fn link(&self, mounted: bool) -> RideResponse {
        RideResponse::Success {
            rider: self.rider.unique_id,
            mounted,
            vehicle: self.horse.object.unique_id,
        }
    }

    fn show(&self, client: &Client, pos: &Position, owner: bool) {
        let Horse { object, hp, speeds } = self.horse;
        let vehicle = object.unique_id;
        if owner {
            tracing::info!(vehicle, model = object.ref_id, hp, "30C8 riding horse spawned");
            client.send(RidingInfo::vehicle(vehicle, object.ref_id, hp, hp));
        }
        client.send(EntitySpawn::new(EntityTypeSpawnData::RidingHorse {
            ref_id: object.ref_id,
            unique_id: vehicle,
            position: pos.as_protocol(),
            movement: pos.as_standing(),
            entity_state: EntityState {
                alive: AliveState::Alive,
                unknown1: 0,
                action_state: ActionState::None,
                body_state: BodyState::None,
                unknown2: 0,
                walk_speed: speeds.walking_speed,
                run_speed: speeds.running_speed,
                berserk_speed: speeds.berserk_speed,
                active_buffs: vec![],
            },
            interaction_options: InteractOptions::None,
            spawn_event: 0,
        }));
        client.send(self.link(true));
    }
}

// Visibility is computed in Update. Detach known riders before either
// PostUpdate despawn. An iSRO 1.696 observer crashed in the mount reply
// handler when the dismount arrived after the rider had left its view.
fn unlink_transports(
    walking: Query<&Position, With<crate::agent::state::Moving>>,
    rides: Res<Rides>,
    companions: Option<Res<Companions>>,
    riders: Query<(&Health, &GameEntity), (With<Player>, Without<Recovery>, With<Client>)>,
    clients: Query<(&Client, &Visibility), Without<Recovery>>,
) {
    for (&owner, ride) in &rides.0 {
        if !ride.steed.borrowed() { continue; }
        let reference = EntityReference(owner, ride.rider);
        let active = !ride.ending
            && riders.get(owner).is_ok_and(|(hp, obj)| !hp.is_dead() && *obj == ride.rider)
            && companions.as_deref().and_then(|pets| pets.rideable(owner, ride.horse.object.unique_id, None))
                .is_some_and(|(obj, ..)| obj == ride.rider);
        for &id in &ride.viewers {
            let Ok((client, view)) = clients.get(id) else { continue };
            if !active || (id != owner && !view.entities_in_radius.contains(&reference)) {
                // Cancel the transport's predicted destination before the
                // rider continues to it on foot.
                if ride.ending && ride.steed == Steed::Transport {
                    if let Ok(at) = walking.get(owner) {
                        let here = at.position().to_local();
                        client.send(silkroad_protocol::movement::PlayerMovementResponse::new(
                            ride.horse.object.unique_id,
                            crate::comp::pos::destination(here),
                            Some(crate::comp::pos::source(here)),
                        ));
                    }
                }
                client.send(ride.link(false));
            }
        }
    }
}

fn replicate(
    mut rides: ResMut<Rides>,
    companions: Option<Res<Companions>>,
    mut ids: ResMut<EntityIdPool>,
    riders: Query<(&Position, &Health, &GameEntity), (With<Player>, Without<Recovery>, With<Client>)>,
    clients: Query<(Entity, &Client, &Visibility), Without<Recovery>>,
) {
    rides.0.retain(|&owner, ride| {
        let rider = riders
            .get(owner)
            .ok()
            .filter(|(_, hp, obj)| !hp.is_dead() && **obj == ride.rider && !ride.ending);
        let vehicle = ride.horse.object.unique_id;
        if ride.steed.borrowed() {
            // Companion replication already sent each new viewer the transport
            // spawn. Only add the native rider link, including for late arrivals.
            let cart = companions.as_deref().and_then(|pets| pets.rideable(owner, vehicle, None));
            let viewers = cart.filter(|(object, ..)| *object == ride.rider && rider.is_some())
                .map(|(_, _, _, _, viewers)| viewers);
            let Some(viewers) = viewers else { return false };
            for &id in viewers.difference(&ride.viewers) {
                if let Ok((_, client, _)) = clients.get(id) {
                    client.send(ride.link(true));
                }
            }
            ride.viewers.clone_from(viewers);
            return true;
        }
        let reference = EntityReference(owner, ride.rider);
        // The viewer's visibility set decides whether its client knows the rider.
        // Never link a vehicle to an unknown or already despawned rider.
        let mut visible = HashSet::new();
        for (id, client, view) in clients.iter() {
            let knows_rider = id == owner || view.entities_in_radius.contains(&reference);
            if let Some((pos, ..)) = rider.filter(|_| knows_rider) {
                visible.insert(id);
                if !ride.viewers.contains(&id) {
                    ride.show(client, pos, id == owner);
                }
            } else if ride.viewers.contains(&id) {
                if knows_rider && riders.contains(owner) {
                    client.send(ride.link(false));
                }
                if id == owner {
                    client.send(CompanionUpdate { companion: vehicle, change: CompanionChange::Removed });
                }
                client.send(EntityDespawn::new(vehicle));
            }
        }
        ride.viewers = visible;
        if rider.is_none() {
            let _ = ids.return_id(vehicle);
        }
        rider.is_some()
    });
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 for 1.696"]
fn riding_scroll_consumption_and_control() {
    let archive =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
            .unwrap();
    let models = silkroad_data::characterdata::load_character_map(&archive).unwrap();
    let items = crate::world::packed_test_items();
    let owner = Entity::from_bits(5);
    let rider = GameEntity {
        unique_id: 500,
        ref_id: 1907,
    };
    let mut ids = EntityIdPool::default();
    assert!(resolve(items.find_id(62).unwrap(), 110, &models).is_none());
    for (id, level, model) in [
        (2137, 10, 2191), (2138, 30, 2192), (2139, 45, 2193),
        (3909, 60, 3918), (3910, 75, 3919), (3911, 90, 3920),
        (39012, 10, 2191), (39013, 30, 2192), (39014, 45, 2193), (39015, 60, 3918),
    ] {
        let mut rides = Rides::default();
        let mut bag = Inventory::new(45);
        let slot = bag.slot_from_raw(17).unwrap();
        bag.set_item(
            slot,
            silkroad_game_base::Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: items.find_id(id).unwrap(),
                variance: None,
                type_data: ItemTypeData::Consumable { amount: 2 },
            },
        )
        .unwrap();
        assert_eq!(
            rides.summon(owner, rider, &mut bag, slot, level - 1, &models, &mut ids),
            Err(LEVEL)
        );
        assert_eq!(bag.get_item_at(slot).unwrap().stack_size(), 2);
        assert_eq!(
            rides.summon(owner, rider, &mut bag, slot, level, &models, &mut ids),
            Ok(1)
        );
        let horse = rides.actor(owner, rider);
        assert_eq!(horse.ref_id, model);
        assert_eq!(rides.0[&owner].horse.hp, models.find_id(model).unwrap().hp);
        assert_eq!(
            rides.speed(owner),
            Some(models.find_id(model).unwrap().run_speed as f32)
        );
        assert!(rides.controlled(Entity::from_bits(6), horse.unique_id).is_none());
        assert!(rides.controlled(owner, rider.unique_id).is_none());
        assert_eq!(
            rides.summon(owner, rider, &mut bag, slot, level, &models, &mut ids),
            Err(INVALID)
        );
        assert_eq!(bag.get_item_at(slot).unwrap().stack_size(), 1);
        rides.controlled(owner, horse.unique_id).unwrap().ending = true;
        assert!(rides.controlled(owner, horse.unique_id).is_none());
        assert!(rides.has_vehicle(owner, horse.unique_id) && !rides.has_vehicle(Entity::from_bits(6), horse.unique_id));
    }
}

/// Which animal every riding scroll of the client data calls, and what the
/// owner and another player are shown.
#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 for 1.696"]
fn every_riding_scroll_shows_its_animal_to_everybody() {
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let archive = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
    let models = silkroad_data::characterdata::load_character_map(&archive).unwrap();
    let items = crate::world::packed_test_items();
    for (scroll, level, expected) in [
        (22622, 4, Err(LEVEL)),
        (22622, 5, Ok("COS_C_OSTRICH_5")),
        (22622, 9, Ok("COS_C_OSTRICH_5")),
        (22622, 10, Ok("COS_C_OSTRICH_10")),
        (22623, 110, Ok("COS_C_PEGASUS_105")),
        (23320, 44, Ok("COS_C_TIGER_30")),
        (23321, 45, Ok("COS_C_WILDPIG_45")),
        (23322, 60, Ok("COS_C_SCARABAEUS_60")),
        (35588, 75, Ok("COS_C_OSTRICH_75")),
        (19571, 5, Ok("COS_C_RUDOLPH")),
        (22631, 5, Ok("COS_C_UNICORN")),
        (24343, 5, Ok("COS_C_DRACO")),
        // Not in the files of the client: mule, camels, sea horse.
        (2136, 110, Err(0x183e)),
        (2140, 110, Err(0x183e)),
        (2141, 110, Err(0x183e)),
        (2142, 110, Err(0x183e)),
        (35594, 110, Err(0x183e)),
        // Animals for trade, and a monster.
        (2129, 110, Err(0x183e)),
        (22624, 110, Err(0x183e)),
        (3664, 110, Err(0x183e)),
    ] {
        let mut app = App::new();
        app.init_resource::<Rides>().init_resource::<EntityIdPool>().add_systems(Update, replicate);
        let rider = GameEntity { unique_id: 500, ref_id: 1907 };
        let place = Position::new(silkroad_game_base::GlobalPosition(cgmath::Vector3::new(2000., 0., 2000.)), silkroad_game_base::Heading(0.));
        let (own, own_peer) = skrillax_server::Connection::detached();
        let (other, other_peer) = skrillax_server::Connection::detached();
        let owner = app.world_mut()
            .spawn((Player::for_test("rider"), Client(own), place, Health::new(100), rider, Visibility::with_radius(100.))).id();
        let mut view = Visibility::with_radius(100.);
        view.entities_in_radius.insert(EntityReference(owner, rider));
        app.world_mut().spawn((Client(other), view));

        let mut bag = Inventory::new(45);
        let slot = bag.slot_from_raw(17).unwrap();
        let reference = items.find_id(scroll).unwrap();
        let type_data = ItemTypeData::Consumable { amount: 1 };
        bag.set_item(slot, silkroad_game_base::Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None, type_data,
        }).unwrap();
        let mut ids = app.world_mut().remove_resource::<EntityIdPool>().unwrap();
        let result = app.world_mut().resource_mut::<Rides>()
            .summon(owner, rider, &mut bag, slot, level, &models, &mut ids);
        app.insert_resource(ids);
        app.update();
        let shown = |peer: &skrillax_server::DetachedPeer| {
            crate::chat::fixture::received::<EntitySpawn>(peer).iter().map(|spawn| match spawn.data {
                EntityTypeSpawnData::RidingHorse { ref_id, .. } => ref_id,
                _ => panic!("not an animal to ride"),
            }).collect::<Vec<_>>()
        };
        let seen = [shown(&own_peer), shown(&other_peer)];
        match expected {
            Ok(code) => {
                assert_eq!(result, Ok(0), "{scroll}");
                let model = models.find_code(code).unwrap().ref_id();
                assert_eq!(seen, [[model], [model]], "{scroll} at level {level}");
            },
            Err(reason) => {
                assert_eq!(result, Err(reason), "{scroll}");
                assert!(seen.iter().all(Vec::is_empty) && bag.get_item_at(slot).is_some(), "{scroll} is kept");
            },
        }
    }
}
