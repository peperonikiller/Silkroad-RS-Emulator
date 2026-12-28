//! Copies of a map for one player or party, and the calls into them (7519,
//! 751A, 751C and 751D): the Battlefield of Infinity, the Pharaoh's Tomb, the Test Arena and
//! the Forgotten World.
//! The number of a copy is part of `Position`, so nothing in one copy is near
//! anything in another. See docs/systems/dungeon-calls.md,
//! docs/systems/battlefield-of-infinity.md, docs/systems/pharaoh-tomb.md,
//! docs/systems/test-arena.md and docs/systems/forgotten-world.md.
use crate::comp::pos::Position;
use crate::comp::npc::NPC;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::ext::Navmesh;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use data::{Arena, Fight};
use silkroad_definitions::Region;
use silkroad_protocol::dungeon::{
    menu, BattlefieldRequest, CallAnswer, CallListRequest, CallRequest, LeaveDungeonRequest,
};
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::world::{GateTravel, GateTravelTarget};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

mod calls;
mod cave;
mod clicks;
mod data;
mod door;
mod entries;
mod fight;
mod forgotten;
mod keep;
mod tomb;
mod trial;
#[cfg(test)]
mod apart_tests;
#[cfg(test)]
mod tests;

pub(crate) use cave::{in_cave, CaveCall, CaveFee, Caves};
pub(crate) use clicks::{refuse, TombClicks};
pub(crate) use data::{separate_copy, DungeonConfig};
pub(crate) use forgotten::{claims_item_use, in_forgotten, HoleGate};
#[cfg(test)]
pub(crate) use forgotten::is_ruler;
pub(in crate::game) use forgotten::Reply as HoleReply;
pub(crate) use trial::{EnterTrial, TrialSurvived, Warded};
pub(crate) use tomb::{buildings, in_tomb, is_god, TOMB_GATE};

/// The arena manager in the towns (NPC_BATTLE_ARENA_MANAGER, gate 227).
const TOWN_MANAGER: u32 = 26790;

pub(super) fn install(app: &mut App) {
    let battlefields = |settings: Res<GameConfig>| settings.systems.battlefield_of_infinity;
    let entered = |settings: Res<GameConfig>| settings.systems.battlefield_of_infinity || settings.systems.pharaoh_tomb;
    let forgotten = |settings: Res<GameConfig>| settings.systems.forgotten_world;
    let trials = |settings: Res<GameConfig>| settings.systems.test_arena;
    let calls = |settings: Res<GameConfig>| settings.systems.dungeon_calls;
    let caves = |settings: Res<GameConfig>| settings.systems.fortress_war;
    app.init_resource::<Instances>()
        .init_resource::<clicks::Clicks>()
        .init_resource::<Caves>()
        .add_message::<CaveCall>()
        .add_message::<CaveFee>()
        .add_message::<PlayerInputEvent<silkroad_protocol::fortress::ManageRequest>>()
        .add_systems(Update, clicks::answer_clicks.before(crate::game::target::player_update_target))
        .add_message::<EnterTrial>()
        .add_message::<TrialSurvived>()
        .add_message::<PlayerInputEvent<CallListRequest>>()
        .add_message::<PlayerInputEvent<CallRequest>>()
        .add_message::<PlayerInputEvent<CallAnswer>>()
        .add_message::<PlayerInputEvent<LeaveDungeonRequest>>()
        .add_message::<PlayerInputEvent<BattlefieldRequest>>()
        .add_systems(
            Update,
            (
                (prepare, advertise, fight::requests).chain().run_if(battlefields),
                (tomb::prepare, door::enter).chain().run_if(entered),
                (forgotten::prepare, forgotten::ask, forgotten::pay, forgotten::raise, forgotten::enter)
                    .chain()
                    .run_if(forgotten),
                (calls::list, calls::call, calls::answer, calls::leave).chain().run_if(calls),
                (trial::prepare, trial::enter).chain().run_if(trials),
                (cave::prepare, cave::run).chain().run_if(caves),
                (door::settle, fight::waves, trial::run, keep::keep, forgotten::close).chain(),
            )
                .chain()
                .after(crate::game::inventory::checkout::finish),
        )
        .init_resource::<forgotten::Purchases>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<crate::event::EntityDeath>()
        .add_message::<crate::game::drop::SpawnDrop>()
        .add_systems(PostUpdate, (forgotten::haunt, forgotten::settle_pillars).run_if(forgotten));
}

/// Whether this request belongs to `door::enter` or `forgotten::enter`, and not to the travel list.
pub(crate) fn claims_travel(settings: &GameConfig, request: &GateTravel) -> bool {
    match request.target {
        GateTravelTarget::City(gate) => Arena::of_gate(gate).is_some_and(|arena| arena.enabled(settings)),
        GateTravelTarget::Instance(_) => settings.systems.forgotten_world,
        _ => false,
    }
}

impl Arena {
    fn enabled(&self, settings: &GameConfig) -> bool {
        let systems = &settings.systems;
        if self.tomb.is_some() { systems.pharaoh_tomb } else { systems.battlefield_of_infinity }
    }
}

/// Whether both regions belong to the same copy. The tomb and the Forgotten World have many.
pub(crate) fn one_map(from: Region, to: Region) -> bool {
    from == to || tomb::one_depth(from, to) || forgotten::one_wreck_or_village(from, to)
}

/// Whether this building in the field leads into copies, so that its menu shows the way.
pub(crate) fn leads_inside(gate: u16, settings: &GameConfig) -> bool {
    gate == TOMB_GATE && settings.systems.pharaoh_tomb
}

#[derive(Resource, Default)]
pub(crate) struct Instances {
    /// By gate. None until the config was read against the map.
    fights: Option<BTreeMap<u16, Arc<Fight>>>,
    /// The same for the tomb.
    tombs: Option<BTreeMap<u16, Arc<tomb::Tomb>>>,
    /// By Dimension Hole.
    grounds: Option<BTreeMap<u32, Arc<forgotten::Ground>>>,
    /// By quest, for the Test Arena.
    trials: Option<BTreeMap<u32, Arc<trial::Ground>>>,
    last_number: u32,
    copies: BTreeMap<u32, MapCopy>,
    admissions: Vec<door::Admission>,
    last_call: u32,
    calls: Vec<calls::Call>,
    called_at: HashMap<Entity, Duration>,
    lists: Vec<calls::List>,
    sweep_until: Duration,
}

struct MapCopy {
    arena: &'static Arena,
    /// None in the tomb and the Forgotten World, where the monsters stand from the start, and in the Test Arena.
    fight: Option<Arc<Fight>>,
    trial: Option<trial::Run>,
    /// None on a battlefield for one player.
    party: Option<u32>,
    /// Characters that entered. Nobody enters the same battlefield twice.
    entered: BTreeSet<u32>,
    /// A position in this copy, to put things beside it.
    anchor: Position,
    stage: Stage,
    closes_at: Duration,
    /// The last warning about the end, in minutes.
    warned: u64,
    empty_since: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Waiting,
    Fighting { wave: usize, since: Duration },
    Over,
}

impl Instances {
    fn copies_of(&self, arena: &Arena) -> usize {
        self.copies.values().filter(|copy| copy.arena == arena).count()
    }

    pub(super) fn allows_nostrum(&self, position: &Position, character: u32, now: Duration) -> bool {
        self.copies.get(&position.copy_number()).is_some_and(|copy| {
            copy.fight.is_some() && copy.entered.contains(&character) && copy.stage != Stage::Over && now < copy.closes_at
        })
    }
}

fn prepare(mut instances: ResMut<Instances>, settings: Res<GameConfig>, navmesh: Res<Navmesh>) {
    if instances.fights.is_none() {
        let fights = data::fights(&settings.dungeons, &navmesh);
        instances.fights = Some(fights.into_iter().map(|(gate, fight)| (gate, Arc::new(fight))).collect());
    }
}

/// Show the choice of a battlefield only when one of them is open.
fn advertise(instances: Res<Instances>, mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    if instances.fights.as_ref().is_none_or(BTreeMap::is_empty) {
        return;
    }
    for (_, mut npc) in npcs.iter_mut().filter(|(entity, _)| entity.ref_id == TOWN_MANAGER) {
        npc.option_mask |= 1 << menu::BATTLEFIELDS;
    }
}
