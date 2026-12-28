//! The Egypt temple: the ways to its shrines, the points of the two unions of jobs
//! and the periods in which one of them may enter. See docs/systems/egypt-temple.md.
use crate::comp::npc::NPC;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::ext::NpcPositionList;
use crate::game::events::schedule::Schedule;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use serde::Deserialize;
use silkroad_agent_persistence::TemplePoints;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalPosition};
use silkroad_navmesh::GlobalNavmesh;
use silkroad_protocol::egypt_temple::{
    TemplePointsRefresh, TemplePointsRequest, NPC_MENU_BIT_TEMPLE_POINTS, SETH_GATE_BUILDING, SHRINE_GATE_BUILDING,
};
use silkroad_protocol::world::{GateTravel, JobType};
use std::collections::HashMap;

mod gates;
mod kills;
mod news;
mod season;
mod store;
#[cfg(test)]
mod tests;

pub(crate) use gates::{Board, Entrance};
#[cfg(test)]
pub(crate) use gates::Portal;
pub(crate) use kills::TempleKill;

/// LEVEL_MINIMUM_NUM of GROUP_TEMPLE_DEFAULT in gameworldconfigdata.txt. The quests name it too.
const LEVEL: u8 = 105;
const TEMPLE: u16 = 0x8010;
/// Selkis and Neith. The other two groups have periods, and are numbered as in 300C.
const ALWAYS: usize = 2;
/// The agents of the hunters and of the thieves, and Mansuana for both. The client data does not
/// say who has the entry for the points.
const AGENTS: [(u32, Option<JobType>); 3] = [(26770, Some(JobType::Hunter)), (26769, Some(JobType::Thief)), (26773, None)];
const HAROERIS: u32 = 26681;

type Spot = (u16, [f32; 3]);

/// Rows of gameworldconfigdata.txt: ENTER_GATE, ENTER, LEAVE_GATE and LEAVE.
#[derive(Debug)]
struct Shrine {
    region: u16,
    group: usize,
    /// Its name in textzonename.txt.
    name: &'static str,
    gate: Spot,
    arrival: Spot,
    way_out: Spot,
    outside: Spot,
    /// The most players of a copy in gameworlddata.txt. There may be five copies. This server has one.
    most: usize,
}

const HAROERIS_REGION: u16 = 0x800E;

static SHRINES: [Shrine; 6] = [
    Shrine {
        region: 0x800A, group: ALWAYS, name: "SN_ZONE_21835_3", most: 500,
        gate: (TEMPLE, [-8049., 41., 1861.]), arrival: (0x800A, [-8052., 32., 2344.]),
        way_out: (0x800A, [-8064., 58., 2150.]), outside: (TEMPLE, [-8062., 41., 1803.]),
    },
    Shrine {
        region: 0x800B, group: ALWAYS, name: "SN_ZONE_21835_5", most: 500,
        gate: (TEMPLE, [-3085., 67., 3489.]), arrival: (0x800B, [-3630., 58., 3482.]),
        way_out: (0x800B, [-3363., 58., 3486.]), outside: (TEMPLE, [-3047., 67., 3481.]),
    },
    Shrine {
        region: 0x800C, group: 0, name: "SN_ZONE_21837_2", most: 500,
        gate: (TEMPLE, [292., 41., -2018.]), arrival: (0x800C, [292., 31., -2438.]),
        way_out: (0x800C, [292., 58., -2249.]), outside: (TEMPLE, [289., 41., -1949.]),
    },
    Shrine {
        region: 0x800D, group: 0, name: "SN_ZONE_21836_2", most: 500,
        gate: (TEMPLE, [1472., 40., -955.]), arrival: (0x800D, [1926., 31., -952.]),
        way_out: (0x800D, [1720., 57., -963.]), outside: (TEMPLE, [1384., 41., -950.]),
    },
    Shrine {
        region: HAROERIS_REGION, group: 1, name: "SN_ZONE_21836_4", most: 500,
        gate: (TEMPLE, [7770., 112., 26.]), arrival: (HAROERIS_REGION, [8240., 102., 37.]),
        way_out: (HAROERIS_REGION, [7986., 128., 25.]), outside: (TEMPLE, [7696., 112., 26.]),
    },
    // The way in is inside the shrine of Haroeris.
    Shrine {
        region: 0x800F, group: 1, name: "SN_ZONE_21836_5", most: 32,
        gate: (HAROERIS_REGION, [9384., 102., 23.]), arrival: (0x800F, [4., -143., -815.]),
        way_out: (0x800F, [8., -143., -948.]), outside: (TEMPLE, [7696., 112., 26.]),
    },
];

/// FAILED_ENTER_WORLD of all shrines, for each union.
const SENT_AWAY: [(JobType, Spot); 2] =
    [(JobType::Hunter, (22347, [965., 49., 423.])), (JobType::Thief, (21067, [815., 20., 574.]))];

impl Shrine {
    fn at(region: Region) -> Option<&'static Self> {
        SHRINES.iter().find(|shrine| shrine.region == region.id())
    }

    fn building(&self) -> u32 {
        if self.region == 0x800F { SETH_GATE_BUILDING } else { SHRINE_GATE_BUILDING }
    }
}

fn position((region, [x, y, z]): Spot) -> Position {
    Position::new(LocalPosition(region.into(), cgmath::Vector3::new(x, y, z)).to_global(), Heading::from(0u16))
}

pub(crate) fn in_shrine(region: Region) -> bool {
    Shrine::at(region).is_some()
}

fn in_temple(region: Region) -> bool {
    region.id() == TEMPLE || in_shrine(region)
}

/// The buildings that this module puts up.
pub(crate) fn buildings() -> [u32; 2] {
    [SHRINE_GATE_BUILDING, SETH_GATE_BUILDING]
}

/// The shrines can be reached from wherever the temple can.
pub(crate) fn with_shrines<T: Copy>(mut ways: HashMap<Region, T>, navmesh: &GlobalNavmesh) -> HashMap<Region, T> {
    if let Some(&temple) = ways.get(&TEMPLE.into()) {
        let regions = SHRINES.iter().map(|shrine| Region::from(shrine.region));
        ways.extend(regions.filter(|region| navmesh.has_region(*region)).map(|region| (region, temple)));
    }
    ways
}

/// What the turn-in of this quest adds.
pub(crate) fn points_of(quest: u32) -> Option<TemplePoints> {
    let &(_, shrine_group, amount) = super::quest::TEMPLE_POINTS.iter().find(|row| row.0 == quest)?;
    Some(TemplePoints { shrine_group, union: super::quest::temple_union(quest)?, amount })
}

/// All times and lengths are local choices, because the client has none.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub(crate) struct TempleConfig {
    /// Anubis and Isis. No windows at all means never.
    pub(crate) anubis: Schedule,
    /// Haroeris and Seth.
    pub(crate) haroeris: Schedule,
    /// The points are compared when a period begins, and the ways in open this much later.
    pub(crate) gates_open_minutes: u16,
    /// Where Haroeris stands in its shrine (x, y, z), instead of its row in
    /// world-uniques-1696.tsv.
    pub(crate) haroeris_place: Option<[f32; 3]>,
}

impl Default for TempleConfig {
    fn default() -> Self {
        Self {
            anubis: Schedule::daily("15:00", "17:00").and("21:00", "23:00"),
            haroeris: Schedule::daily("17:00", "19:00").and("22:00", "24:00"),
            gates_open_minutes: 30,
            haroeris_place: None,
        }
    }
}

impl TempleConfig {
    fn schedule(&self, group: usize) -> &Schedule {
        if group == 0 { &self.anubis } else { &self.haroeris }
    }

    /// The client data has no place for Haroeris. The one in the table is a local choice.
    pub(crate) fn haroeris_spawn(&self) -> Option<NpcPosition> {
        let [x, y, z] = self.haroeris_place.or_else(|| {
            let mut rows = include_str!("../../../data/world-uniques-1696.tsv").lines().map(|line| line.split('\t'));
            let mut row = rows.find(|row| row.clone().next() == Some("26681"))?.skip(2).map(|axis| axis.parse().ok());
            Some([row.next()??, row.next()??, row.next()??])
        })?;
        Some(NpcPosition { npc_id: HAROERIS, region: HAROERIS_REGION, x, y, z })
    }

    /// The configured place as a row of world-uniques-1696.tsv, with the time of the other gods. It
    /// takes the place of the row there.
    pub(crate) fn haroeris_row(&self) -> Option<String> {
        self.haroeris_place?;
        let spawn = self.haroeris_spawn()?;
        Some(format!("{}\t{}\t{}\t{}\t{}\t10800\t10800", spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z))
    }
}

/// Without the switch nobody can begin the quests of the shrines. Whoever has one can still give it up.
pub(crate) fn enabled(settings: &GameConfig) -> bool {
    settings.systems.egypt_temple && settings.systems.jobs
}

pub(super) fn install(app: &mut App) {
    let on = |settings: Res<GameConfig>| enabled(&settings);
    app.init_resource::<season::Season>()
        .init_resource::<gates::Crowds>()
        .init_resource::<kills::Repeats>()
        .add_message::<PlayerInputEvent<GateTravel>>()
        .add_message::<PlayerInputEvent<TemplePointsRequest>>()
        .add_message::<PlayerInputEvent<TemplePointsRefresh>>()
        .add_message::<TempleKill>()
        .add_message::<crate::event::EntityDeath>()
        .add_systems(Startup, gates::place.run_if(on))
        .add_systems(
            Update,
            (
                (season::run, offer_points, news::answer, gates::travel).chain().run_if(on),
                // This one also empties the shrines without the switch.
                gates::people,
                (gates::boards, gates::protect).chain().run_if(on),
            )
                .chain()
                .after(super::recovery::begin_gate_travel)
                .after(super::damage::handle_damage),
        )
        .add_systems(Update, kills::credit.after(super::damage::handle_damage).run_if(on));
}

/// The entry for the points in the menus of the agents.
fn offer_points(mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    for (object, mut npc) in &mut npcs {
        if AGENTS.iter().any(|(agent, _)| *agent == object.ref_id) {
            npc.option_mask |= 1 << NPC_MENU_BIT_TEMPLE_POINTS;
        }
    }
}

/// Adds Haroeris to the places that the quests look at.
pub(crate) fn place_haroeris(settings: &GameConfig, npcs: &mut NpcPositionList, navmesh: &GlobalNavmesh) {
    let Some(spawn) = settings.egypt_temple.haroeris_spawn().filter(|_| enabled(settings)) else { return };
    if navmesh.dungeon(spawn.region.into()).is_some_and(|floors| floors.height(spawn.x, spawn.z, Some(spawn.y)).is_some()) {
        npcs.push(spawn);
    } else {
        warn!(spawn.x, spawn.y, spawn.z, "The place of Haroeris has no floor");
    }
}
