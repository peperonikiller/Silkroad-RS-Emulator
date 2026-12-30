//! Copies of a map for one player or party, and the calls into them (7519,
//! 751A, 751C and 751D): the Battlefield of Infinity, the Pharaoh's Tomb, the Test Arena,
//! the Forgotten World and the Dungeon of Vicious Shadows.
//! The number of a copy is part of `Position`, so nothing in one copy is near
//! anything in another. See docs/systems/dungeon-calls.md,
//! docs/systems/battlefield-of-infinity.md, docs/systems/pharaoh-tomb.md, docs/systems/arabia-dungeon.md,
//! docs/systems/test-arena.md, docs/systems/white-viper.md, docs/systems/forgotten-world.md and docs/systems/vicious-shadows.md.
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
    menu, BattlefieldRequest, MorphRequest, CallAnswer, CallListRequest, CallRequest, LeaveDungeonRequest, ShadowsRequest,
};
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::world::{GateTravel, GateTravelTarget};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

mod arabia;
mod calls;
mod cave;
mod clicks;
mod data;
mod door;
mod entries;
mod fight;
mod forgotten;
mod keep;
mod morph;
mod scene;
mod shadows;
mod spoils;
pub(crate) mod stone;
mod temple;
mod tomb;
mod trial;
mod vault;
#[cfg(test)]
mod apart_tests;
#[cfg(test)]
mod tests;

pub(crate) use cave::{in_cave, CaveCall, CaveFee, Caves};
pub(crate) use clicks::{refuse, TombClicks};
pub(crate) use data::{on_battlefield, separate_copy, DungeonConfig};
pub(crate) use forgotten::{claims_item_use, in_forgotten, HoleGate};
#[cfg(test)]
pub(crate) use forgotten::is_ruler;
pub(in crate::game) use forgotten::Reply as HoleReply;
pub(crate) use shadows::{binds_party, in_shadows};
pub(in crate::game) use shadows::Reply as TicketReply;
pub(crate) use trial::{EnterTrial, TrialSurvived, Warded};
pub(crate) use vault::FoeFell;
pub(crate) use scene::{keep_pace, Escort};
pub(in crate::game) use scene::SHINMOO;
pub(crate) use arabia::{in_arabia_dungeon, HIDEOUT_GATE};
pub(crate) use temple::{has_party_monsters, in_temple};
pub(crate) use tomb::{buildings, front_gate, in_tomb, is_god, TOMB_GATE};

/// The arena manager in the towns (NPC_BATTLE_ARENA_MANAGER, gate 227).
const TOWN_MANAGER: u32 = 26790;

pub(super) fn install(app: &mut App) {
    let battlefields = |settings: Res<GameConfig>| settings.systems.battlefield_of_infinity;
    let entered = |settings: Res<GameConfig>| {
        let systems = &settings.systems;
        systems.battlefield_of_infinity || systems.pharaoh_tomb || systems.jupiter_temple || systems.arabia_dungeon
            || systems.vicious_shadows
    };
    let temple = |settings: Res<GameConfig>| settings.systems.jupiter_temple;
    let arabia = |settings: Res<GameConfig>| settings.systems.arabia_dungeon;
    let shadows = |settings: Res<GameConfig>| settings.systems.vicious_shadows;
    let forgotten = |settings: Res<GameConfig>| settings.systems.forgotten_world;
    let trials = |settings: Res<GameConfig>| settings.systems.test_arena;
    let vaults = |settings: Res<GameConfig>| settings.systems.quest_fights;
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
        .add_message::<PlayerInputEvent<silkroad_protocol::quest::EndScene>>()
        .add_message::<TrialSurvived>()
        .add_message::<FoeFell>()
        .add_message::<PlayerInputEvent<CallListRequest>>()
        .add_message::<PlayerInputEvent<CallRequest>>()
        .add_message::<PlayerInputEvent<CallAnswer>>()
        .add_message::<PlayerInputEvent<LeaveDungeonRequest>>()
        .add_message::<PlayerInputEvent<BattlefieldRequest>>()
        .add_message::<PlayerInputEvent<MorphRequest>>()
        .init_resource::<Time>()
        .add_message::<PlayerInputEvent<ShadowsRequest>>()
        .add_systems(
            Update,
            (
                (prepare, advertise, fight::requests, morph::requests).chain().run_if(battlefields),
                shadows::prepare.run_if(shadows),
                (tomb::prepare, door::enter).chain().run_if(entered),
                (shadows::pay, shadows::requests).chain().run_if(shadows),
                (forgotten::prepare, forgotten::ask, forgotten::pay, forgotten::raise, forgotten::enter)
                    .chain()
                    .run_if(forgotten),
                (calls::list, calls::call, calls::answer, calls::leave).chain().run_if(calls),
                (trial::prepare, trial::enter).chain().run_if(trials),
                (cave::prepare, cave::run).chain().run_if(caves),
                (vault::prepare, vault::enter, scene::prepare, scene::enter).chain().run_if(vaults),
                (door::settle, stone::besiege, fight::waves, spoils::pay, fight::inform, trial::run, shadows::run, vault::run, scene::run, keep::keep, shadows::inform, shadows::desert, forgotten::close).chain(),
            )
                .chain()
                .after(crate::game::inventory::checkout::finish),
        )
        .init_resource::<forgotten::Purchases>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<crate::event::EntityDeath>()
        .add_message::<crate::game::drop::SpawnDrop>()
        .add_message::<crate::game::exp::ReceiveExperienceEvent>()
        .add_systems(PostUpdate, (forgotten::haunt, forgotten::settle_pillars).run_if(forgotten))
        .add_systems(PostUpdate, temple::fall.run_if(temple))
        .add_systems(PostUpdate, arabia::call_kalia.run_if(arabia))
        .add_systems(Update, temple::pass.run_if(temple).after(keep::keep));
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
        if self.shadows {
            systems.vicious_shadows
        } else if let Some(depth) = &self.tomb {
            match depth.front {
                TOMB_GATE => systems.pharaoh_tomb,
                temple::GATE => systems.jupiter_temple,
                _ => systems.arabia_dungeon,
            }
        } else {
            systems.battlefield_of_infinity
        }
    }
}

/// Whether both regions belong to the same copy. The tomb and the Forgotten World have many.
pub(crate) fn one_map(from: Region, to: Region) -> bool {
    from == to || tomb::one_depth(from, to) || forgotten::one_wreck_or_village(from, to)
}

/// Whether this building in the field leads into copies, so that its menu shows the way.
pub(crate) fn leads_inside(gate: u16, settings: &GameConfig) -> bool {
    match gate {
        TOMB_GATE => settings.systems.pharaoh_tomb,
        temple::GATE => settings.systems.jupiter_temple,
        HIDEOUT_GATE => settings.systems.arabia_dungeon,
        _ => false,
    }
}

/// Whether the switch of the copies behind this gate is off.
pub(crate) fn closed(gate: u16, settings: &GameConfig) -> bool {
    [TOMB_GATE, temple::GATE, HIDEOUT_GATE].contains(&gate) && !leads_inside(gate, settings)
}

/// The one person who leads to the Vicious Shadows.
pub(crate) fn is_shadow_priest(npc: u32, settings: &GameConfig) -> bool {
    npc == shadows::PRIEST && settings.systems.vicious_shadows
}

/// The same for a person in a town. The gate of the priest has its place inside the dungeon, and that
/// of Kerim leads only into copies, so `NPC::travel` does not show them.
pub(crate) fn guides_inside(npc: u32, settings: &GameConfig) -> bool {
    is_shadow_priest(npc, settings) || npc == arabia::KERIM && settings.systems.arabia_dungeon
}

#[derive(Resource, Default)]
pub(crate) struct Instances {
    /// By gate. None until the config was read against the map.
    fights: Option<BTreeMap<u16, Arc<Fight>>>,
    /// The same for the tomb and the temple of Jupiter.
    tombs: Option<BTreeMap<u16, Arc<tomb::Tomb>>>,
    /// By Dimension Hole.
    grounds: Option<BTreeMap<u32, Arc<forgotten::Ground>>>,
    /// By quest, for the Test Arena.
    trials: Option<BTreeMap<u32, Arc<trial::Ground>>>,
    /// By quest, for the fights of a party.
    vaults: Option<BTreeMap<u32, Arc<vault::Ground>>>,
    /// None until the map was read, and nothing in it if the scenes with ShinMoo are closed.
    scenes: Option<Option<Arc<scene::Ground>>>,
    /// None until the map was read, and nothing in it if the Dungeon of Vicious Shadows is closed.
    shadows: Option<Option<Arc<shadows::Ground>>>,
    payments: Vec<shadows::Payment>,
    /// Characters whose ticket is gone, but who could not go in. A restart of the server forgets it.
    prepaid: BTreeSet<u32>,
    windows: HashMap<Entity, shadows::Window>,
    /// Who chose the way back to the town, and leaves the party with it.
    deserters: Vec<Entity>,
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
    vault: Option<vault::Run>,
    scene: Option<scene::Run>,
    /// Only in the Dungeon of Vicious Shadows.
    shadows: Option<shadows::Run>,
    /// None on a battlefield for one player.
    party: Option<u32>,
    /// Characters that entered. Nobody enters the same battlefield twice.
    entered: BTreeSet<u32>,
    /// A position in this copy, to put things beside it.
    anchor: Position,
    stage: Stage,
    /// Only on a battlefield.
    news: fight::News,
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

    /// One bit for each battlefield with a fight, in the order of the client's list (00D24060).
    pub(crate) fn open_battlefields(&self) -> u16 {
        const ORDER: [u16; 8] = [228, 229, 232, 233, 230, 231, 234, 235];
        let open = |gate: &u16| self.fights.as_ref().is_some_and(|fights| fights.contains_key(gate));
        ORDER.iter().enumerate().filter(|(_, gate)| open(gate)).map(|(bit, _)| 1 << bit).sum()
    }

    /// The duel with ShinMoo ends with the defeat of the player, so it costs no experience. Local choice.
    pub(super) fn spares(&self, position: &Position) -> bool {
        self.copies.get(&position.copy_number()).and_then(|copy| copy.arena.scene.as_ref()).is_some_and(scene::Scene::is_duel)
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
