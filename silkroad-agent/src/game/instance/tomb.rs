//! The Pharaoh's Tomb: three depths, each with copies for one party. The temple of Jupiter is
//! built in the same way, see temple.rs. See docs/systems/pharaoh-tomb.md.
use super::data::{Arena, DungeonConfig, LONGEST_MINUTES};
use super::arabia;
use super::temple::{self, Tier};
use super::Instances;
use crate::agent::component::Agent;
use crate::comp::npc::NpcBundle;
use crate::comp::pos::Position;
use crate::comp::spawner::Spawner;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::event::SpawnMonster;
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::game::recovery::ReturnGate;
use crate::world::monster_data::{nest_key, nest_rules, NestRules};
use crate::world::spawning::{is_nest, npc_headings, npc_spawn_key, same_spot};
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalPosition, Heading, LocalPosition};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

/// GATE_TOMB_GATE_IN, the building in the Valley of Kings.
pub(crate) const TOMB_GATE: u16 = 164;

/// The regions of one part.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Area {
    /// From west to east and from south to north.
    Square(RangeInclusive<u8>, RangeInclusive<u8>),
    Regions(&'static [u16]),
}

/// What the game data says about one of the three copies' maps, or about one part of the temple
/// of Jupiter or of the dungeons in Arabia.
#[derive(Debug, PartialEq)]
pub(in crate::game) struct Depth {
    /// Its number in gameworlddata.txt.
    pub(super) world: u16,
    /// Where the party arrives.
    pub(super) region: u16,
    pub(super) arrival: Vector3<f32>,
    /// refregion.txt.
    pub(super) area: Area,
    /// The gates out, by reference in teleportdata.txt, and their buildings.
    pub(super) exits: &'static [(u16, u32)],
    /// The gate outside whose building leads here.
    pub(super) front: u16,
    /// ENTER_LIMIT_CONDITION_ENTRY_MAXIMUM_NUM.
    pub(super) entries: u8,
    /// GAMEWORLD_DISAPPEARANCE_TIME, in minutes.
    pub(super) warnings: &'static [u8],
    /// gameworlddata.txt.
    pub(super) copies: usize,
    /// ENTER_LIMIT_CONDITION_SOLO_N_PARTY: also without a party.
    pub(super) alone: bool,
    /// Whether the client has words for "Party master chooses %s difficulty" (00DA089E). It aborts
    /// for every other world.
    pub(super) named: bool,
    /// Only in the temple of Jupiter.
    pub(super) tier: Option<Tier>,
}

/// All three have the same place in their region.
const ENTRANCE: Vector3<f32> = Vector3::new(1559., 755., 1775.);

/// LEVEL_MINIMUM_NUM is 100 for all three.
const LEVELS: (u8, u8) = (100, u8::MAX);

const fn depth(name: &'static str, gate: u16, tomb: Depth) -> Arena {
    // No manager: the monsters stand there from the start, and the gates out are buildings.
    Arena { name, gate, manager: 0, party: true, levels: LEVELS, tomb: Some(tomb), trial: None, hole: None, vault: None, scene: None, shadows: false }
}

const fn pharaoh(
    world: u16, region: u16, west_to_east: RangeInclusive<u8>, south_to_north: RangeInclusive<u8>, exits: &'static [(u16, u32)],
) -> Depth {
    Depth {
        world, region, arrival: ENTRANCE, area: Area::Square(west_to_east, south_to_north), exits, front: TOMB_GATE,
        entries: super::data::ENTRIES_PER_DAY, warnings: super::keep::TOMB_WARNINGS, copies: super::data::MAX_COPIES,
        alone: false, named: true, tier: None,
    }
}

/// teleportdata.txt, teleportbuilding.txt, gameworlddata.txt, gameworldconfigdata.txt and
/// refregion.txt of Media.pk2.
pub(super) static DEPTHS: [Arena; 3] = [
    depth("novice", 165, pharaoh(57, 29631, 191..=196, 113..=118, &[(165, 26987), (168, 26990)])),
    depth("expert", 166, pharaoh(58, 31423, 191..=197, 120..=125, &[(166, 26988), (169, 26991)])),
    depth("master", 167, pharaoh(59, 31410, 178..=184, 120..=125, &[(167, 26989), (170, 26992)])),
];

fn depths() -> impl Iterator<Item = &'static Depth> {
    DEPTHS.iter().filter_map(|arena| arena.tomb.as_ref())
}

fn all_parts() -> impl Iterator<Item = &'static Depth> {
    depths().chain(temple::parts()).chain(arabia::parts())
}

pub(super) fn one_depth(from: Region, to: Region) -> bool {
    all_parts().any(|depth| depth.holds(from) && depth.holds(to))
}

/// Whether this region is only there in copies.
pub(crate) fn in_tomb(region: Region) -> bool {
    depths().any(|depth| depth.holds(region))
}

/// The gate outside of this part of the tomb, the temple of Jupiter or the dungeons in Arabia.
pub(crate) fn front_gate(region: Region) -> Option<u16> {
    all_parts().find(|depth| depth.holds(region)).map(|depth| depth.front)
}

/// The buildings that stand in the copies.
pub(crate) fn buildings() -> impl Iterator<Item = u32> {
    all_parts().flat_map(|depth| depth.exits).map(|&(_, building)| building)
}

/// The five gods of each depth, and the bosses in the temple of Jupiter and in Arabia. There is one of each, and
/// it does not come back.
pub(crate) fn is_god(spawn: &silkroad_data::npc_pos::NpcPosition, monster: &RefCharacterData) -> bool {
    let kind = monster.rarity.kind();
    monster.common.service
        && (in_tomb(spawn.region.into()) && kind == EntityRarityType::Unique2
            || (temple::in_temple(spawn.region.into()) || arabia::in_arabia_dungeon(spawn.region.into())) && matches!(kind, EntityRarityType::Unique | EntityRarityType::Unique2))
}

impl Depth {
    pub(super) fn holds(&self, region: Region) -> bool {
        match &self.area {
            Area::Square(west_to_east, south_to_north) => {
                !region.is_dungeon() && west_to_east.contains(&region.x()) && south_to_north.contains(&region.y())
            },
            Area::Regions(regions) => regions.contains(&region.id()),
        }
    }

    pub(super) fn entrance(&self) -> Position {
        Position::new(LocalPosition(self.region.into(), self.arrival).to_global(), Heading::from(0u16))
    }
}

pub(super) struct Nest {
    pub(super) monster: &'static RefCharacterData,
    rules: Option<NestRules>,
    pub(super) place: GlobalPosition,
}

/// Everything that stands in a new copy.
pub(super) struct Tomb {
    pub(super) lifetime: Duration,
    /// Gate, building and place.
    pub(super) exits: Vec<(u16, u32, GlobalPosition)>,
    pub(super) nests: Vec<Nest>,
    pub(super) gods: Vec<(u32, GlobalPosition)>,
    /// What comes when the first ones have fallen. Only in the hideout of Kalia.
    pub(super) later: Vec<(u32, GlobalPosition)>,
    /// People, with their headings.
    pub(super) people: Vec<(u32, GlobalPosition, u16, Agent)>,
    pub(super) passages: Vec<temple::Portal>,
}

impl Tomb {
    pub(super) fn read(depth: &Depth, lifetime: Duration, npcs: &NpcPositionList, navmesh: &Navmesh) -> Result<Self, String> {
        let reached = |region: Region| navmesh.has_region(region).then_some(()).ok_or("a part of its map is not loaded");
        reached(depth.region.into())?;
        let mut exits = Vec::new();
        for &(gate, building) in depth.exits {
            let building = WorldData::gate_building(building).ok_or("a gate out is missing")?;
            reached(building.region)?;
            let place = Vector3::new(building.x as f32, building.y as f32, building.z as f32);
            exits.push((gate, building.common.ref_id, LocalPosition(building.region, place).to_global()));
        }
        let rules = nest_rules();
        let headings = npc_headings();
        let (mut nests, mut gods, mut later, mut people) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut seen: Vec<&silkroad_data::npc_pos::NpcPosition> = Vec::new();
        for spawn in npcs.iter().filter(|spawn| depth.holds(spawn.region.into())) {
            let Some(monster) = WorldData::characters().find_id(spawn.npc_id) else { continue };
            let place = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            if let Some(tier) = &depth.tier {
                if temple::is_person(monster) {
                    if !seen.iter().any(|other| same_spot(other, spawn)) {
                        seen.push(spawn);
                        let key = npc_spawn_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                        let heading = headings.get(&key).copied().unwrap_or_default();
                        people.push((spawn.npc_id, place, heading, Agent::from_character_data(monster)));
                    }
                    continue;
                }
                if !tier.has(monster.code()) {
                    continue;
                }
            }
            let single = is_god(spawn, monster);
            if arabia::is_hideout(depth) && (single || is_nest(spawn, monster)) {
                let wave = if arabia::comes_with_kalia(spawn) { &mut later } else { &mut gods };
                wave.push((monster.ref_id(), place));
            } else if single {
                gods.push((monster.ref_id(), place));
            } else if is_nest(spawn, monster) {
                let key = nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                nests.push(Nest { monster, rules: rules.get(&key).copied(), place });
            }
        }
        let quiet = depth.tier.as_ref().is_some_and(Tier::is_quiet);
        let nested = !nests.is_empty() || !later.is_empty();
        if !nested || gods.is_empty() && !quiet {
            return Err("its monsters are not in the client data".into());
        }
        let passages = depth.tier.as_ref().map_or(Ok(None), |tier| tier.first_portal(navmesh, depth))?;
        Ok(Self { lifetime, exits, nests, gods, later, people, passages: passages.into_iter().collect() })
    }

    /// Puts everything into the copy of this position. None if no unique ID is left.
    pub(super) fn furnish(
        &self, anchor: Position, settings: &GameConfig, ids: &mut EntityIdPool, commands: &mut Commands,
    ) -> Option<()> {
        let mut free = Vec::new();
        for _ in 0..self.exits.len() + self.people.len() + self.passages.len() {
            free.push(ids.request_id()?);
        }
        let there = |place| anchor.beside(place, Heading(0.));
        let mut free = free.into_iter();
        for (&(teleport_id, ref_id, place), unique_id) in self.exits.iter().zip(&mut free) {
            commands.spawn((
                GameEntity { ref_id, unique_id },
                there(place),
                ReturnGate { teleport_id, has_tax: false },
            ));
        }
        for (&(ref_id, place, heading, agent), unique_id) in self.people.iter().zip(&mut free) {
            let code = WorldData::characters().find_id(ref_id).map_or("", |model| model.code());
            let mask = WorldData::compute_npc_option_mask(false, code);
            commands.spawn(NpcBundle::in_copy(unique_id, ref_id, heading, mask, agent, there(place)));
        }
        for (portal, unique_id) in self.passages.iter().zip(&mut free) {
            commands.spawn(portal.bundle(unique_id, there(portal.place)));
        }
        for nest in &self.nests {
            commands.spawn((Spawner::new(&settings.spawner, nest.monster, nest.rules), there(nest.place)));
        }
        // Baal comes when Babilion falls.
        for &(ref_id, place) in self.gods.iter().filter(|god| god.0 != temple::BAAL) {
            commands.write_message(SpawnMonster {
                ref_id, location: place.to_location(), beside: Some(there(place)), spawner: None, rarity: None,
            });
        }
        Some(())
    }
}

fn lifetime(name: &str, minutes: u64) -> Duration {
    let allowed = minutes.clamp(1, LONGEST_MINUTES);
    if minutes != allowed {
        tracing::warn!(name, minutes, allowed, "A copy cannot stay open for that long");
    }
    Duration::from_secs(allowed * 60)
}

pub(super) fn tomb_lifetime(config: &DungeonConfig) -> Duration {
    lifetime("pharaoh-tomb", config.pharaoh_tomb.minutes)
}

pub(super) fn prepare(
    mut instances: ResMut<Instances>,
    settings: Res<GameConfig>,
    navmesh: Res<Navmesh>,
    npcs: Option<Res<NpcPositionList>>,
) {
    if instances.tombs.is_some() {
        return;
    }
    let mut open = BTreeMap::new();
    if let Some(npcs) = npcs {
        let arabia = settings.systems.arabia_dungeon
            && arabia::parts().all(|depth| navmesh.has_region(depth.region.into()));
        let arabia = arabia.then(|| (&arabia::PARTS[..], lifetime("arabia-dungeon", settings.dungeons.arabia_dungeon.minutes)));
        let tomb = settings.systems.pharaoh_tomb.then(|| (&DEPTHS[..], tomb_lifetime(&settings.dungeons)));
        // Below its level the server does not load the temple, and says so elsewhere.
        let temple = settings.systems.jupiter_temple && navmesh.has_region(temple::ENTRANCE_REGION.into());
        let temple = temple.then(|| (&temple::PARTS[..], lifetime("jupiter-temple", settings.dungeons.jupiter_temple.minutes)));
        for (arena, lifetime) in tomb.into_iter().chain(temple).chain(arabia).flat_map(|(parts, time)| parts.iter().map(move |part| (part, time))) {
            let Some(depth) = &arena.tomb else { continue };
            match Tomb::read(depth, lifetime, &npcs, &navmesh) {
                Ok(tomb) => {
                    open.insert(arena.gate, Arc::new(tomb));
                },
                Err(reason) => tracing::warn!(name = arena.name, %reason, "A part of the tomb, the temple or Arabia stays closed"),
            }
        }
    }
    instances.tombs = Some(open);
}
