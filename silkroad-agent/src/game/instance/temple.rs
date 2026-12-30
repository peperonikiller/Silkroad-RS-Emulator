//! The temple of Jupiter: the Hall of Worship and the Zealots Hideout, each in three
//! difficulties, with copies like those of the Pharaoh's Tomb. See docs/systems/jupiter-temple.md.
use super::data::Arena;
use super::door::Door;
use super::tomb::{Area, Depth};
use super::Instances;
use crate::comp::monster::Monster;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::event::{EntityDeath, SpawnMonster};
use crate::ext::{EntityIdPool, Navmesh};
use crate::game::recovery::ReturnGate;
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::type_id::{ObjectEntity, ObjectNonPlayer, ObjectType};
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalPosition, Heading, LocalPosition};
use std::collections::HashMap;

/// GATE_JUPITER_FIELD_TO_JUPITER, the building in the field of Jupiter.
pub(super) const GATE: u16 = 209;

pub(super) const ENTRANCE_REGION: u16 = 32236;
const EARTH_ROOM: u16 = 0x8013;
const YUNO_ROOM: u16 = 0x8014;
const JUPITER_ROOM: u16 = 0x8015;
const HIDEOUT: u16 = 0x8016;

/// refregion.txt, area JUPITER_A, and the rooms of the bosses from JUPITER_B.
const HALL_REGIONS: [u16; 12] =
    [31723, 31724, 31725, 31979, 31980, 31981, 32235, ENTRANCE_REGION, 32237, EARTH_ROOM, YUNO_ROOM, JUPITER_ROOM];

const THE_EARTH_1: u32 = 38635;
const THE_EARTH_2: u32 = 38636;
const YUNO: u32 = 38637;
const JUPITER: u32 = 38638;
const BABILION: u32 = 38641;
pub(super) const BAAL: u32 = 38642;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tier {
    Beginner,
    Intermediate,
    Advanced,
}

/// The monsters of the advanced copies, without MOB_JUPITER_. In the client data they stand on the
/// same ground as those of the other two. The beginner has the codes that end in _CLONE. Of each
/// remaining pair the stronger one belongs here: LEVEL_MINIMUM_NUM is 111 and 113 in the hall, 116
/// and 118 in the hideout.
const ADVANCED: [&str; 28] = [
    "IMMOTAL_PROTECTION", "IMMOTAL_GUARD", "IMMOTAL_WATCH", "ASHERAH_LION", "ANATU_LION", "DESPAIR_MINO",
    "IMMOTAL_GRIFFIN_GUARD", "IMMOTAL_GRIFFIN_CONQUEROR", "IMMOTAL_GRIFFIN", "THE_EARTH2", "YUNO", "JUPITER",
    "HELL_FANATICISM", "DESPAIR_FANATICISM", "PAIN_FANATICISM", "BAAL_DEVILDOG", "BAAL_WATCHDOG", "DEVIL_HELL",
    "BLOOD_WITCH", "CHARM_WITCH", "METAMORPHOSIS_FANATICISM", "TRANSFORMATION_FANATICISM", "DESIRE_WATCH",
    "NIGHTMARE_SERPENT", "FEAR_SERPENT", "DARK_DOG2", "BABILION", "BAAL",
];

const PREFIX: &str = "MOB_JUPITER_";
const BEGINNER: &str = "_CLONE";

impl Tier {
    /// Whether this monster stands in the copies of this difficulty.
    pub(super) fn has(&self, code: &str) -> bool {
        let Some(name) = code.strip_prefix(PREFIX) else { return false };
        *self == match name {
            _ if name.ends_with(BEGINNER) => Self::Beginner,
            _ if ADVANCED.contains(&name) => Self::Advanced,
            _ => Self::Intermediate,
        }
    }

    /// The beginner has no bosses.
    pub(super) fn is_quiet(&self) -> bool {
        *self == Self::Beginner
    }
}

const fn part(name: &'static str, gate: u16, lowest: u8, depth: Depth) -> Arena {
    Arena {
        name, gate, manager: 0, party: true, levels: (lowest, u8::MAX), tomb: Some(depth), trial: None, hole: None, vault: None,
        scene: None, shadows: false,
    }
}

const fn depth(
    tier: Tier, world: u16, region: u16, arrival: Vector3<f32>, regions: &'static [u16], exits: &'static [(u16, u32)],
) -> Depth {
    let beginner = matches!(tier, Tier::Beginner);
    Depth {
        world, region, arrival, area: Area::Regions(regions), exits, front: GATE,
        entries: if beginner { 4 } else { 3 },
        warnings: super::keep::BATTLEFIELD_WARNINGS,
        copies: if beginner { 300 } else { 100 },
        alone: beginner, named: !beginner, tier: Some(tier),
    }
}

/// teleportdata.txt, teleportlink.txt, teleportbuilding.txt, gameworlddata.txt and
/// gameworldconfigdata.txt of Media.pk2. The advanced hideout is entered through gate 214, the only
/// one of its gates that the building in the field links to.
pub(super) static PARTS: [Arena; 6] = [
    part("worship-beginner", 220, 1,
        depth(Tier::Beginner, 93, ENTRANCE_REGION, Vector3::new(950., 880., 900.), &HALL_REGIONS, &[(220, 38740)])),
    part("worship-intermediate", 210, 111,
        depth(Tier::Intermediate, 86, ENTRANCE_REGION, Vector3::new(950., 880., 900.), &HALL_REGIONS, &[(210, 38730)])),
    part("worship-advanced", 211, 113,
        depth(Tier::Advanced, 88, ENTRANCE_REGION, Vector3::new(830., 880., 900.), &HALL_REGIONS, &[(211, 38731)])),
    part("hideout-beginner", 221, 1,
        depth(Tier::Beginner, 94, HIDEOUT, Vector3::new(-2., 1., -137.), &[HIDEOUT],
            &[(221, 38741), (222, 38742), (223, 38743), (224, 38744)])),
    part("hideout-intermediate", 212, 116,
        depth(Tier::Intermediate, 87, HIDEOUT, Vector3::new(-2., 1., -137.), &[HIDEOUT],
            &[(212, 38732), (215, 38735), (216, 38736), (217, 38737)])),
    part("hideout-advanced", 214, 118,
        depth(Tier::Advanced, 89, HIDEOUT, Vector3::new(1080., 1., 630.), &[HIDEOUT],
            &[(213, 38733), (214, 38734), (218, 38738), (219, 38739)])),
];

pub(super) fn parts() -> impl Iterator<Item = &'static Depth> {
    PARTS.iter().filter_map(|arena| arena.tomb.as_ref())
}

/// Whether this region is only there in copies.
pub(crate) fn in_temple(region: Region) -> bool {
    parts().any(|depth| depth.holds(region))
}

/// PARTYMONSTER_SPAWN is only on for the beginner, whose monsters stand nowhere else.
pub(crate) fn has_party_monsters(monster: &RefCharacterData) -> bool {
    Tier::Beginner.has(monster.code())
}

pub(super) fn is_person(model: &RefCharacterData) -> bool {
    model.common.service
        && matches!(
            ObjectType::from_type_id(&model.common.type_id),
            Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::NPC(_))))
        )
}

/// Leads on to a room of a boss as soon as somebody walks into it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Passage {
    room: u16,
}

/// A building with a passage, or another gate out.
#[derive(Clone, Copy)]
pub(super) struct Portal {
    building: u32,
    pub(super) place: GlobalPosition,
    way: Way,
}

#[derive(Clone, Copy)]
enum Way {
    On(Passage),
    Out(u16),
}

/// The building of gate 211. All portals of the temple look the same.
const PASSAGE_BUILDING: u32 = 38731;
/// The altar at the end of the Hall of Worship. The mesh has an event zone without a name here. "You
/// can find her when you go through the portal next to the altar" (quest 930).
const ALTAR: (u16, Vector3<f32>) = (31980, Vector3::new(910., 1116., 520.));
/// Local choices: the data has no gates for the three rooms, which are all built alike. The boss
/// stands at one end and the players arrive at the other. The portal appears behind the boss.
const ARRIVAL: Vector3<f32> = Vector3::new(955., -134., 1200.);
const BEHIND: Vector3<f32> = Vector3::new(955., -134., 790.);
/// How near a player walks to be taken along, squared like every gap. Local choice.
const REACH: f32 = 40. * 40.;

fn place(region: u16, at: Vector3<f32>) -> GlobalPosition {
    LocalPosition(region.into(), at).to_global()
}

impl Portal {
    pub(super) fn bundle(&self, unique_id: u32, there: Position) -> (GameEntity, Position, ReturnGate, Passage) {
        // Room 0 is no passage. Its gate has the menu of the client.
        let (teleport_id, passage) = match self.way {
            Way::On(passage) => (0, passage),
            Way::Out(gate) => (gate, Passage { room: 0 }),
        };
        (GameEntity { ref_id: self.building, unique_id }, there, ReturnGate { teleport_id, has_tax: false }, passage)
    }

    #[cfg(test)]
    pub(super) fn for_test() -> Self {
        Self::on(place(ALTAR.0, ALTAR.1), EARTH_ROOM)
    }

    fn on(from: GlobalPosition, room: u16) -> Self {
        Self { building: PASSAGE_BUILDING, place: from, way: Way::On(Passage { room }) }
    }
}

impl Tier {
    /// The portal at the altar. It is there from the start.
    pub(super) fn first_portal(&self, navmesh: &Navmesh, depth: &Depth) -> Result<Option<Portal>, String> {
        if self.is_quiet() || !depth.holds(EARTH_ROOM.into()) {
            return Ok(None);
        }
        for room in [EARTH_ROOM, YUNO_ROOM, JUPITER_ROOM] {
            if [ARRIVAL, BEHIND].iter().any(|&at| navmesh.dungeon_floor(place(room, at)).is_none()) {
                return Err("a room of a boss is not loaded".into());
            }
        }
        Ok(Some(Portal::on(place(ALTAR.0, ALTAR.1), EARTH_ROOM)))
    }
}

/// What appears when this boss falls. The client has a text for each of these portals
/// (UIIT_STT_JUPITER_A_009 to 012).
fn after(boss: u32) -> Option<Portal> {
    let out = |room, gate, building| Portal { building, place: place(room, BEHIND), way: Way::Out(gate) };
    Some(match boss {
        THE_EARTH_1 => out(EARTH_ROOM, 210, 38730),
        THE_EARTH_2 => Portal::on(place(EARTH_ROOM, BEHIND), YUNO_ROOM),
        YUNO => Portal::on(place(YUNO_ROOM, BEHIND), JUPITER_ROOM),
        JUPITER => out(JUPITER_ROOM, 211, 38731),
        _ => return None,
    })
}

pub(super) fn fall(
    mut deaths: MessageReader<EntityDeath>,
    dead: Query<&Position, With<Monster>>,
    instances: Res<Instances>,
    mut ids: ResMut<EntityIdPool>,
    mut spawns: MessageWriter<SpawnMonster>,
    mut commands: Commands,
) {
    for death in deaths.read() {
        let boss = death.died.1.ref_id;
        let portal = after(boss);
        if portal.is_none() && boss != BABILION {
            continue;
        }
        let Ok(here) = dead.get(death.died.0) else { continue };
        let Some(copy) = instances.copies.get(&here.copy_number()) else { continue };
        if copy.arena.tomb.as_ref().is_none_or(|depth| depth.tier.is_none()) {
            continue;
        }
        if let Some(portal) = portal {
            let Some(unique_id) = ids.request_id() else { continue };
            commands.spawn(portal.bundle(unique_id, here.beside(portal.place, Heading(0.))));
            continue;
        }
        let ground = instances.tombs.as_ref().and_then(|tombs| tombs.get(&copy.arena.gate));
        for &(ref_id, place) in ground.iter().flat_map(|ground| &ground.gods).filter(|god| god.0 == BAAL) {
            spawns.write(SpawnMonster {
                ref_id, location: place.to_location(), beside: Some(here.beside(place, Heading(0.))), spawner: None, rarity: None,
            });
        }
    }
}

/// Takes whoever walks into a passage to the next room. Whoever stands there when it appears, or
/// arrives in one, has to leave it first, as in the caves.
pub(super) fn pass(
    passages: Query<(Entity, Ref<Passage>, &Position)>, mut known: Local<HashMap<Entity, Option<Entity>>>, mut door: Door,
) {
    let before = std::mem::take(&mut *known);
    if passages.is_empty() {
        return;
    }
    let mut leaving = Vec::new();
    for row in door.players.iter().filter(|row| row.position.copy_number() != 0 && !row.recovering) {
        let near = passages.iter().find(|(_, passage, place)| passage.room != 0 && row.position.gap_to(place) < REACH);
        known.insert(row.entity, near.as_ref().map(|near| near.0));
        let Some((passage, way, _)) = near else { continue };
        let walked_in = before.get(&row.entity).is_some_and(|old| *old != Some(passage)) && !way.is_added();
        if walked_in && !row.health.is_dead() && !row.bag.busy() {
            leaving.push((row.entity, place(way.room, ARRIVAL)));
        }
    }
    for (player, arrival) in leaving {
        door.teleport(player, false, |here| here.beside(arrival, here.rotation()), |_| {});
    }
}
