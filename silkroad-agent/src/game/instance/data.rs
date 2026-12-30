//! What the game data says about the battlefields, and the fights that the
//! owner fills in.
use crate::comp::exp::Leveled;
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use crate::world::WorldData;
use cgmath::Vector3;
use serde::Deserialize;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, LocalPosition};
use std::collections::BTreeMap;
use std::time::Duration;

/// One of the eight Battlefields of Infinity, which use the same map, one depth of the
/// Pharaoh's Tomb, one part of the Test Arena, which has no gate, or one part of the Forgotten
/// World, which has a gate for each Dimension Hole, or the fight of a quest for a party,
/// or a scene of a quest for one player.
#[derive(Debug, PartialEq)]
pub(crate) struct Arena {
    /// The name in the config file.
    pub(super) name: &'static str,
    /// Reference in teleportdata.txt, and what the client sends in 705A.
    pub(super) gate: u16,
    pub(super) manager: u32,
    pub(super) party: bool,
    pub(super) levels: (u8, u8),
    pub(super) tomb: Option<super::tomb::Depth>,
    pub(super) trial: Option<super::trial::Trial>,
    pub(super) hole: Option<super::forgotten::Hole>,
    pub(super) vault: Option<super::vault::Vault>,
    pub(super) scene: Option<super::scene::Scene>,
    /// The Dungeon of Vicious Shadows.
    pub(super) shadows: bool,
}

const fn arena(name: &'static str, gate: u16, manager: u32, party: bool, lowest: u8) -> Arena {
    Arena { name, gate, manager, party, levels: (lowest, lowest + 9), tomb: None, trial: None, hole: None, vault: None, scene: None, shadows: false }
}

/// teleportdata.txt and gameworldconfigdata.txt of Media.pk2. The limit is
/// about the highest level that a character ever had.
pub(super) static ARENAS: [Arena; 8] = [
    arena("solo-75", 228, 40419, false, 71),
    arena("solo-85", 229, 40420, false, 81),
    arena("party-75", 230, 40421, true, 71),
    arena("party-85", 231, 40422, true, 81),
    arena("solo-95", 232, 40423, false, 91),
    arena("solo-105", 233, 40424, false, 101),
    arena("party-95", 234, 40425, true, 91),
    arena("party-105", 235, 40426, true, 101),
];

/// gameworldconfigdata.txt. For each battlefield and each depth of the tomb.
pub(super) const ENTRIES_PER_DAY: u8 = 2;
/// gameworlddata.txt.
pub(super) const MAX_COPIES: usize = 200;
const PARTY_SIZE: usize = 8;
const REGION: u16 = 27091;
const ENTRANCE: Vector3<f32> = Vector3::new(800., 800., 950.);

/// Gates that lead into the Dungeon of Vicious Shadows.
const SHADOWS: [u16; 2] = [super::shadows::PRIEST_GATE, 341];

/// A place that nobody may reach in the open world.
pub(crate) fn separate_copy(gate: u16) -> bool {
    Arena::of_gate(gate.into()).is_some() || SHADOWS.contains(&gate)
}

pub(crate) fn on_battlefield(position: &Position) -> bool {
    position.copy_number() != 0 && position.position().region().id() == REGION
}

impl Arena {
    pub(super) fn is_cave(&self) -> bool {
        self.manager == super::cave::EXIT
    }

    pub(super) fn of_gate(gate: u32) -> Option<&'static Self> {
        ARENAS.iter().chain(&super::tomb::DEPTHS).chain(&super::temple::PARTS).chain(&super::arabia::PARTS).chain([&super::shadows::DUNGEON]).find(|arena| u32::from(arena.gate) == gate)
    }

    pub(super) fn capacity(&self) -> usize {
        if let Some(hole) = &self.hole {
            return hole.players;
        }
        if self.party { PARTY_SIZE } else { 1 }
    }

    /// The battlefields ask for the highest level that a character ever had, the other
    /// dungeons for the one that it has (LEVEL_MINIMUM_NUM without MAX).
    pub(super) fn admits(&self, level: &Leveled) -> bool {
        let today = self.tomb.is_some() || self.hole.is_some() || self.shadows;
        let level = if today { level.current_level() } else { level.max_level_reached() };
        (self.levels.0..=self.levels.1).contains(&level)
    }

    pub(super) fn entrance(&self) -> Position {
        if self.is_cave() {
            return super::cave::entrance();
        }
        if self.shadows {
            return super::shadows::entrance();
        }
        if let Some(trial) = &self.trial {
            return trial.entrance();
        }
        if let Some(hole) = &self.hole {
            return hole.entrance();
        }
        if let Some(vault) = &self.vault {
            return vault.entrance();
        }
        if let Some(scene) = &self.scene {
            return scene.entrance();
        }
        self.tomb.as_ref().map_or_else(entrance, |depth| depth.entrance())
    }

    pub(super) fn holds(&self, position: &Position) -> bool {
        let region = position.position().region();
        if self.is_cave() {
            return super::cave::in_cave(region);
        }
        if self.shadows {
            return super::in_shadows(region);
        }
        if let Some(trial) = &self.trial {
            return trial.holds(region);
        }
        if let Some(hole) = &self.hole {
            return hole.holds(region);
        }
        if let Some(vault) = &self.vault {
            return vault.holds(region);
        }
        if let Some(scene) = &self.scene {
            return scene.holds(region);
        }
        self.tomb.as_ref().map_or(region.id() == REGION, |depth| depth.holds(region))
    }
}

pub(super) fn entrance() -> Position {
    Position::new(LocalPosition(Region::from(REGION), ENTRANCE).to_global(), Heading::from(0u16))
}

/// `[game.dungeons]`. `config-templates/battlefields.toml` has the fights that the server starts with.
/// The tomb needs no entry.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct DungeonConfig {
    pub(crate) battlefields: BTreeMap<String, FightConfig>,
    pub(crate) pharaoh_tomb: TombConfig,
    pub(crate) jupiter_temple: TombConfig,
    pub(crate) arabia_dungeon: TombConfig,
    pub(crate) test_arena: super::trial::TestArenaConfig,
    pub(crate) forgotten_world: super::forgotten::ForgottenConfig,
    pub(crate) cave_of_discipline: super::cave::CaveConfig,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct TombConfig {
    /// How long a copy stays open.
    pub(crate) minutes: u64,
}

impl Default for TombConfig {
    /// Local choice. The data has warnings before the end, but not the time itself.
    fn default() -> Self {
        Self { minutes: 120 }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct FightConfig {
    #[serde(default = "an_hour")]
    pub(crate) minutes: u64,
    pub(crate) waves: Vec<WaveConfig>,
    /// The data has the stones, but not their places. Without a place there is none.
    #[serde(default)]
    pub(crate) morph_stones: Vec<StoneConfig>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct StoneConfig {
    pub(crate) code: String,
    pub(crate) x: f32,
    pub(crate) z: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct WaveConfig {
    /// The next wave comes after this time, or when nothing of this one lives.
    pub(crate) seconds: u64,
    pub(crate) monsters: Vec<GroupConfig>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct GroupConfig {
    pub(crate) code: String,
    pub(crate) count: usize,
    pub(crate) x: f32,
    pub(crate) z: f32,
}

/// Local choice. The data has no time limit for the battlefields.
fn an_hour() -> u64 {
    60
}

/// Local limits, so that a slip in the config file cannot flood the server.
pub(super) const LONGEST_MINUTES: u64 = 180;
const MOST_WAVES: usize = 50;
const MOST_MONSTERS: usize = 100;
const MOST_STONES: usize = 8;

pub(super) struct Fight {
    pub(super) lifetime: Duration,
    pub(super) waves: Vec<Wave>,
    /// Every monster of all waves, for the reward.
    pub(super) prey: Vec<&'static RefCharacterData>,
    /// Reference and place of each Morph Stone.
    pub(super) morph_stones: Vec<(u32, GlobalPosition)>,
    pub(super) stone: Stone,
}

/// The Guardian Stone of one battlefield.
#[derive(Clone, Copy)]
pub(super) struct Stone {
    pub(super) ref_id: u32,
    pub(super) health: u32,
    pub(super) place: GlobalPosition,
}

/// Local choice: the middle of the round picture on the floor. The data names no place.
const STONE: (f32, f32) = (730., 960.);

/// `solo-75` has the name without a level. The other seven name their battlefield.
fn stone(name: &str, navmesh: &Navmesh) -> Result<Stone, String> {
    let mut code = "STRUCTURE_MUHAN_DEFENCE_TOWER".to_owned();
    if name != "solo-75" {
        code = format!("{code}_{}", name.replace('-', "_").to_uppercase());
    }
    let reference = WorldData::characters().find_code(&code).filter(|model| model.hp > 0)
        .ok_or_else(|| format!("the files have no {code}"))?;
    let place = LocalPosition(Region::from(REGION), Vector3::new(STONE.0, 0., STONE.1)).to_global();
    let height = navmesh.walkable_height(place.to_location()).ok_or("the Guardian Stone has no ground")?;
    Ok(Stone { ref_id: reference.ref_id(), health: reference.hp, place: place.to_location().with_y(height) })
}

pub(super) struct Wave {
    pub(super) time: Duration,
    /// Reference and place of every single monster.
    pub(super) monsters: Vec<(u32, GlobalLocation)>,
}

impl Fight {
    pub(super) fn read(name: &str, config: &FightConfig, navmesh: &Navmesh) -> Result<Self, String> {
        if !(1..=LONGEST_MINUTES).contains(&config.minutes) {
            return Err(format!("minutes must be 1 to {LONGEST_MINUTES}"));
        }
        if !(1..=MOST_WAVES).contains(&config.waves.len()) {
            return Err(format!("it needs 1 to {MOST_WAVES} waves"));
        }
        let waves = config.waves.iter().map(|wave| Wave::read(wave, navmesh)).collect::<Result<Vec<_>, _>>()?;
        let characters = WorldData::characters();
        let prey = waves.iter().flat_map(|wave| &wave.monsters).filter_map(|&(id, _)| characters.find_id(id)).collect();
        if config.morph_stones.len() > MOST_STONES {
            return Err(format!("it has at most {MOST_STONES} Morph Stones"));
        }
        // `solo-75` has the stones NPC_MUHAN_CHANGE_SOLO_75_A and _B. The skills fit its levels.
        let family = format!("NPC_MUHAN_CHANGE_{}_", name.replace('-', "_").to_uppercase());
        let morph_stones = config.morph_stones.iter().map(|stone| {
            let reference = WorldData::characters().find_code(&stone.code)
                .filter(|model| model.common.id.starts_with(&family))
                .ok_or_else(|| format!("{} is no Morph Stone of {name}", stone.code))?;
            let place = LocalPosition(Region::from(REGION), Vector3::new(stone.x, 0., stone.z)).to_global();
            let height = navmesh.walkable_height(place.to_location()).filter(|_| place.region().id() == REGION)
                .ok_or_else(|| format!("nothing can stand at {}, {}", stone.x, stone.z))?;
            Ok((reference.ref_id(), place.to_location().with_y(height)))
        }).collect::<Result<_, String>>()?;
        let stone = stone(name, navmesh)?;
        Ok(Self { lifetime: Duration::from_secs(config.minutes * 60), waves, prey, morph_stones, stone })
    }
}

impl Wave {
    fn read(config: &WaveConfig, navmesh: &Navmesh) -> Result<Self, String> {
        let amount = config.monsters.iter().fold(0usize, |sum, group| sum.saturating_add(group.count));
        if !(1..=MOST_MONSTERS).contains(&amount) || !(1..=LONGEST_MINUTES * 60).contains(&config.seconds) {
            return Err(format!("a wave needs seconds and 1 to {MOST_MONSTERS} monsters"));
        }
        let mut monsters = Vec::with_capacity(amount);
        for group in &config.monsters {
            let reference = WorldData::characters()
                .find_code(&group.code)
                .filter(|model| model.common.service && model.common.id.starts_with("MOB_") && model.hp > 0)
                // Its appearance and death would be announced to the whole server.
                .filter(|model| model.rarity.kind() != EntityRarityType::Unique)
                .ok_or_else(|| format!("{} is no usable monster", group.code))?;
            let place = LocalPosition(Region::from(REGION), Vector3::new(group.x, 0., group.z)).to_global();
            if place.region().id() != REGION || navmesh.walkable_height(place.to_location()).is_none() {
                return Err(format!("nothing can stand at {}, {}", group.x, group.z));
            }
            monsters.extend(std::iter::repeat_n((reference.ref_id(), place.to_location()), group.count));
        }
        Ok(Self { time: Duration::from_secs(config.seconds), monsters })
    }
}

/// Only complete fights. Everything else stays closed and is named in the log.
pub(super) fn fights(config: &DungeonConfig, navmesh: &Navmesh) -> BTreeMap<u16, Fight> {
    let mut open = BTreeMap::new();
    for (name, fight) in &config.battlefields {
        let arena = ARENAS.iter().find(|arena| arena.name == name);
        match arena.ok_or_else(|| "there is no such battlefield".to_owned()).and_then(|arena| {
            Fight::read(name, fight, navmesh).map(|fight| (arena.gate, fight))
        }) {
            Ok((gate, fight)) => {
                open.insert(gate, fight);
            },
            Err(reason) => tracing::warn!(%name, %reason, "Battlefield stays closed"),
        }
    }
    open
}
