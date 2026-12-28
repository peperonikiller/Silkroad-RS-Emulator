//! The Pharaoh's Tomb: three depths, each with copies for one party.
//! See docs/systems/pharaoh-tomb.md.
use super::data::{Arena, DungeonConfig, LONGEST_MINUTES};
use super::Instances;
use crate::comp::pos::Position;
use crate::comp::spawner::Spawner;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::event::SpawnMonster;
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::game::recovery::ReturnGate;
use crate::world::monster_data::{nest_key, nest_rules, NestRules};
use crate::world::spawning::is_nest;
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

/// What the game data says about one of the three copies' maps.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::game) struct Depth {
    /// Its number in gameworlddata.txt.
    pub(super) world: u16,
    /// Where the party arrives. All three have the same place in their region.
    region: u16,
    /// refregion.txt, area Pharaoh_Novice, _Expert or _Master: regions from west to east and from
    /// south to north.
    west_to_east: RangeInclusive<u8>,
    south_to_north: RangeInclusive<u8>,
    /// The gates out, by reference in teleportdata.txt, and their buildings: next to the arrival
    /// and next to Osiris.
    pub(super) exits: [(u16, u32); 2],
}

const ENTRANCE: Vector3<f32> = Vector3::new(1559., 755., 1775.);

/// LEVEL_MINIMUM_NUM is 100 for all three.
const LEVELS: (u8, u8) = (100, u8::MAX);

const fn depth(name: &'static str, gate: u16, tomb: Depth) -> Arena {
    // No manager: the monsters stand there from the start, and the gates out are buildings.
    Arena { name, gate, manager: 0, party: true, levels: LEVELS, tomb: Some(tomb), trial: None, hole: None, vault: None, scene: None, shadows: false }
}

/// teleportdata.txt, teleportbuilding.txt, gameworlddata.txt, gameworldconfigdata.txt and
/// refregion.txt of Media.pk2.
pub(super) static DEPTHS: [Arena; 3] = [
    depth("novice", 165, Depth {
        world: 57, region: 29631, west_to_east: 191..=196, south_to_north: 113..=118,
        exits: [(165, 26987), (168, 26990)],
    }),
    depth("expert", 166, Depth {
        world: 58, region: 31423, west_to_east: 191..=197, south_to_north: 120..=125,
        exits: [(166, 26988), (169, 26991)],
    }),
    depth("master", 167, Depth {
        world: 59, region: 31410, west_to_east: 178..=184, south_to_north: 120..=125,
        exits: [(167, 26989), (170, 26992)],
    }),
];

fn depths() -> impl Iterator<Item = &'static Depth> {
    DEPTHS.iter().filter_map(|arena| arena.tomb.as_ref())
}

pub(super) fn one_depth(from: Region, to: Region) -> bool {
    depths().any(|depth| depth.holds(from) && depth.holds(to))
}

/// Whether this region is only there in copies.
pub(crate) fn in_tomb(region: Region) -> bool {
    depths().any(|depth| depth.holds(region))
}

/// The buildings that stand in the copies.
pub(crate) fn buildings() -> impl Iterator<Item = u32> {
    depths().flat_map(|depth| depth.exits).map(|(_, building)| building)
}

/// The five gods of each depth. There is one of each, and it does not come back.
pub(crate) fn is_god(spawn: &silkroad_data::npc_pos::NpcPosition, monster: &RefCharacterData) -> bool {
    in_tomb(spawn.region.into()) && monster.common.service && monster.rarity.kind() == EntityRarityType::Unique2
}

impl Depth {
    pub(super) fn holds(&self, region: Region) -> bool {
        !region.is_dungeon() && self.west_to_east.contains(&region.x()) && self.south_to_north.contains(&region.y())
    }

    pub(super) fn entrance(&self) -> Position {
        Position::new(LocalPosition(self.region.into(), ENTRANCE).to_global(), Heading::from(0u16))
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
}

impl Tomb {
    pub(super) fn read(depth: &Depth, lifetime: Duration, npcs: &NpcPositionList, navmesh: &Navmesh) -> Result<Self, String> {
        let reached = |region: Region| navmesh.has_region(region).then_some(()).ok_or("a part of its map is not loaded");
        reached(depth.region.into())?;
        let mut exits = Vec::new();
        for (gate, building) in depth.exits {
            let building = WorldData::gate_building(building).ok_or("a gate out is missing")?;
            reached(building.region)?;
            let place = Vector3::new(building.x as f32, building.y as f32, building.z as f32);
            exits.push((gate, building.common.ref_id, LocalPosition(building.region, place).to_global()));
        }
        let rules = nest_rules();
        let (mut nests, mut gods) = (Vec::new(), Vec::new());
        for spawn in npcs.iter().filter(|spawn| depth.holds(spawn.region.into())) {
            let Some(monster) = WorldData::characters().find_id(spawn.npc_id) else { continue };
            let place = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            if is_god(spawn, monster) {
                gods.push((monster.ref_id(), place));
            } else if is_nest(spawn, monster) {
                let key = nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                nests.push(Nest { monster, rules: rules.get(&key).copied(), place });
            }
        }
        if nests.is_empty() || gods.is_empty() {
            return Err("its monsters are not in the client data".into());
        }
        Ok(Self { lifetime, exits, nests, gods })
    }

    /// Puts everything into the copy of this position. None if no unique ID is left.
    pub(super) fn furnish(
        &self, anchor: Position, settings: &GameConfig, ids: &mut EntityIdPool, commands: &mut Commands,
    ) -> Option<()> {
        let mut free = Vec::new();
        for _ in &self.exits {
            free.push(ids.request_id()?);
        }
        let there = |place| anchor.beside(place, Heading(0.));
        for (&(teleport_id, ref_id, place), unique_id) in self.exits.iter().zip(free) {
            commands.spawn((
                GameEntity { ref_id, unique_id },
                there(place),
                ReturnGate { teleport_id, has_tax: false },
            ));
        }
        for nest in &self.nests {
            commands.spawn((Spawner::new(&settings.spawner, nest.monster, nest.rules), there(nest.place)));
        }
        for &(ref_id, place) in &self.gods {
            commands.write_message(SpawnMonster {
                ref_id, location: place.to_location(), beside: Some(there(place)), spawner: None, rarity: None,
            });
        }
        Some(())
    }
}

pub(super) fn lifetime(config: &DungeonConfig) -> Duration {
    let minutes = config.pharaoh_tomb.minutes;
    let allowed = minutes.clamp(1, LONGEST_MINUTES);
    if minutes != allowed {
        tracing::warn!(minutes, allowed, "The Pharaoh's Tomb cannot stay open for that long");
    }
    Duration::from_secs(allowed * 60)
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
    if let Some(npcs) = npcs.filter(|_| settings.systems.pharaoh_tomb) {
        let lifetime = lifetime(&settings.dungeons);
        for arena in &DEPTHS {
            let Some(depth) = &arena.tomb else { continue };
            match Tomb::read(depth, lifetime, &npcs, &navmesh) {
                Ok(tomb) => {
                    open.insert(arena.gate, Arc::new(tomb));
                },
                Err(reason) => tracing::warn!(name = arena.name, %reason, "The Pharaoh's Tomb stays closed"),
            }
        }
    }
    instances.tombs = Some(open);
}
