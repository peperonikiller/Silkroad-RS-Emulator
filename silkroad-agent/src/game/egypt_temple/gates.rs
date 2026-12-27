//! The ways between the temple and its shrines, who may pass, and who has to leave.
use super::season::Season;
use super::{enabled, in_shrine, position, Shrine, ALWAYS, LEVEL, SENT_AWAY, SHRINES, TEMPLE};
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, PerformingSkill};
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::{EntityIdPool, Navmesh};
use crate::game::arena::Contestant;
use crate::game::caves::{Riders, BUSY, WHILE_RIDING, WITH_TRANSPORT};
use crate::game::companions::PetKeeper;
use crate::game::exchange::Exchanges;
use crate::game::free_pvp::FreePvp;
use crate::game::instance::Warded;
use crate::game::jobs::side_of;
use crate::game::recovery::{player_return_point, start_teleport, Recovery, ReturnGate, ReturnPointSave};
use crate::game::revival::{Restore, RevivalEffect};
use crate::game::stall::Stalls;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::{EntityLookup, WorldData};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::egypt_temple::TemplePointsIcon;
use silkroad_protocol::world::{
    GateRow, GateTravel, GateTravelResult, GateTravelTarget, JobType, TargetEntityResult, TEMPLE_GATES,
};
use std::time::Duration;

/// Codes of B05A (00CDBFB0).
mod codes {
    pub(super) const TOO_FAR: u16 = 4;
    /// "Entering opportunity meets the max."
    pub(super) const FULL: u16 = 0x1c25;
    pub(super) const LEVEL: u16 = 0x1c2c;
    /// The numbers of the unions do not match (00CD868C).
    pub(super) const BALANCE: u16 = 0x1c2d;
    pub(super) const NO_JOB_SUIT: u16 = 0x1c2e;
    /// "Has no right to move on."
    pub(super) const NO_RIGHT: u16 = 0x1c2f;
}

/// TEMPLE_ASSOCIATION in gameworldconfigdata.txt: from 30 players on neither union may have more
/// than 70 of 100.
const BALANCED_FROM: u32 = 30;
const LARGEST_SHARE: u32 = 70;
/// GAMEWORLD_ENTRY_UNTOUCHABLE_TIME of the temple.
const PROTECTED: Duration = Duration::from_secs(15);
const ALIVE: RevivalEffect = RevivalEffect { vitals: Restore(0, 100, 0, 0), experience: 0, followup: None };

#[derive(Component, Clone, Copy)]
pub(crate) struct Portal {
    shrine: &'static Shrine,
    inward: bool,
}

#[cfg(test)]
impl Portal {
    pub(crate) fn for_test() -> Self {
        Self { shrine: &SHRINES[0], inward: true }
    }

    pub(super) fn is(&self, shrine: &Shrine, inward: bool) -> bool {
        (self.shrine.region, self.inward) == (shrine.region, inward)
    }
}

/// What the answer to a click on a gate of the temple shows besides its menu.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Board {
    pub(super) crowd: Option<(u16, u16)>,
    pub(super) places: Option<(u8, u8)>,
    pub(super) row: Option<GateRow>,
}

impl Board {
    pub(crate) fn complete(&self, mut reply: TargetEntityResult) -> TargetEntityResult {
        if let Some((hunters, thieves)) = self.crowd {
            reply = reply.with_gate_crowd(hunters, thieves);
        }
        if let Some((inside, most)) = self.places {
            reply = reply.with_gate_places(inside, most);
        }
        match &self.row {
            Some(row) => reply.with_gate_rows(vec![row.clone()]),
            None => reply,
        }
    }
}

/// The players inside, with those on a loading screen on the way in.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Crowds {
    /// Hunters and thieves in the temple and all shrines.
    pub(super) unions: (u16, u16),
    pub(super) inside: [usize; SHRINES.len()],
}

impl Crowds {
    /// Whether one more of this union would outnumber the other one.
    pub(super) fn unbalanced(&self, side: JobType) -> bool {
        let (hunters, thieves) = (u32::from(self.unions.0), u32::from(self.unions.1));
        let own = if side == JobType::Hunter { hunters } else { thieves };
        hunters + thieves >= BALANCED_FROM && (own + 1) * 100 > (hunters + thieves + 1) * LARGEST_SHARE
    }
}

fn number(shrine: &Shrine) -> usize {
    SHRINES.iter().position(|other| other.region == shrine.region).unwrap_or_default()
}

/// The ways out are always there. The ways in too, and say why they stay shut.
pub(super) fn place(navmesh: Res<Navmesh>, mut ids: ResMut<EntityIdPool>, mut commands: Commands) {
    for shrine in &SHRINES {
        for (inward, (from, to)) in [(true, (shrine.gate, shrine.arrival)), (false, (shrine.way_out, shrine.outside))] {
            let floors = [from, to].map(|spot| navmesh.dungeon_floor(position(spot).position()));
            if floors.contains(&None) {
                warn!(shrine = shrine.name, inward, "A gate of the Egypt temple has no floor");
                continue;
            }
            let building = if inward { shrine.building() } else { super::SHRINE_GATE_BUILDING };
            let Some(unique_id) = ids.request_id() else { return };
            let row = if inward { GateRow::Text(shrine.name.into()) } else { GateRow::LastPlace };
            let places = (building == super::SETH_GATE_BUILDING).then_some((0, shrine.most as u8));
            commands.spawn((
                GameEntity { unique_id, ref_id: building },
                position(from),
                ReturnGate { teleport_id: 0, has_tax: false },
                Portal { shrine, inward },
                Board { crowd: None, places, row: Some(row) },
            ));
        }
    }
}

/// The conditions of the temple that `begin_gate_travel` does not know.
#[derive(SystemParam)]
pub(crate) struct Entrance<'w, 's> {
    crowds: Option<Res<'w, Crowds>>,
    portals: Query<'w, 's, (), With<Portal>>,
    capes: Query<'w, 's, &'static FreePvp>,
}

impl Entrance<'_, '_> {
    /// Whether `travel` answers this request.
    pub(crate) fn claims(&self, request: &GateTravel, lookup: &EntityLookup) -> bool {
        matches!(request.target, GateTravelTarget::Instance(_))
            && lookup.get_entity_for_id(request.unique_id).is_some_and(|gate| self.portals.contains(gate))
    }

    pub(crate) fn refusal(&self, player: Entity, bag: &PlayerInventory, gate: u32, settings: &GameConfig) -> Option<u16> {
        let gate = u16::try_from(gate).ok().and_then(|gate| WorldData::teleports().get(&gate))?;
        if !enabled(settings) || gate.spawn_region.id() != TEMPLE {
            return None;
        }
        // The suit itself is checked with the level.
        let side = side_of(bag)?;
        if self.capes.get(player).is_ok_and(|cape| cape.team() != 0) {
            Some(BUSY)
        } else if self.crowds.as_ref().is_some_and(|crowds| crowds.unbalanced(side)) {
            Some(codes::BALANCE)
        } else {
            None
        }
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(super) struct Guest {
    entity: Entity,
    client: &'static Client,
    player: &'static mut Player,
    position: &'static Position,
    health: &'static Health,
    level: &'static Leveled,
    bag: &'static PlayerInventory,
    visibility: &'static mut Visibility,
    goals: &'static mut GoalTracker,
    queue: &'static mut AgentStateQueue,
    pets: Option<&'static PetKeeper>,
    pvp: Option<&'static FreePvp>,
    trip: Option<&'static Recovery>,
    saving: Has<ReturnPointSave>,
    state: (Has<Contestant>, Has<PendingReturnScroll>, Has<Admitted>, Has<IconShown>),
}

impl GuestItem<'_, '_> {
    fn send(&mut self, destination: Position, now: Duration, settings: &GameConfig, commands: &mut Commands) {
        let restore = self.health.is_dead().then_some(ALIVE);
        let deadline = now + Duration::from_secs(settings.client_timeout.into());
        commands.entity(self.entity).try_remove::<PendingReturnScroll>();
        start_teleport(
            self.entity, self.client, &mut self.player, &mut self.visibility, &mut self.goals, &mut self.queue,
            destination, restore, deadline, commands,
        );
    }
}

pub(super) fn travel(
    mut requests: MessageReader<PlayerInputEvent<GateTravel>>,
    mut players: Query<Guest>,
    portals: Query<(&Portal, &Position)>,
    lookup: Res<EntityLookup>,
    season: Res<Season>,
    mut crowds: ResMut<Crowds>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    exchanges: Option<Res<Exchanges>>,
    stalls: Option<Res<Stalls>>,
    riders: Riders,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let GateTravelTarget::Instance(_) = request.input.target else { continue };
        let portal = lookup.get_entity_for_id(request.input.unique_id).and_then(|gate| portals.get(gate).ok());
        let Some((&Portal { shrine, inward }, place)) = portal else { continue };
        let Ok(mut guest) = players.get_mut(request.player) else { continue };
        // A second request of the same moment finds the player loading.
        if guest.health.is_dead() || guest.trip.is_some() || guest.player.character.state != SpawningState::Finished {
            continue;
        }
        let (contestant, returning, ..) = guest.state;
        let busy = guest.saving
            || contestant
            || returning
            || guest.bag.busy()
            || guest.pvp.is_some_and(|cape| cape.team() != 0)
            || exchanges.as_ref().is_some_and(|exchanges| exchanges.busy(guest.entity))
            || stalls.as_ref().is_some_and(|stalls| stalls.others_inside(guest.entity).is_some());
        let side = side_of(guest.bag);
        let refusal = if guest.position.gap_to(place) >= MAX_TARGET_DISTANCE {
            Some(codes::TOO_FAR)
        } else if busy {
            Some(BUSY)
        } else if !inward {
            None
        } else if guest.pets.is_some_and(|pets| pets.has_cargo() || pets.leads_transport()) {
            Some(WITH_TRANSPORT)
        } else if riders.mounted(guest.entity) {
            Some(WHILE_RIDING)
        } else if side.is_none() {
            Some(codes::NO_JOB_SUIT)
        } else if guest.level.current_level() < LEVEL {
            Some(codes::LEVEL)
        } else if !side.is_some_and(|side| season.may_enter(shrine.group, side, &settings.egypt_temple)) {
            Some(codes::NO_RIGHT)
        } else if crowds.inside[number(shrine)] >= shrine.most {
            Some(codes::FULL)
        } else {
            None
        };
        let spot = position(if inward { shrine.arrival } else { shrine.outside });
        let floor = navmesh.dungeon_floor(spot.position()).ok_or(codes::NO_RIGHT);
        match refusal.map_or(floor, Err) {
            Err(code) => guest.client.send(GateTravelResult::Failure { code }),
            Ok(floor) => {
                if inward {
                    crowds.inside[number(shrine)] += 1;
                }
                guest.client.send(GateTravelResult::Success);
                let destination = Position::new(spot.location().with_y(floor), spot.rotation());
                guest.send(destination, time.elapsed(), &settings, &mut commands);
            },
        }
    }
}

/// Was inside while it was allowed. The end of the period takes this player to the return point.
#[derive(Component)]
pub(super) struct Admitted;

#[derive(Component)]
pub(super) struct IconShown;

/// Counts everybody, and sends those away who may not be where they are: the period is over, they
/// logged in after it, or they came without the suit.
pub(super) fn people(
    mut players: Query<Guest>,
    season: Res<Season>,
    mut crowds: ResMut<Crowds>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let on = enabled(&settings);
    let mut counted = Crowds::default();
    for mut guest in &mut players {
        let heading = guest.trip.and_then(Recovery::destination).unwrap_or(*guest.position);
        let side = side_of(guest.bag);
        if heading.copy_number() == 0 && super::in_temple(heading.position().region()) {
            match side {
                Some(JobType::Hunter) => counted.unions.0 = counted.unions.0.saturating_add(1),
                Some(JobType::Thief) => counted.unions.1 = counted.unions.1.saturating_add(1),
                _ => {},
            }
            if let Some(shrine) = Shrine::at(heading.position().region()) {
                counted.inside[number(shrine)] += 1;
            }
        }
        if guest.trip.is_some() || guest.player.character.state != SpawningState::Finished {
            continue;
        }
        let region = guest.position.position().region();
        let here = guest.position.copy_number() == 0 && super::in_temple(region);
        let (_, _, admitted, icon) = guest.state;
        if icon != (here && on) {
            guest.client.send(TemplePointsIcon { shown: !icon });
            let mut player = commands.entity(guest.entity);
            if icon { player.try_remove::<IconShown>() } else { player.try_insert(IconShown) };
        }
        let shrine = Shrine::at(region).filter(|_| here);
        let allowed = match shrine {
            Some(shrine) => on && side.is_some_and(|side| season.may_enter(shrine.group, side, &settings.egypt_temple)),
            None => !here || !on || side.is_some(),
        };
        if allowed || guest.player.character.gm {
            let inside = shrine.is_some();
            if inside != admitted {
                let mut player = commands.entity(guest.entity);
                if inside { player.try_insert(Admitted) } else { player.try_remove::<Admitted>() };
            }
            continue;
        }
        // The periods are read again after a restart. Until then nobody knows who may stay. A
        // payment ends within seconds, too.
        let unknown = on && season.known.is_none() && shrine.is_some_and(|shrine| shrine.group != ALWAYS) && side.is_some();
        if unknown || guest.saving || guest.bag.quest_pending {
            continue;
        }
        let failed = || {
            let (_, spot) = SENT_AWAY.iter().find(|(union, _)| Some(*union) == side)?;
            navmesh.has_region(spot.0.into()).then(|| position(*spot))
        };
        let race = guest.player.character.race;
        let home = || {
            player_return_point(race, guest.player.return_teleport_id, &navmesh)
                .or_else(|| player_return_point(race, None, &navmesh))
        };
        let outside = if in_shrine(region) && !admitted { failed().or_else(home) } else { home() };
        let Some(destination) = outside else { continue };
        commands.entity(guest.entity).try_remove::<Admitted>();
        guest.send(destination, time.elapsed(), &settings, &mut commands);
    }
    crowds.set_if_neq(counted);
}

/// Keeps the numbers of the gates.
pub(super) fn boards(
    crowds: Res<Crowds>,
    mut gates: Query<(Entity, &GameEntity, Option<&Portal>, Option<&mut Board>), With<ReturnGate>>,
    mut commands: Commands,
) {
    if !crowds.is_changed() {
        return;
    }
    for (entity, object, portal, board) in &mut gates {
        if let (Some(portal), Some(mut board)) = (portal, board) {
            if board.places.is_some() {
                let inside = crowds.inside[number(portal.shrine)].min(u8::MAX.into()) as u8;
                board.places = Some((inside, portal.shrine.most as u8));
            }
        } else if TEMPLE_GATES.contains(&object.ref_id) {
            commands.entity(entity).try_insert(Board { crowd: Some(crowds.unions), ..default() });
        }
    }
}

/// Has been in the temple since a loading screen.
#[derive(Component)]
pub(super) struct Arrived {
    until: Duration,
}

/// Nobody can hurt somebody who just came into the temple, until they use a skill. The client is
/// not told.
pub(super) fn protect(
    players: Query<(Entity, &Player, &Position, Has<Recovery>, Option<&Arrived>, Has<Warded>, Has<PerformingSkill>)>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    for (entity, player, position, trip, arrived, warded, acting) in &players {
        let here = position.copy_number() == 0 && position.position().region().id() == TEMPLE;
        let mut player_commands = commands.entity(entity);
        match arrived {
            _ if trip || player.character.state != SpawningState::Finished || !here => {
                if arrived.is_some() {
                    player_commands.try_remove::<(Arrived, Warded)>();
                }
            },
            None => {
                player_commands.try_insert((Arrived { until: now + PROTECTED }, Warded));
            },
            Some(arrived) if warded && (acting || now >= arrived.until) => {
                player_commands.try_remove::<Warded>();
            },
            Some(_) => {},
        }
    }
}
