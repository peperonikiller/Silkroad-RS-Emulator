//! Hearts, towers, gates, camps and barricades. They exist only while a war runs.
use super::upgrades::{stored, Stored, Works};
use crate::agent::component::{Agent, MovementState};
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::ext::{Door, EntityIdPool, Navmesh};
use crate::game::contest::{ContestKind, Contests, CONTESTS_OPEN};
use crate::game::disguise::is_plain_blow;
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{GlobalLocation, Heading, LocalPosition};
use silkroad_protocol::combat::PerformActionError;
use silkroad_protocol::fortress::{FortressNews, StructureRow};
use silkroad_protocol::spawn::{CampGuild, STRUCTURE_DESTROYED, STRUCTURE_OPEN};
use std::sync::OnceLock;

/// The side of the holder and its allies in `Contests`.
pub(super) const DEFENDERS: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Heart,
    Tower,
    Gate,
    /// Attackers build it in the war. Its places are empty before.
    Camp,
    /// The same for the defenders.
    Barricade,
}

impl Kind {
    /// People build it in the war, and it does not stand before.
    pub(super) fn is_put_up(self) -> bool {
        matches!(self, Kind::Camp | Kind::Barricade)
    }
}

/// What still protects the heart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seal {
    Towers,
    /// All towers fell. The client counts down.
    Breaking,
    Broken,
}

pub(super) struct Place {
    pub(super) fortress: u32,
    pub(super) id: u32,
    pub(super) kind: Kind,
    pub(super) ref_id: u32,
    at: LocalPosition,
    /// As the client reads it (00D3658C).
    heading: u16,
    yaw: f32,
    /// What a closed gate, a barricade or a camp blocks.
    bounds: Option<[f32; 4]>,
}

/// Places from `objectstring.ifo`, measures of the gates, barricades and camps from their models.
pub(super) fn places(fortress: u32) -> impl Iterator<Item = &'static Place> {
    static PLACES: OnceLock<Vec<Place>> = OnceLock::new();
    PLACES
        .get_or_init(|| {
            include_str!("../../../data/fortress-structures-1696.tsv").lines().map(|line| place(line).unwrap()).collect()
        })
        .iter()
        .filter(move |place| place.fortress == fortress)
}

fn place(line: &str) -> Option<Place> {
    let columns: Vec<_> = line.split('\t').collect();
    let number = |column: usize| columns.get(column)?.parse::<f32>().ok();
    Some(Place {
        fortress: columns[0].parse().ok()?,
        id: columns[1].parse().ok()?,
        kind: match columns[2] {
            "heart" => Kind::Heart,
            "tower" => Kind::Tower,
            "gate" => Kind::Gate,
            "camp" => Kind::Camp,
            "barricade" => Kind::Barricade,
            _ => return None,
        },
        ref_id: columns[3].parse().ok()?,
        at: LocalPosition(
            columns[4].parse::<u16>().ok()?.into(),
            Vector3::new(number(5)?, number(6)?, number(7)?),
        ),
        heading: columns[8].parse().ok()?,
        yaw: number(9)?,
        bounds: number(10).zip(number(11)).zip(number(12).zip(number(13))).map(|((a, b), (c, d))| [a, b, c, d]),
    })
}

impl Place {
    pub(super) fn stand(&self) -> Position {
        Position::new(self.at.to_global(), Heading(0.))
    }

    fn door(&self) -> Option<Door> {
        Some(Door::new(self.at.to_global(), self.yaw, self.bounds?))
    }
}

/// Who built a camp, and the side of that guild in the war.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Camp {
    pub(super) guild: u32,
    pub(super) name: String,
    pub(super) side: u64,
}

#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct Structure {
    pub(super) fortress: u32,
    /// Row of eventzonedata.txt.
    pub(crate) id: u32,
    pub(super) kind: Kind,
    pub(crate) state: u16,
    pub(super) seal: Seal,
    pub(crate) heading: u16,
    /// The body of a gate, a barricade or a camp.
    door: Option<Door>,
    pub(super) camp: Option<Camp>,
}

impl Structure {
    pub(crate) fn camp_guild(&self) -> Option<CampGuild> {
        self.camp.as_ref().map(|camp| CampGuild { guild: camp.guild, name: Some(camp.name.clone()) })
    }

    /// 385F 0B
    pub(super) fn news(&self, unique_id: u32) -> FortressNews {
        FortressNews::Structure {
            fortress: self.fortress,
            unique_id,
            structure: self.id,
            state: self.state,
            guild: self.camp.as_ref().map(|camp| camp.name.clone()),
        }
    }

    pub(super) fn stands(&self) -> bool {
        self.state & STRUCTURE_DESTROYED == 0
    }

    /// Whether it may hurt a player with these sides: everybody who fights in this
    /// war and does not defend.
    pub(crate) fn fights(&self, contests: Option<&Contests>) -> bool {
        let side = contests.and_then(|contests| contests.side(ContestKind::Fortress, self.fortress.into()));
        CONTESTS_OPEN && self.stands() && side.is_some_and(|side| side != DEFENDERS)
    }

    /// `side` is the one of the attacker in the war for this fortress.
    fn refusal(&self, side: Option<u64>) -> Option<PerformActionError> {
        match side.filter(|_| CONTESTS_OPEN) {
            None => Some(PerformActionError::NotInWar),
            // Everybody else may attack a camp, the defenders above all.
            Some(side) if self.camp.is_some() => (self.camp.as_ref().is_some_and(|camp| camp.side == side)
                || !self.stands())
            .then_some(PerformActionError::InvalidTarget),
            Some(DEFENDERS) => Some(PerformActionError::OwnStructure),
            // The client takes neither as a target (0087FD42).
            Some(_) if self.state & (STRUCTURE_DESTROYED | STRUCTURE_OPEN) != 0 => {
                Some(PerformActionError::InvalidTarget)
            },
            Some(_) => match self.seal {
                Seal::Broken => None,
                Seal::Breaking => Some(PerformActionError::SealHolds),
                Seal::Towers => Some(PerformActionError::TowersStand),
            },
        }
    }

    /// Towers and hearts are about 134 units wide, and the client stops at their
    /// foot. A swing has to reach them from there.
    pub(crate) fn bulk(&self) -> f32 {
        match (self.kind, &self.door) {
            (Kind::Gate | Kind::Barricade | Kind::Camp, Some(_)) => 0.,
            (Kind::Gate, None) => 10.,
            // Column 71 of the character data is 130.
            (Kind::Camp, _) => 65.,
            _ => 67.,
        }
    }

    /// Where somebody at `from` hits it. Gates and camps are wide, so their edges count.
    /// `at` is the place of the structure.
    pub(crate) fn aim(&self, from: &Position, at: &Position) -> GlobalLocation {
        self.door.as_ref().map_or_else(|| at.location(), |door| door.nearest(from.location()))
    }

    /// Whether somebody may hit it now, and otherwise the text for them.
    pub(crate) fn attack(
        &self,
        contests: Option<&Contests>,
        skill: Option<&RefSkillData>,
    ) -> Result<(), PerformActionError> {
        // Help row 83: only basic attacks take HP.
        if skill.is_some_and(|skill| !is_plain_blow(skill)) {
            return Err(PerformActionError::InvalidTarget);
        }
        let side = contests.and_then(|contests| contests.side(ContestKind::Fortress, self.fortress.into()));
        self.refusal(side).map_or(Ok(()), Err)
    }
}

#[derive(Bundle)]
pub(super) struct StructureBundle {
    pub(super) structure: Structure,
    pub(super) entity: GameEntity,
    pub(super) health: Health,
    pub(super) position: Position,
    visibility: Visibility,
    agent: Agent,
    queue: AgentStateQueue,
    movement: MovementState,
    damage: DamageReceiver,
    status: ActiveStatusEffects,
}

impl StructureBundle {
    pub(super) fn new(place: &Place, ref_id: u32, unique_id: u32, health: Health) -> Self {
        Self {
            structure: Structure {
                fortress: place.fortress,
                id: place.id,
                kind: place.kind,
                state: if health.is_dead() { STRUCTURE_DESTROYED } else { 0 },
                seal: if place.kind == Kind::Heart { Seal::Towers } else { Seal::Broken },
                heading: place.heading,
                door: place.door(),
                camp: None,
            },
            entity: GameEntity { unique_id, ref_id },
            health,
            position: place.stand(),
            visibility: Visibility::with_radius(500.),
            agent: Agent::default(),
            queue: AgentStateQueue::default(),
            movement: MovementState::default_monster(),
            damage: DamageReceiver::default(),
            status: ActiveStatusEffects::default(),
        }
    }
}

/// Puts up one structure with the seal broken.
#[cfg(test)]
pub(crate) fn raise_for_test(world: &mut World, fortress: u32, id: u32, unique_id: u32) -> Entity {
    let place = places(fortress).find(|place| place.id == id).unwrap();
    world.spawn(StructureBundle::new(place, place.ref_id, unique_id, Health::new(1_000))).id()
}

/// All structures of a fortress, closed. Without `whole` they have the health
/// that the last war left them.
pub(super) fn raise(fortress: u32, works: &Works, whole: bool, ids: &mut EntityIdPool, commands: &mut Commands) {
    for place in places(fortress).filter(|place| !place.kind.is_put_up()) {
        let Stored { ref_id, missing, .. } = stored(works, place);
        let Some(full) = health(ref_id) else {
            tracing::error!(structure = place.id, "The files do not know this structure");
            continue;
        };
        let id = ids.request_id().expect("Should have ID available for structure");
        let mut health = Health::new(full);
        if !whole {
            // A war without a heart would have no end.
            let least = u32::from(place.kind == Kind::Heart);
            health.current_health = full.saturating_sub(missing).max(least);
        }
        commands.spawn(StructureBundle::new(place, ref_id, id, health));
    }
}

#[cfg(not(test))]
pub(super) fn health(ref_id: u32) -> Option<u32> {
    crate::world::WorldData::characters().find_id(ref_id).map(|reference| reference.hp)
}

/// Most tests have no game data.
#[cfg(test)]
pub(super) fn health(ref_id: u32) -> Option<u32> {
    (ref_id != 0).then_some(1_000)
}

pub(super) fn row(structure: &Structure, entity: &GameEntity, health: &Health) -> StructureRow {
    StructureRow {
        structure: structure.id,
        ref_id: entity.ref_id,
        health: health.current_health,
        state: structure.state,
        guild: structure.camp.as_ref().map(|camp| camp.name.clone()),
    }
}

/// The squares for camps. For the client they are zones of kind 1 (column 4 of `eventzonedata.txt`),
/// which let nobody in at any time (00D8A400). All 34 are in its walking mesh at these places.
pub(crate) fn camp_places() -> Vec<Door> {
    super::catalog::FORTRESSES
        .iter()
        .flat_map(|fortress| places(fortress.id))
        .filter(|place| place.kind == Kind::Camp)
        .filter_map(Place::door)
        .collect()
}

/// Closes the gates and the barricades for the movement on the server. The places of camps are always
/// closed. Hearts and towers are no obstacle here, although the client stops at them.
pub(super) fn doors(structures: Query<&Structure>, mut navmesh: ResMut<Navmesh>, mut closed: Local<Vec<u32>>) {
    let shut = |structure: &&Structure| {
        matches!(structure.kind, Kind::Gate | Kind::Barricade) && structure.state & (STRUCTURE_DESTROYED | STRUCTURE_OPEN) == 0
    };
    let mut now: Vec<_> = structures.iter().filter(shut).collect();
    now.sort_unstable_by_key(|gate| gate.id);
    let ids: Vec<_> = now.iter().map(|gate| gate.id).collect();
    if *closed != ids {
        navmesh.close(crate::ext::Gates::Fortress, now.iter().filter_map(|gate| gate.door.clone()).collect());
        *closed = ids;
    }
}

/// The gate next to this pulley. No table joins them.
pub(super) fn gate_near(pulley: &Position, fortress: u32) -> Option<u32> {
    places(fortress)
        .filter(|place| place.kind == Kind::Gate)
        .map(|place| (place.stand().distance_to(pulley), place.id))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
