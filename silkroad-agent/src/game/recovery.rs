use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, Dead, Idle, Moving, PerformingAction, PerformingSkill, PickingUp, Sitting};
use crate::comp::damage::DamageReceiver;
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::player::{Buffed, Player, StatPoints};
use crate::comp::pos::Position;
use crate::comp::skill::{Hotbar, SkillBook};
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health, Mana};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::{CharacterPersistenceResource, DbPool, Navmesh};
use crate::game::spend_item::Spend;
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::game::daylight::DaylightCycle;
use crate::login::charselect::{send_spawn, starter_gate};
use crate::game::macro_settings::MacroSession;
use crate::persistence::{ProgressionWrites, VitalSnapshot, VitalWrites};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::game::quest::{QuestJournal, QuestSession, StarterQuests};
use crate::world::{EntityLookup, WorldData};
use bevy::ecs::query::QueryData;
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_agent_persistence::{CharacterOwner, CharacterWriteError};
use silkroad_game_base::{Heading, LocalLocation, LocalPosition, MovementSpeed, Race, SpawningState};
use silkroad_data::teleport::TeleportLink;
use silkroad_protocol::character::FinishLoading;
use silkroad_protocol::world::{AliveState, EntityUpdateState, GateTravel, GateTravelResult, GateTravelTarget, JobType, RebirthRequest, SetReturnPoint, SetReturnPointResult, WorldReset, WorldResetReady};
use skrillax_packet::Packet;
use std::collections::HashSet;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};
use tracing::warn;

#[derive(Component)]
pub(crate) struct ReturnGate {
    pub(crate) teleport_id: u16,
    pub(crate) has_tax: bool,
}

#[derive(Component)]
pub(crate) struct ReturnPointSave {
    teleport_id: u16,
    result: Receiver<Result<bool, CharacterWriteError>>,
}

// The target client reads the failure word without displaying it.
const RETURN_POINT_REJECTED: SetReturnPointResult = SetReturnPointResult::Failure { code: 1 };

pub(crate) fn available_return_point(teleport_id: u16, navmesh: &Navmesh) -> Option<Position> {
    let gate = WorldData::teleports().get(&teleport_id)?;
    if !gate.active || !gate.respawn_point || !navmesh.has_region(gate.spawn_region) {
        return None;
    }
    Some(teleport_position(gate))
}

pub(crate) fn optional_teleport_to_id(teleport_id: u32, level: u8, navmesh: &Navmesh) -> Option<Position> {
    let dest = WorldData::optional_teleports().get(&teleport_id)?;
    if !dest.available(level) || !navmesh.has_region(dest.region) || !super::caves::admits(dest.region, level, navmesh) {
        return None;
    }
    let mut y = dest.y;
    if let Some(snapped) = navmesh.walkable_height_near(
        LocalLocation(dest.region, cgmath::Vector2::new(dest.x, dest.z)).to_global(),
        dest.y,
    ) {
        y = snapped;
    } else if dest.region.is_dungeon() {
        return None;
    }
    let local = LocalPosition(dest.region, Vector3::new(dest.x, y, dest.z));
    Some(Position::new(local.to_global(), Heading::from(0u16)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn start_scroll_teleport(
    entity: Entity,
    client: &Client,
    player: &mut Player,
    visibility: &mut Visibility,
    goals: &mut GoalTracker,
    queue: &mut AgentStateQueue,
    destination: Position,
    timeout_secs: u64,
    now: Duration,
    commands: &mut Commands,
) {
    let deadline = now + Duration::from_secs(timeout_secs);
    start_teleport(entity, client, player, visibility, goals, queue, destination, None, deadline, commands);
}

/// `restore_vitals` takes effect on arrival. Without it a dead player stays dead.
#[allow(clippy::too_many_arguments)]
pub(super) fn start_teleport(
    entity: Entity,
    client: &Client,
    player: &mut Player,
    visibility: &mut Visibility,
    goals: &mut GoalTracker,
    queue: &mut AgentStateQueue,
    destination: Position,
    restore_vitals: Option<super::revival::RevivalEffect>,
    deadline: Duration,
    commands: &mut Commands,
) {
    let region = destination.position().region().id();
    player.character.state = SpawningState::Loading;
    super::visibility::leave_world(client, visibility);
    goals.reset();
    queue.clear();
    commands
        .entity(entity)
        .try_remove::<(Target, Moving, PerformingSkill, PerformingAction, PickingUp, Sitting)>()
        .try_insert(Recovery {
            phase: Phase::AwaitingReset {
                destination,
                fare: None,
                restore_vitals,
            },
            deadline,
        });
    client.send(WorldReset { region });
}

pub(super) fn teleport_position(gate: &silkroad_data::teleport::TeleportLocation) -> Position {
    let local = LocalPosition(
        gate.spawn_region,
        Vector3::new(gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into()),
    );
    Position::new(local.to_global(), Heading::from(0u16))
}

/// Where this gate lets players out, if the server has that place.
pub(crate) fn gate_position(gate: u16, navmesh: &Navmesh) -> Option<Position> {
    let gate = WorldData::teleports().get(&gate).filter(|gate| gate.active)?;
    arrival(gate, navmesh)
}

/// The place behind a gate. In a dungeon it has to be on a floor.
fn arrival(gate: &silkroad_data::teleport::TeleportLocation, navmesh: &Navmesh) -> Option<Position> {
    let position = teleport_position(gate);
    if gate.spawn_region.is_dungeon() {
        let floor = navmesh.dungeon_floor(position.position())?;
        return Some(Position::new(position.location().with_y(floor), position.rotation()));
    }
    navmesh.has_region(gate.spawn_region).then_some(position)
}

pub(crate) fn player_return_point(race: Race, saved: Option<u16>, navmesh: &Navmesh) -> Option<Position> {
    let teleport_id = match saved.and_then(|id| WorldData::teleports().get(&id)) {
        Some(gate) if gate.active && gate.respawn_point => gate.ref_id,
        _ => starter_gate(race).ok()?.ref_id,
    };
    available_return_point(teleport_id, navmesh)
}

pub(crate) fn appoint_return_point(
    mut requests: MessageReader<PlayerInputEvent<SetReturnPoint>>,
    players: Query<(&Client, &Player, &Position, Option<&Target>), (Without<Dead>, Without<Recovery>, Without<ReturnPointSave>)>,
    gates: Query<(&Position, &ReturnGate)>,
    lookup: Res<EntityLookup>,
    navmesh: Res<Navmesh>,
    persistence: Res<CharacterPersistenceResource>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    mut writes: ResMut<ProgressionWrites>,
    mut commands: Commands,
) {
    let mut pending = HashSet::new();
    for request in requests.read() {
        let Ok((client, player, position, target)) = players.get(request.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished || pending.contains(&request.player) {
            continue;
        }
        let gate = target
            .filter(|target| Some(target.entity()) == lookup.get_entity_for_id(request.input.unique_id))
            .and_then(|target| gates.get(target.entity()).ok())
            .filter(|(gate_pos, _)| position.gap_to(gate_pos) < MAX_TARGET_DISTANCE)
            .map(|(_, gate)| gate);
        let Some(gate) = gate.filter(|gate| available_return_point(gate.teleport_id, &navmesh).is_some()) else {
            client.send(RETURN_POINT_REJECTED);
            continue;
        };

        let owner = CharacterOwner { user_id: player.user.id, server_id: server.0 };
        let id = player.character.id;
        let previous = player.return_teleport_id;
        let teleport_id = gate.teleport_id;
        let persistence = (*persistence).clone();
        let result = writes.enqueue(&tasks, owner.user_id, async move {
            persistence.set_return_point(owner, id, previous, teleport_id).await
        });
        commands.entity(request.player).insert(ReturnPointSave { teleport_id, result });
        pending.insert(request.player);
    }
}

pub(crate) fn finish_return_point(
    mut players: Query<(Entity, &Client, &mut Player, &mut ReturnPointSave)>,
    mut commands: Commands,
) {
    for (entity, client, mut player, mut save) in &mut players {
        let result = match save.result.try_recv() {
            Ok(Ok(true)) => {
                player.return_teleport_id = Some(save.teleport_id);
                SetReturnPointResult::Success
            },
            Ok(Ok(false)) => RETURN_POINT_REJECTED,
            Ok(Err(error)) => {
                warn!(%error, character_id = player.character.id, "Could not save return point");
                RETURN_POINT_REJECTED
            },
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => RETURN_POINT_REJECTED,
        };
        client.send(result);
        commands.entity(entity).remove::<ReturnPointSave>();
    }
}

/// Where this way ends, if the server offers it. Who may use it is up to `gate_refusal`.
fn open_route(
    link: &TeleportLink,
    max_level: u8,
    navmesh: &Navmesh,
    disabled_regions: &HashSet<u16>,
) -> Option<Position> {
    let source = WorldData::teleports().get(&link.source_id)?;
    let destination = WorldData::teleports().get(&link.target_id)?;
    if !link.in_service(max_level)
        || super::instance::separate_copy(link.target_id)
        || !source.active
        || !destination.active
        || (source.travel_npc().is_some() && destination.spawn_region.is_dungeon())
        || disabled_regions.contains(&destination.spawn_region.id())
    {
        return None;
    }

    arrival(destination, navmesh)
}

pub(crate) fn has_city_route(
    source_id: u16,
    level: u8,
    max_level: u8,
    navmesh: &Navmesh,
    disabled_regions: &HashSet<u16>,
) -> bool {
    WorldData::gate_links().iter().any(|link| {
        link.source_id == source_id
            && link.fits_level(level)
            && open_route(link, max_level, navmesh, disabled_regions).is_some()
    })
}

/// Codes of B05A. The client has a text for each of them (00CD8030).
mod gate_codes {
    /// "Invalid object".
    pub(super) const NO_SUCH_WAY: u16 = 0;
    /// "The object is too far."
    pub(super) const TOO_FAR: u16 = 4;
    pub(super) const NOT_ENOUGH_GOLD: u16 = 0x1C07;
    /// "Cannot use a riverside ferry. Too far from the dock."
    pub(super) const FERRY_TOO_FAR: u16 = 0x1C13;
    /// "Either, wearing Job suit, missing Key of bloodline, or not met the require level."
    pub(super) const ROC_GATE: u16 = 0x1C23;
    /// The level is below that of the world behind the gate.
    pub(super) const WORLD_LEVEL: u16 = 0x1C2C;
    pub(super) const NO_JOB_SUIT: u16 = 0x1C2E;
    pub(super) const WRONG_JOB_SUIT: u16 = 0x1C2F;
}

/// The suit that opens the way into the temple of Egypt. The texts of the two buildings say
/// "Only Merchants/Hunters may enter" and "Only Thieves may enter". The way out is free.
fn suit_for(destination: &str) -> Option<JobType> {
    match destination {
        "GATE_TEMPLE_MERCHANT_HUNTER_GATE" => Some(JobType::Hunter),
        "GATE_TEMPLE_THIEF_GATE" => Some(JobType::Thief),
        _ => None,
    }
}

// Only the intercity portals. Ferry, airship and job temple links have their own rules.
fn intercity(source: &str, destination: &str) -> bool {
    WorldData::city_gate(source) && WorldData::city_gate(destination)
}

fn holds(inventory: &PlayerInventory, item: u32) -> bool {
    Spend::find(inventory, |reference| reference.common.ref_id == item).is_some()
}

/// The bag holds the key of this way, or it needs none. The key stays there.
pub(super) fn has_key(link: &TeleportLink, inventory: &PlayerInventory) -> bool {
    link.key().is_none_or(|key| holds(inventory, key))
}

struct Traveller {
    level: u8,
    /// The fare depends on it.
    highest_level: u8,
    gold: u64,
    suit: Option<JobType>,
    transport: bool,
    /// The bag holds the key of this way, or it needs none.
    key: bool,
}

/// Why this traveller cannot take an open way.
fn gate_refusal(link: &TeleportLink, needed: Option<JobType>, traveller: &Traveller) -> Option<u16> {
    if !link.fits_level(traveller.level) {
        Some(super::caves::LEVEL_TOO_LOW)
    } else if traveller.level < super::late_areas::lowest_level(link.target_id) {
        Some(gate_codes::WORLD_LEVEL)
    } else if !traveller.key || (link.forbids_suit() && traveller.suit.is_some()) {
        Some(gate_codes::ROC_GATE)
    } else if needed.is_some() && traveller.suit.is_none() {
        Some(gate_codes::NO_JOB_SUIT)
    } else if needed.is_some() && traveller.suit != needed {
        Some(gate_codes::WRONG_JOB_SUIT)
    } else if traveller.transport && link.forbids_transport() {
        Some(super::caves::WITH_TRANSPORT)
    } else if traveller.gold < link.fare(traveller.highest_level) {
        Some(gate_codes::NOT_ENOUGH_GOLD)
    } else {
        None
    }
}

/// Pouch cargo is personal. Never bring a vehicle through either Den entrance.
pub(super) fn den_access(job: i16, suit: Option<JobType>, scroll: bool, mounted: bool, transport: bool) -> bool {
    !mounted && !transport && match suit {
        Some(JobType::Thief) => job == 2,
        None => !scroll && job != 1,
        _ => false,
    }
}

#[test]
fn thief_den_access_rules() {
    use JobType::{Thief, Hunter};
    for scroll in [false, true] {
        assert!(den_access(2, Some(Thief), scroll, false, false));
        assert!(!den_access(2, Some(Thief), scroll, true, false));
        assert!(!den_access(2, Some(Thief), scroll, false, true));
        assert!(!den_access(1, Some(Hunter), scroll, false, false));
        assert!(!den_access(1, None, scroll, false, false));
        assert_eq!(den_access(0, None, scroll, false, false), !scroll);
        assert_eq!(den_access(2, None, scroll, false, false), !scroll);
    }
}

pub(crate) fn begin_gate_travel(
    companions: Option<Res<super::companions::Companions>>,
    mut requests: MessageReader<PlayerInputEvent<GateTravel>>,
    mut players: Query<(
        &Client, &mut Player, &Position, &Health, &Leveled, &GoldPouch, &PlayerInventory, &mut Visibility, Option<&Target>,
        &mut GoalTracker, &mut AgentStateQueue, Option<&super::companions::PetKeeper>,
    ), (Without<Recovery>, Without<ReturnPointSave>)>,
    gates: Query<(&Position, Option<&ReturnGate>, Option<&crate::comp::npc::NPC>)>,
    fortresses: super::fortress::Entrance,
    temple: super::egypt_temple::Entrance,
    lookup: Res<EntityLookup>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    riders: super::caves::Riders,
    mut commands: Commands,
) {
    for request in requests.read() {
        if super::instance::claims_travel(&settings, &request.input) || temple.claims(&request.input, &lookup) {
            continue;
        }
        let Ok((client, mut player, position, health, level, gold, inventory, mut visibility, target, mut goals, mut queue, keeper)) =
            players.get_mut(request.player)
        else {
            continue;
        };
        if health.is_dead() || player.character.state != SpawningState::Finished {
            continue;
        }

        // A successful request sets Loading in this same system. Exchange
        // admission requires Finished, so the fare cannot overlap a trade.
        if inventory.busy() {
            client.send(GateTravelResult::Failure { code: super::caves::BUSY });
            continue;
        }
        if let GateTravelTarget::City(gate) = request.input.target {
            let refusal = fortresses.refusal(request.player, inventory, keeper, gate);
            if let Some(code) = refusal.or_else(|| temple.refusal(request.player, inventory, gate, &settings)) {
                client.send(GateTravelResult::Failure { code });
                continue;
            }
        }
        let mut traveller = Traveller {
            level: level.current_level(),
            highest_level: level.max_level_reached(),
            gold: gold.amount(),
            suit: super::jobs::side_of(inventory),
            transport: keeper.is_some_and(super::companions::PetKeeper::has_cargo),
            key: true,
        };
        let mut route = || {
            let GateTravelTarget::City(destination_id) = request.input.target else {
                return Err(gate_codes::NO_SUCH_WAY);
            };
            let (gate_position, gate, npc) = target
                .filter(|selected| Some(selected.entity()) == lookup.get_entity_for_id(request.input.unique_id))
                .and_then(|selected| gates.get(selected.entity()).ok())
                .ok_or(gate_codes::NO_SUCH_WAY)?;
            let source = gate
                .map(|gate| gate.teleport_id)
                .or_else(|| npc?.travel)
                .ok_or(gate_codes::NO_SUCH_WAY)?;
            if position.gap_to(gate_position) >= MAX_TARGET_DISTANCE {
                return Err(if gate.is_some() { gate_codes::TOO_FAR } else { gate_codes::FERRY_TOO_FAR });
            }
            let (link, destination) = WorldData::gate_links()
                .iter()
                .filter(|link| link.source_id == source && u32::from(link.target_id) == destination_id)
                .find_map(|link| {
                    let place = open_route(link, settings.max_level, &navmesh, &settings.disabled_regions)?;
                    Some((link, place))
                })
                .ok_or(gate_codes::NO_SUCH_WAY)?;
            if destination_id == 8 {
                let transport = keeper.is_some_and(super::companions::PetKeeper::blocks_den_travel)
                    || companions.as_ref().is_some_and(|c| c.has_transport(request.player));
                let riding = riders.mounted(request.player);
                if source != 34 || !den_access(player.user.job, traveller.suit, false, riding, transport) {
                    return Err(if riding || transport { super::caves::WITH_TRANSPORT } else { gate_codes::WRONG_JOB_SUIT });
                }
                traveller.transport = false;
            }
            // Town gates exclude trade transports and cargo. A suit and loose boxes are fine.
            // Ferry and special routes still use their own link rules below.
            if (traveller.transport || companions.as_ref().is_some_and(|c| c.has_transport(request.player)))
                && WorldData::teleports().get(&source).zip(WorldData::teleports().get(&link.target_id))
                    .is_some_and(|(from, to)| intercity(&from.code, &to.code))
            {
                return Err(super::caves::WITH_TRANSPORT);
            }
            let needed = WorldData::teleports()
                .get(&link.target_id)
                .filter(|_| settings.systems.jobs)
                .and_then(|gate| suit_for(&gate.code));
            traveller.key = has_key(link, inventory);
            match gate_refusal(link, needed, &traveller) {
                Some(code) => Err(code),
                None => Ok((destination, link.fare(traveller.highest_level))),
            }
        };
        let (destination, fare) = match route() {
            Ok(route) => route,
            Err(code) => {
                client.send(GateTravelResult::Failure { code });
                continue;
            },
        };
        if destination.position().region().is_dungeon() && riders.mounted(request.player) {
            client.send(GateTravelResult::Failure { code: super::caves::WHILE_RIDING });
            continue;
        }

        player.reverse.recall(*position);
        player.character.state = SpawningState::Loading;
        super::visibility::leave_world(client, &mut visibility);
        goals.reset();
        queue.clear();
        commands.entity(request.player)
            .try_remove::<(Target, Moving, PerformingSkill, PerformingAction, PickingUp, Sitting)>()
            .try_insert(Recovery {
            phase: Phase::AwaitingReset { destination, fare: Some(fare), restore_vitals: None },
            deadline: time.elapsed() + Duration::from_secs(settings.client_timeout.into()),
        });
        client.send(GateTravelResult::Success);
        client.send(WorldReset { region: destination.position().region().id() });
    }
}

enum Phase {
    AwaitingReset { destination: Position, fare: Option<u64>, restore_vitals: Option<super::revival::RevivalEffect> },
    AwaitingFinish,
}

#[derive(Component)]
pub(crate) struct Recovery {
    phase: Phase,
    deadline: Duration,
}

impl Recovery {
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self { phase: Phase::AwaitingFinish, deadline: Duration::MAX }
    }

    #[cfg(test)]
    pub(crate) fn revives_for_test(&self) -> bool {
        matches!(self.phase, Phase::AwaitingReset { restore_vitals: Some(_), .. })
    }

    /// None once the player has been moved there.
    pub(crate) fn destination(&self) -> Option<Position> {
        match self.phase {
            Phase::AwaitingReset { destination, .. } => Some(destination),
            Phase::AwaitingFinish => None,
        }
    }

    pub(crate) fn accepts(&self, opcode: u16, now: Duration) -> bool {
        if now >= self.deadline {
            return false;
        }
        match self.phase {
            Phase::AwaitingReset { .. } => opcode == WorldResetReady::ID,
            Phase::AwaitingFinish => opcode == FinishLoading::ID,
        }
    }
}

pub(crate) fn begin_recovery(
    mut requests: MessageReader<PlayerInputEvent<RebirthRequest>>,
    mut answers: MessageReader<super::prompts::Reply>,
    mut offers: ResMut<super::revival::Offers>,
    game_time: Res<Time>,
    mut players: Query<(&Client, &mut Player, &Health, &Leveled, &Position, &mut Visibility, Option<&mut super::fortress::fallen::Fallen>), (With<Dead>, Without<Recovery>, Without<ReturnPointSave>, Without<super::arena::Contestant>)>,
    settings: Res<GameConfig>,
    navmesh: Res<Navmesh>,
    time: Res<Time<Real>>,
    risen: Query<(Entity, &super::boosters::Risen)>,
    wars: Option<Res<super::fortress::war::Wars>>,
    mut commands: Commands,
) {
    use super::revival::{Restore, RevivalEffect};
    for (entity, _) in &risen {
        commands.entity(entity).try_remove::<super::boosters::Risen>();
    }
    let mut raised = HashSet::new();
    // A paid scroll comes first. The other ways need no payment.
    for (entity,req,answer) in risen.iter().map(|(player,_)|(player,None,None))
        .chain(requests.read().map(|r|(r.player,Some(&r.input),None)))
        .chain(answers.read().filter(|r| r.owner == super::prompts::Owner::Revival).map(|r|(r.player,None,Some(r.input)))) {
        let Ok((client,mut player,health,level,position,mut visibility,fallen))=players.get_mut(entity) else{continue};
        if !health.is_dead() || player.character.state!=SpawningState::Finished {continue;}
        let (present,restore)=if let Some(req)=req {
            // The present-point button checks the highest level reached (1.696, 00BB3C49).
            let highest = level.max_level_reached().max(level.current_level());
            if !req.available_at(highest) {
                continue;
            }
            (req.mode == RebirthRequest::PRESENT_POINT, RevivalEffect { vitals: Restore(0,100,0,0), experience: 0, followup: None })
        }else if let Some(restore)=answer.and_then(|reply|offers.answer(entity,game_time.elapsed(),reply)){
            (true,restore)
        }else if let Some((_, scroll))=risen.get(entity).ok().filter(|_| answer.is_none()) {
            (true,RevivalEffect { experience: scroll.0, ..super::boosters::RISEN })
        }else{continue};
        let siege = req.is_some() && wars.as_ref().is_some_and(|wars| wars.rages_at(position));
        let destination = if siege {
            // Too early, or the death is not noticed yet.
            let Some(place) = fallen.and_then(|mut fallen| fallen.rise()) else { continue };
            place
        } else if present {
            *position
        } else {
            let Some(point) = player_return_point(player.character.race, player.return_teleport_id, &navmesh) else {
                warn!(character_id = player.character.id, "Unavailable return point");
                continue;
            };
            point
        };
        if !raised.insert(entity) {
            continue;
        }
        offers.clear(entity);
        if present && !siege {
            commands.entity(entity).try_insert(Rising(restore));
            continue;
        }
        let region = destination.position().region().id();
        player.character.state = SpawningState::Loading;
        super::visibility::leave_world(client, &mut visibility);
        commands.entity(entity).try_remove::<Target>().try_insert(Recovery {
            phase: Phase::AwaitingReset { destination, fare: None, restore_vitals: Some(restore) },
            deadline: time.elapsed() + Duration::from_secs(settings.client_timeout.into()),
        });
        client.send(WorldReset { region });
    }
}

/// Stands up where the body lies. The world stays loaded.
#[derive(Component)]
pub(crate) struct Rising(super::revival::RevivalEffect);

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct RisingPlayer {
    entity: Entity,
    player: &'static Player,
    object: &'static GameEntity,
    rising: &'static Rising,
    position: &'static Position,
    health: &'static mut Health,
    mana: &'static mut Mana,
    goals: &'static mut GoalTracker,
    queue: &'static mut AgentStateQueue,
    damage: &'static mut DamageReceiver,
    status: &'static mut crate::comp::status::ActiveStatusEffects,
    level: &'static mut Leveled,
    exp: &'static mut Experienced,
    lost: Option<&'static super::death::LostExperience>,
    stats: &'static StatPoints,
    gold: &'static GoldPouch,
}

/// 30BF with life 1 makes the client stand the character up and close the death
/// window (00DDA4D6). The bars, the experience and the buff follow as they always do.
pub(crate) fn rise_in_place(
    mut players: Query<RisingPlayer>,
    tokens: Res<crate::ext::ActionIdCounter>,
    collector: Res<crate::sync::SynchronizationCollector>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut vital_writes: ResMut<VitalWrites>,
    mut writes: ResMut<ProgressionWrites>,
    mut commands: Commands,
) {
    for mut one in &mut players {
        let effect = one.rising.0;
        let uid = one.object.unique_id;
        commands.entity(one.entity).try_remove::<(Rising, super::death::LostExperience)>();
        let mana = one.mana.current_mana;
        revive_vitals(
            effect, one.lost, true, &mut one.level, &mut one.exp, one.stats, &one.status, &mut one.health, &mut one.mana,
        );
        one.health.change = Some(one.health.current_health.min(i32::MAX as u32) as i32);
        if one.mana.current_mana != mana {
            one.mana.change = Some((i64::from(one.mana.current_mana) - i64::from(mana)) as i32);
        }
        one.goals.reset();
        one.queue.clear();
        *one.damage = DamageReceiver::default();
        settle_life(&mut commands.entity(one.entity), &one.health);
        collector.send_update(crate::sync::Update::update_all(one.entity, EntityUpdateState::life(uid, AliveState::Alive)));
        if let Some(buff) = followup_buff(effect, &tokens, &one.health, &one.mana) {
            super::action::apply_buff(one.entity, uid, &mut one.status, buff, &collector);
        }
        vital_writes.enqueue(
            &mut writes,
            &tasks,
            &pool,
            one.player.user.id,
            one.player.character.id,
            VitalSnapshot::new(one.position, &one.health, &one.mana, one.gold),
        );
    }
}

/// HP and MP of a revival, and its part of the lost experience.
#[allow(clippy::too_many_arguments)]
fn revive_vitals(
    effect: super::revival::RevivalEffect,
    lost: Option<&super::death::LostExperience>,
    on_the_spot: bool,
    level: &mut Leveled,
    exp: &mut Experienced,
    stats: &StatPoints,
    status: &crate::comp::status::ActiveStatusEffects,
    health: &mut Health,
    mana: &mut Mana,
) {
    use super::revival::Restore;
    if let Some(lost) = lost {
        let before = level.current_level();
        lost.refund(effect.experience, level, exp, on_the_spot);
        if level.current_level() != before {
            let (hp, mp) = super::combat_stats::vital_limits(level.current_level(), stats, status.equipment, Some(status));
            health.increase_max(hp);
            mana.increase_max(mp);
        }
    }
    let Restore(h, hp, m, mp) = effect.vitals;
    health.current_health = Restore::points(h, hp, health.max_health).max(1);
    if m != 0 || mp != 0 {
        mana.current_mana = Restore::points(m, mp, mana.max_mana);
        mana.change = None;
    }
    health.change = None;
}

/// The status that the special resurrection of the Cleric leaves behind.
fn followup_buff(
    effect: super::revival::RevivalEffect,
    tokens: &crate::ext::ActionIdCounter,
    health: &Health,
    mana: &Mana,
) -> Option<crate::comp::status::ActiveSkillBuff> {
    let skill = effect.followup
        .and_then(|id| WorldData::skills().find_id(id))
        .filter(|s| super::revival::is_followup(&s.id))?;
    let token = match tokens.next() { 0 => tokens.next(), n => n };
    let mut buff = super::status::build_skill_buff(skill, token, health.max_health, mana.max_mana);
    buff.origin.skill = Some(skill);
    Some(buff)
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct RecoveringPlayer {
    client: &'static Client,
    player: &'static Player,
    entity: &'static GameEntity,
    recovery: &'static mut Recovery,
    position: &'static mut Position,
    health: &'static mut Health,
    mana: &'static mut Mana,
    goals: &'static mut GoalTracker,
    queue: &'static mut AgentStateQueue,
    damage: &'static mut DamageReceiver,
    status: &'static mut crate::comp::status::ActiveStatusEffects,
    buffs: &'static mut Buffed,
    agent: &'static mut Agent,
    level: &'static mut Leveled,
    exp: &'static mut Experienced,
    lost: Option<&'static super::death::LostExperience>,
    sp: &'static SP,
    stats: &'static StatPoints,
    gold: &'static mut GoldPouch,
    masteries: &'static MasteryKnowledge,
    skills: &'static SkillBook,
    inventory: &'static PlayerInventory,
    hotbar: &'static Hotbar,
    journal: &'static QuestJournal,
    blocks: &'static super::block_list::BlockList,
    quest_session: &'static mut QuestSession,
    macro_session: &'static mut MacroSession,
    pets: Option<&'static super::companions::PetKeeper>,
    career: Option<&'static super::jobs::Career>,
    pvp: &'static super::free_pvp::FreePvp,
    contestant: Option<&'static super::arena::Contestant>,
    berserk: Option<&'static super::hwan::BerserkLevel>,
}

// A death in the same tick as the teleport request can still reach this point
// with no HP. Keep it dead so that the normal revival options work on arrival.
fn settle_life(player: &mut EntityCommands, health: &Health) {
    if health.is_dead() {
        player.remove::<Idle>().insert(Dead);
    } else {
        player.remove::<Dead>().insert(Idle);
    }
}

pub(crate) fn finish_reset(
    mut requests: MessageReader<PlayerInputEvent<WorldResetReady>>,
    mut players: Query<RecoveringPlayer>,
    tokens: Res<crate::ext::ActionIdCounter>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut vital_writes: ResMut<VitalWrites>,
    mut writes: ResMut<ProgressionWrites>,
    mut commands: Commands,
    starter_quests: Res<StarterQuests>,
    daycycle: Res<DaylightCycle>,
) {
    for request in requests.read() {
        let Ok(mut player) = players.get_mut(request.player) else {
            continue;
        };
        if time.elapsed() >= player.recovery.deadline {
            continue;
        }
        let Phase::AwaitingReset { destination, fare, restore_vitals } = player.recovery.phase else {
            continue;
        };

        *player.position = destination;
        if let Some(fare) = fare {
            player.gold.spend(fare);
        }
        if let Some(effect) = restore_vitals {
            revive_vitals(
                effect, player.lost, false, &mut player.level, &mut player.exp, player.stats, &player.status,
                &mut player.health, &mut player.mana,
            );
            commands.entity(request.player).try_remove::<super::death::LostExperience>();
            if let Some(buff) = followup_buff(effect, &tokens, &player.health, &player.mana) {
                player.status.add_or_replace_buff(buff);
            }
        }
        player.goals.reset();
        player.queue.clear();
        *player.damage = DamageReceiver::default();
        settle_life(&mut commands.entity(request.player), &player.health);

        let mut character = player.player.character.clone();
        character.level = player.level.current_level();
        character.max_level = player.level.max_level_reached();
        character.exp = player.exp.experience();
        character.sp = player.sp.current();
        character.sp_exp = player.exp.sp_experience() as u32;
        character.stats = player.stats.stats();
        character.stat_points = player.stats.remaining_points();
        character.gold = player.gold.amount();
        character.current_hp = player.health.current_health;
        character.current_mp = player.mana.current_mana;
        character.masteries = player.masteries.entries().collect();
        character.skills = player.skills.entries().collect();

        player.recovery.phase = Phase::AwaitingFinish;
        player.recovery.deadline = time.elapsed() + Duration::from_secs(settings.client_timeout.into());
        vital_writes.enqueue(
            &mut writes,
            &tasks,
            &pool,
            player.player.user.id,
            character.id,
            VitalSnapshot::new(&player.position, &player.health, &player.mana, &player.gold),
        );
        player.macro_session.stop();
        let markers = send_spawn(
            player.client,
            player.entity,
            &character,
            &player.player.user,
            player.player.preferences.guide_flags,
            player.berserk.copied().unwrap_or_default(),
            super::stealth::body_state(&player.status),
            player.pvp.team(),
            super::arena::TeamMarks::of(player.contestant),
            player.inventory,
            &player.position,
            &player.agent,
            settings.max_level,
            crate::game::events::client_flags(&settings),
            &settings.masteries,
            player.hotbar,
            &player.macro_session,
            player.journal,
            &starter_quests,
            player.blocks,
            player.pets,
            player.career,
            daycycle.snapshot(),
        );
        player.quest_session.reset_projection(markers);
    }
}

pub(crate) fn expire_recovery(
    recovering: Query<(Entity, &Recovery)>,
    time: Res<Time<Real>>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for (entity, recovery) in &recovering {
        if time.elapsed() >= recovery.deadline {
            disconnect.write(ClientDisconnectedEvent(entity));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::status::ActiveStatusEffects;
    use crate::event::EntityDeath;
    use crate::sync::SynchronizationCollector;
    use silkroad_game_base::{BadStatusType, GlobalPosition};

    /// Each reason has its own text in the client. The first one that applies is told.
    #[test]
    fn intercity_transport_restriction_excludes_ferries_and_temples() {
        assert!(intercity("GATE_CH", "GATE_WC"));
        assert!(intercity("GATE_KT", "GATE_SD1"));
        assert!(!intercity("NPC_CH_FERRY", "GATE_CH"));
        assert!(!intercity("GATE_SD2", "GATE_TEMPLE_THIEF_GATE"));
    }

    #[test]
    fn a_gate_tells_why_it_stays_shut() {
        let link = |cost, restrictions: &[(i32, i32, i32)]| {
            let mut rules = [(0, 0, 0); 5];
            rules[..restrictions.len()].copy_from_slice(restrictions);
            TeleportLink {
                active: true, source_id: 1, target_id: 2, cost, division_level: 1, restrictions: rules, bind_method: 0, runtime_method: 0,
            }
        };
        let (gate, ferry) = (link(5000, &[(1, 90, 999), (2, 0, 0)]), link(500, &[]));
        let traveller = |level, gold, transport| Traveller { level, highest_level: 110, gold, suit: None, transport, key: true };
        assert_eq!(gate_refusal(&gate, None, &traveller(90, 5000, false)), None);
        assert_eq!(gate_refusal(&gate, None, &traveller(89, 0, true)), Some(0x1C15));
        assert_eq!(gate_refusal(&gate, None, &traveller(90, 0, true)), Some(0x1C10));
        assert_eq!(gate_refusal(&gate, None, &traveller(90, 4999, false)), Some(0x1C07));
        assert_eq!(gate_refusal(&ferry, None, &traveller(1, 500, true)), None);
        // The field of Jupiter has a level of its own, and its link has none. The way back is free.
        let (field, back) = (TeleportLink { target_id: 208, ..link(0, &[]) }, TeleportLink { target_id: 207, ..link(0, &[]) });
        assert_eq!(gate_refusal(&field, None, &traveller(106, 0, false)), None);
        assert_eq!(gate_refusal(&field, None, &traveller(105, 0, false)), Some(0x1C2C));
        assert_eq!(gate_refusal(&back, None, &traveller(1, 0, false)), None);
        assert_eq!(gate_refusal(&ferry, None, &traveller(1, 499, true)), Some(0x1C07));

        let temple = link(0, &[(1, 105, 999), (2, 0, 0)]);
        let sides = [("GATE_TEMPLE_MERCHANT_HUNTER_GATE", JobType::Hunter), ("GATE_TEMPLE_THIEF_GATE", JobType::Thief)];
        for (code, side) in sides {
            assert_eq!(suit_for(code), Some(side));
            for (suit, answer) in [
                (None, Some(0x1C2E)),
                (Some(JobType::Hunter), (side != JobType::Hunter).then_some(0x1C2F)),
                (Some(JobType::Thief), (side != JobType::Thief).then_some(0x1C2F)),
            ] {
                let who = Traveller { level: 105, highest_level: 105, gold: 0, suit, transport: false, key: true };
                assert_eq!(gate_refusal(&temple, suit_for(code), &who), answer);
            }
        }

        let peak = link(0, &[(4, 24164, 0), (5, 24164, 0), (1, 80, 999), (6, 0, 0)]);
        for (level, key, suit, answer) in [
            (80, true, None, None),
            (79, true, None, Some(0x1C15)),
            (80, false, None, Some(0x1C23)),
            (80, true, Some(JobType::Hunter), Some(0x1C23)),
        ] {
            let who = Traveller { level, highest_level: 110, gold: 0, suit, transport: false, key };
            assert_eq!(gate_refusal(&peak, None, &who), answer);
        }
        use crate::game::spend_item::{bag, ticket};
        assert!(holds(&bag(&[(20, ticket(24164, "ITEM_QNO_RM_MEETROC_6_01", 1))]), 24164));
        assert!(!holds(&bag(&[(20, ticket(24165, "ITEM_ETC_OTHER", 1))]), 24164));
        for code in ["GATE_DESERT_MERCHANT_HUNTER_GATE", "GATE_DESERT_THIEF_GATE", "GATE_CH"] {
            assert_eq!(suit_for(code), None, "the way out and other gates ask for no suit");
        }
    }

    #[test]
    fn damage_over_time_waits_for_the_teleport_and_kills_normally_afterwards() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityLookup>()
            .init_resource::<SynchronizationCollector>()
            .add_message::<EntityDeath>()
            .add_systems(Update, super::super::status::tick_status_and_buffs);
        let position = Position::new(GlobalPosition(Vector3::new(1., 0., 1.)), Heading(0.));
        let mut status = ActiveStatusEffects::default();
        status.bad_status.apply(BadStatusType::Burn, 60_000, 500, 1, 7);
        let player = app
            .world_mut()
            .spawn((
                GameEntity { unique_id: 1, ref_id: 1 },
                position,
                Health::new(100),
                status,
                DamageReceiver::default(),
                AgentStateQueue::default(),
                Recovery { phase: Phase::AwaitingFinish, deadline: Duration::MAX },
            ))
            .id();
        let tick = |app: &mut App| {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(2));
            app.update();
            let deaths = app.world_mut().resource_mut::<Messages<EntityDeath>>().drain().count();
            (app.world().get::<Health>(player).unwrap().current_health, deaths)
        };
        assert_eq!(tick(&mut app), (100, 0));
        app.world_mut().entity_mut(player).remove::<Recovery>();
        assert_eq!(tick(&mut app), (0, 1));
        // The lethal tick also credits only the HP that was left.
        assert_eq!(app.world().get::<DamageReceiver>(player).unwrap().total_damage_of(7), 100);
    }

    #[test]
    fn states_and_curses_end_on_a_warded_ghost() {
        use silkroad_data::skilldata::SkillType;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityLookup>()
            .init_resource::<SynchronizationCollector>()
            .add_message::<EntityDeath>()
            .add_systems(Update, super::super::status::tick_status_and_buffs);
        let position = Position::new(GlobalPosition(Vector3::new(1., 0., 1.)), Heading(0.));
        let mut status = ActiveStatusEffects::default();
        status.bad_status.apply(BadStatusType::Burn, 60_000, 500, 1, 7);
        status.bad_status.apply(BadStatusType::Stun, 60_000, 0, 1, 7);
        let skill = super::super::status::tests::dummy_skill(SkillType::Action, vec![]);
        status.add_curse(super::super::status::build_skill_buff(&skill, 9, 100, 100), 7);
        let ghost = app.world_mut().spawn((
            GameEntity { unique_id: 1, ref_id: 23476 }, position, Health::new(100), status,
            DamageReceiver::default(), AgentStateQueue::default(), super::super::instance::Warded,
        )).id();
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(2));
        app.update();
        assert_eq!(app.world_mut().resource_mut::<Messages<EntityDeath>>().drain().count(), 0);
        let ghost = app.world().entity(ghost);
        let status = ghost.get::<ActiveStatusEffects>().unwrap();
        assert_eq!(ghost.get::<Health>().unwrap().current_health, 100);
        assert_eq!(ghost.get::<DamageReceiver>().unwrap().total_damage(), 0);
        assert!(status.bad_status.is_empty() && status.curses.is_empty() && status.buffs.is_empty());
    }

    /// The body stays where it lies: life first, then the bars and the experience, and no reset.
    #[test]
    fn a_revival_on_the_spot_needs_no_loading_screen() {
        use crate::game::death::LostExperience;
        use crate::game::revival::{Restore, RevivalEffect};
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.init_resource::<SynchronizationCollector>()
            .init_resource::<crate::ext::ActionIdCounter>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .add_systems(Update, rise_in_place)
            .add_systems(PostUpdate, (crate::sync::system_collect_bars_update, crate::sync::system_collect_exp_update).chain());
        for (vitals, percent, hp, mp, told) in [
            (Restore(0, 100, 0, 0), 60, 100, 30, Some(60)),
            (Restore(0, 40, 0, 40), 0, 40, 40, None),
        ] {
            let position = Position::new(GlobalPosition(Vector3::new(1., 0., 1.)), Heading(0.));
            let mut health = Health::new(100);
            health.current_health = 0;
            let mut mana = Mana::with_max(100);
            mana.current_mana = 30;
            let mut player = Player::for_test("Fallen");
            player.character.state = SpawningState::Finished;
            let fallen = app.world_mut().spawn((
                (player, GameEntity { unique_id: 7, ref_id: 1907 }, position, health, mana, Dead),
                (GoalTracker::default(), AgentStateQueue::default(), DamageReceiver::default(), ActiveStatusEffects::default()),
                (Leveled::new(20, 20), Experienced::new(500, 0), GoldPouch::new(0)),
                (StatPoints::new(silkroad_game_base::Stats::new_preallocated(20, 20), 0), LostExperience::for_test(100)),
                Rising(RevivalEffect { vitals, experience: percent, followup: None }),
            )).id();
            app.update();
            let body = app.world().entity(fallen);
            assert!(body.contains::<Idle>() && !body.contains::<Dead>() && !body.contains::<Rising>());
            assert!(!body.contains::<Recovery>() && !body.contains::<LostExperience>());
            assert!(body.get::<Player>().unwrap().character.state == SpawningState::Finished);
            assert_eq!((body.get::<Health>().unwrap().current_health, body.get::<Mana>().unwrap().current_mana), (hp, mp));
            assert_eq!(body.get::<Experienced>().unwrap().experience(), 500 + told.unwrap_or(0));
            let updates = app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
            // The owner and everybody nearby, and life before the bars.
            let sent: Vec<_> = updates.iter().map(|update| format!("{update:?}")).collect();
            assert_eq!(sent[0].matches("Life(Alive)").count(), 2, "{sent:?}");
            assert_eq!(sent[1].matches("EntityBarsUpdate(").count(), 2, "{sent:?}");
            let gains: Vec<_> = sent.iter().filter(|line| line.contains("ReceiveExperience(")).collect();
            assert_eq!(gains.len(), usize::from(told.is_some()), "{sent:?}");
            assert!(told.is_none_or(|exp| gains[0].contains(&format!("experience: {exp},"))), "{sent:?}");
            app.world_mut().despawn(fallen);
        }
    }

    #[test]
    fn a_reset_never_leaves_a_player_alive_without_hp() {
        let mut world = World::new();
        for (hp, dead) in [(0, true), (1, false)] {
            let mut health = Health::new(100);
            health.current_health = hp;
            for start_dead in [true, false] {
                let player = world.spawn_empty().id();
                if start_dead {
                    world.entity_mut(player).insert(Dead);
                } else {
                    world.entity_mut(player).insert(Idle);
                }
                settle_life(&mut world.commands().entity(player), &health);
                world.flush();
                let player = world.entity(player);
                assert_eq!((player.contains::<Dead>(), player.contains::<Idle>()), (dead, !dead));
            }
        }
    }
}
