//! The Forgotten World: a Dimension Hole makes a gate in a town, and the gate leads the party of
//! its owner into an own copy. See docs/systems/forgotten-world.md.
use super::data::{Arena, LONGEST_MINUTES};
use super::door::{Door, Origin, Refusal};
use super::Instances;
use crate::agent::component::Agent;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, RandomStroll, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::npc::NpcBundle;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::spawner::Spawner;
use crate::comp::{Despawn, GameEntity};
use crate::config::GameConfig;
use crate::event::{EntityDeath, SpawnMonster};
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::game::collection;
use crate::game::drop::SpawnDrop;
use crate::game::inventory::checkout::{Draft, Receipt, Store};
use crate::game::party::Parties;
use crate::input::PlayerInputEvent;
use crate::world::monster_data::{is_town, nest_key, nest_rules, NestRules};
use crate::world::spawning::{is_nest, npc_headings, npc_spawn_key, same_spot};
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::Vector3;
use rand::RngExt;
use serde::Deserialize;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalPosition, Heading, Inventory, Item, LocalPosition, MainInventorySlot};
use silkroad_protocol::dungeon::{codes, menu};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::spawn::HOLE_GATE_BUILDING;
use silkroad_protocol::world::{GateRow, GateTravel, GateTravelResult, GateTravelTarget};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver, Sender};

/// gameworlddata.txt, for each of the 22 worlds.
pub(super) const MAX_COPIES: usize = 50;
/// COOLTIME of every Dimension Hole in itemdata.txt. All of them share it.
const REUSE: Duration = Duration::from_secs(30 * 60);
/// NPC_INS_EXIT_TELEPORT and NPC_FWORLD_RECALL_PARTY.
const EXIT: u32 = 33345;
const RECALL: u32 = 33346;
/// Local limits for the pillars in the open world.
const MOST_PILLARS: usize = 50;
const PILLAR_SECONDS: u64 = 10 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Map {
    Togui,
    Flame,
    WreckIn,
    WreckOut,
}

/// What the game data says about the world behind one Dimension Hole.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::game) struct Hole {
    pub(super) item: u32,
    map: Map,
    /// The end of the codes of its monsters, for the levels and the difficulty.
    suffix: &'static str,
    /// gameworlddata.txt.
    pub(super) players: usize,
}

const fn hole(name: &'static str, levels: (u8, u8), item: u32, map: Map, suffix: &'static str, players: usize) -> Arena {
    let hole = Hole { item, map, suffix, players };
    Arena { name, gate: 0, manager: 0, party: true, levels, tomb: None, trial: None, hole: Some(hole), vault: None, scene: None, shadows: false }
}

/// itemdata.txt, gameworlddata.txt and gameworldconfigdata.txt of Media.pk2.
pub(super) static HOLES: [Arena; 22] = [
    hole("togui-35-1", (35, 50), 33214, Map::Togui, "_A1", 4),
    hole("togui-35-2", (35, 50), 33215, Map::Togui, "_A2", 4),
    hole("togui-51-1", (51, 60), 33216, Map::Togui, "_B1", 4),
    hole("togui-51-2", (51, 60), 33217, Map::Togui, "_B2", 4),
    hole("togui-61-1", (61, 70), 33218, Map::Togui, "_C1", 4),
    hole("togui-61-2", (61, 70), 33219, Map::Togui, "_C2", 4),
    hole("flame-71-1", (71, 80), 33220, Map::Flame, "_A1", 4),
    hole("flame-71-2", (71, 80), 33221, Map::Flame, "_A2", 4),
    hole("flame-71-3", (71, 80), 33222, Map::Flame, "_A3", 8),
    hole("flame-71-4", (71, 80), 33223, Map::Flame, "_A4", 8),
    hole("flame-81-1", (81, 90), 33224, Map::Flame, "_B1", 4),
    hole("flame-81-2", (81, 90), 33225, Map::Flame, "_B2", 4),
    hole("flame-81-3", (81, 90), 33226, Map::Flame, "_B3", 8),
    hole("flame-81-4", (81, 90), 33227, Map::Flame, "_B4", 8),
    hole("wreck-91-1", (91, 100), 33228, Map::WreckIn, "_A1", 4),
    hole("wreck-91-2", (91, 100), 33229, Map::WreckIn, "_A2", 4),
    hole("wreck-91-3", (91, 100), 33230, Map::WreckOut, "_A3", 8),
    hole("wreck-91-4", (91, 100), 33231, Map::WreckOut, "_A4", 8),
    hole("wreck-101-1", (101, 110), 33232, Map::WreckIn, "_B1", 4),
    hole("wreck-101-2", (101, 110), 33233, Map::WreckIn, "_B2", 4),
    hole("wreck-101-3", (101, 110), 33234, Map::WreckOut, "_B3", 8),
    hole("wreck-101-4", (101, 110), 33235, Map::WreckOut, "_B4", 8),
];

/// The levels of the monsters around it, the Dimension Pillar, the Envy in it, and the holes that
/// this one can have. The names of the data say which belong together.
struct Source {
    levels: (u8, u8),
    pillar: u32,
    envy: u32,
    holes: std::ops::RangeInclusive<u32>,
}

const fn source(levels: (u8, u8), number: u32, first: u32, last: u32) -> Source {
    Source { levels, pillar: 33347 + number, envy: 33361 + number, holes: first..=last }
}

static SOURCES: [Source; 7] = [
    source((35, 50), 0, 33214, 33215),
    source((51, 60), 1, 33216, 33217),
    source((61, 70), 2, 33218, 33219),
    source((71, 80), 3, 33220, 33223),
    source((81, 90), 4, 33224, 33227),
    source((91, 100), 5, 33228, 33231),
    source((101, 110), 6, 33232, 33235),
];

/// `[game.dungeons.forgotten-world]`. None of these numbers is in the game data.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct ForgottenConfig {
    /// How long a copy stays open.
    pub(crate) minutes: u64,
    /// How long a gate waits for its owner.
    pub(crate) gate_minutes: u64,
    /// Chance that a monster of level 35 to 110 leaves a Dimension Pillar. 0 turns it off.
    pub(crate) pillar_chance: f64,
    /// Multiplies Togui and Flame talisman chances. Shipwreck uses progression.ron.
    pub(crate) talisman_rate: f64,
}

impl Default for ForgottenConfig {
    fn default() -> Self {
        Self { minutes: 120, gate_minutes: 10, pillar_chance: 0.002, talisman_rate: 1. }
    }
}

fn minutes(value: u64) -> Duration {
    let allowed = value.clamp(1, LONGEST_MINUTES);
    if value != allowed {
        tracing::warn!(minutes = value, allowed, "The Forgotten World cannot stay open for that long");
    }
    Duration::from_secs(allowed * 60)
}

impl Map {
    fn holds(self, region: Region) -> bool {
        let (west_to_east, south_to_north) = match self {
            Self::Flame => return region.id() == 32786,
            Self::Togui => (225..=232, 121..=126),
            Self::WreckOut => (220..=235, 104..=117),
            Self::WreckIn => (237..=252, 104..=117),
        };
        !region.is_dungeon() && west_to_east.contains(&region.x()) && south_to_north.contains(&region.y())
    }

    /// Between the first exit and the pillar beside it. The data only has the places of those two.
    fn arrival(self) -> (u16, Vector3<f32>) {
        match self {
            Self::Togui => (32484, Vector3::new(1046.3, 696.2, 1049.1)),
            Self::Flame => (32786, Vector3::new(10822.9, 162.6, -6182.5)),
            Self::WreckOut => (28644, Vector3::new(1449.2, -256., 1622.9)),
            Self::WreckIn => (29427, Vector3::new(256.6, -780., 1495.4)),
        }
    }
}

impl Hole {
    pub(super) fn holds(&self, region: Region) -> bool {
        self.map.holds(region)
    }

    pub(super) fn entrance(&self) -> Position {
        let (region, place) = self.map.arrival();
        Position::new(LocalPosition(region.into(), place).to_global(), Heading::from(0u16))
    }

    fn text(&self) -> &'static str {
        match self.map {
            Map::Togui => "UIIT_STT_GOD_TOGUI",
            Map::Flame => "UIIT_STT_GOD_FLAME",
            Map::WreckIn | Map::WreckOut => "UIIT_STT_GOD_WRECK",
        }
    }
}

const MAPS: [Map; 4] = [Map::Togui, Map::Flame, Map::WreckIn, Map::WreckOut];

/// Whether this region is only there in copies.
pub(crate) fn in_forgotten(region: Region) -> bool {
    MAPS.iter().any(|map| map.holds(region))
}

pub(super) fn one_wreck_or_village(from: Region, to: Region) -> bool {
    MAPS.iter().any(|map| map.holds(from) && map.holds(to))
}

/// The captains and rulers. There is one at each of their places, and it does not come back.
pub(crate) fn is_ruler(spawn: &silkroad_data::npc_pos::NpcPosition, monster: &RefCharacterData) -> bool {
    in_forgotten(spawn.region.into())
        && monster.common.service
        && monster.code().starts_with("MOB_GOD_")
        && matches!(monster.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
}

fn of_item(item: u32) -> Option<&'static Arena> {
    HOLES.iter().find(|arena| arena.hole.as_ref().is_some_and(|hole| hole.item == item))
}

pub(super) struct Nest {
    pub(super) monster: &'static RefCharacterData,
    rules: Option<NestRules>,
    pub(super) place: GlobalPosition,
}

/// Everything that stands in a new copy.
#[derive(Default)]
pub(super) struct Ground {
    pub(super) lifetime: Duration,
    /// Exits and recall pillars, with their headings.
    pub(super) stones: Vec<(u32, GlobalPosition, u16, Agent)>,
    pub(super) nests: Vec<Nest>,
    pub(super) rulers: Vec<(u32, GlobalPosition)>,
}

impl Ground {
    pub(super) fn read(hole: &Hole, lifetime: Duration, npcs: &NpcPositionList, navmesh: &Navmesh) -> Result<Self, String> {
        if !navmesh.has_region(hole.map.arrival().0.into()) {
            return Err("its map is not loaded".into());
        }
        let (headings, rules) = (npc_headings(), nest_rules());
        let mut ground = Self { lifetime, ..Self::default() };
        let mut seen: Vec<&silkroad_data::npc_pos::NpcPosition> = Vec::new();
        for spawn in npcs.iter().filter(|spawn| hole.holds(spawn.region.into())) {
            let Some(model) = WorldData::characters().find_id(spawn.npc_id) else { continue };
            let place = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            if matches!(spawn.npc_id, EXIT | RECALL) {
                // The data has them once for each world, all on one spot.
                if !seen.iter().any(|other| same_spot(other, spawn)) {
                    seen.push(spawn);
                    let key = npc_spawn_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                    let heading = headings.get(&key).copied().unwrap_or_default();
                    ground.stones.push((spawn.npc_id, place, heading, Agent::from_character_data(model)));
                }
            } else if !model.code().ends_with(hole.suffix) {
                // It belongs to another difficulty.
            } else if is_ruler(spawn, model) {
                ground.rulers.push((spawn.npc_id, place));
            } else if is_nest(spawn, model) {
                let key = nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                ground.nests.push(Nest { monster: model, rules: rules.get(&key).copied(), place });
            }
        }
        if ground.nests.is_empty() || ground.rulers.is_empty() || !ground.stones.iter().any(|stone| stone.0 == EXIT) {
            return Err("its monsters or its exit are not in the client data".into());
        }
        Ok(ground)
    }

    /// Puts everything into the copy of this position. None if no unique ID is left.
    pub(super) fn furnish(
        &self, anchor: Position, settings: &GameConfig, ids: &mut EntityIdPool, commands: &mut Commands,
    ) -> Option<()> {
        let mut free = Vec::new();
        for _ in &self.stones {
            free.push(ids.request_id()?);
        }
        let there = |place| anchor.beside(place, Heading(0.));
        for (&(ref_id, place, heading, agent), uid) in self.stones.iter().zip(free) {
            let mut mask = 1 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END;
            if settings.systems.dungeon_calls && ref_id == RECALL {
                mask |= 1 << menu::CALL_PARTY;
            } else if ref_id == EXIT {
                mask |= 1 << menu::LEAVE;
            }
            commands.spawn(NpcBundle::in_copy(uid, ref_id, heading, mask, agent, there(place)));
        }
        for nest in &self.nests {
            let mut spawner = Spawner::once(&settings.spawner, nest.monster, nest.rules);
            spawner.target_amount = crate::game::quest::crowd(nest.monster.ref_id(), spawner.target_amount);
            commands.spawn((spawner, there(nest.place)));
        }
        for &(ref_id, place) in &self.rulers {
            commands.write_message(SpawnMonster {
                ref_id, location: place.to_location(), beside: Some(there(place)), spawner: None, rarity: None,
            });
        }
        Some(())
    }
}

pub(super) fn prepare(
    mut instances: ResMut<Instances>,
    settings: Res<GameConfig>,
    navmesh: Res<Navmesh>,
    npcs: Option<Res<NpcPositionList>>,
) {
    if instances.grounds.is_some() {
        return;
    }
    let mut open = BTreeMap::new();
    if let Some(npcs) = npcs {
        let lifetime = minutes(settings.dungeons.forgotten_world.minutes);
        for arena in &HOLES {
            let Some(hole) = &arena.hole else { continue };
            match Ground::read(hole, lifetime, &npcs, &navmesh) {
                Ok(ground) => {
                    open.insert(hole.item, Arc::new(ground));
                },
                Err(reason) => tracing::warn!(name = arena.name, %reason, "A part of the Forgotten World stays closed"),
            }
        }
    }
    instances.grounds = Some(open);
}

/// Stands in a town. Only its owner sees it.
#[derive(Component)]
pub(crate) struct HoleGate {
    /// The character, so that a new login changes nothing.
    character: u32,
    pub(crate) owner: String,
    arena: &'static Arena,
    /// It leads into this copy and no other.
    pub(super) copy: Option<u32>,
    /// Only as long as there is no copy.
    closes_at: Duration,
}

impl HoleGate {
    pub(crate) fn item(&self) -> u32 {
        self.arena.hole.as_ref().map_or(0, |hole| hole.item)
    }

    /// The line in the window of the gate, for its owner.
    pub(crate) fn rows(&self, character: u32) -> Option<Vec<GateRow>> {
        let hole = self.arena.hole.as_ref().filter(|_| character == self.character)?;
        Some(vec![GateRow::Text(hole.text().into())])
    }
}

/// A Dimension Hole on its way from the bag to the gate.
struct Purchase {
    player: Entity,
    character: u32,
    owner: String,
    arena: &'static Arena,
    request: ItemUseRequest,
    place: Position,
    paid: Option<Receiver<()>>,
}

#[derive(Resource, Default)]
pub(super) struct Purchases {
    open: Vec<Purchase>,
    /// By character. A restart of the server forgets it, as it does for potions.
    reuse: BTreeMap<u32, Duration>,
}

/// The answer to 704C. The gate appears when the item is really gone.
pub(in crate::game) struct Reply {
    used: ItemUseResponse,
    paid: Option<Sender<()>>,
}

impl Reply {
    /// Also for a player who left while the item was taken.
    pub(in crate::game) fn paid(&mut self) {
        if let Some(paid) = self.paid.take() {
            let _ = paid.send(());
        }
    }

    pub(in crate::game) fn send(self, client: &Client) {
        client.send(self.used);
    }
}

fn hole_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, &'static Arena, Item)> {
    let slot = bag.slot_from_raw(raw & 0x7F).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    Some((slot, of_item(item.reference.common.ref_id)?, item))
}

pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    hole_at(bag, request.slot).is_some()
}

pub(super) fn ask(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut purchases: ResMut<Purchases>,
    door: Door,
) {
    for request in requests.read() {
        let Ok(row) = door.players.get(request.player) else { continue };
        let Some((_, arena, item)) = hole_at(row.bag, request.input.slot) else { continue };
        let character = row.player.character.id;
        let checked = if !request.input.is_for(item.reference.common.type_id) || !request.input.extra.is_empty() {
            Err(Refusal::InvalidItem)
        } else if purchases.open.iter().any(|purchase| purchase.character == character) {
            Err(Refusal::Busy)
        } else {
            door.admit(request.player, arena).and_then(|copy| {
                let waiting = door.holes.iter().filter(|(_, gate, _)| gate.arena == arena && gate.copy.is_none()).count()
                    + purchases.open.iter().filter(|purchase| purchase.arena == arena).count();
                if copy.is_some() || door.holes.iter().any(|(_, gate, _)| gate.character == character) {
                    Err(Refusal::Elsewhere)
                } else if purchases.reuse.get(&character).is_some_and(|&until| door.now() < until) {
                    Err(Refusal::TooEarly)
                } else if door.instances.copies_of(arena) + waiting >= MAX_COPIES {
                    Err(Refusal::Full)
                } else {
                    Ok(())
                }
            })
        };
        match checked {
            Ok(()) => purchases.open.push(Purchase {
                player: request.player,
                character,
                owner: row.player.character.name.clone(),
                arena,
                request: request.input.clone(),
                place: *row.position,
                paid: None,
            }),
            Err(refusal) => {
                tracing::info!(character, hole = arena.name, ?refusal, "Dimension Hole refused");
                row.client.send(ItemUseResponse::Failure { error_code: refusal.item_code() });
            },
        }
    }
}

/// Takes the item in the same way as every other one, with the row in the database.
pub(super) fn pay(
    mut purchases: ResMut<Purchases>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory, &GoldPouch)>,
    mut store: Store,
) {
    purchases.open.retain_mut(|purchase| {
        if purchase.paid.is_some() {
            return true;
        }
        let Ok((client, player, mut bag, gold)) = players.get_mut(purchase.player) else { return false };
        let mut draft = Draft::new(&bag, *gold);
        let slot = hole_at(&bag, purchase.request.slot).filter(|(_, arena, _)| *arena == purchase.arena);
        let Some((slot, ..)) = slot.filter(|(slot, ..)| draft.inventory.take_from_slot(*slot, 1).is_ok()) else {
            client.send(ItemUseResponse::Failure { error_code: codes::hole::INVALID_ITEM });
            return false;
        };
        let used = ItemUseResponse::Success {
            slot: purchase.request.slot & 0x7F,
            remaining_amount: draft.inventory.get_item_at(slot).map_or(0, Item::stack_size),
            type_id: purchase.request.type_id,
        };
        let (paid, waiting) = tokio::sync::oneshot::channel();
        purchase.paid = Some(waiting);
        // Whatever fails from here on drops the sender, and `raise` forgets the purchase.
        store.submit(purchase.player, player, &mut bag, draft, Receipt::Hole(Reply { used, paid: Some(paid) }), client);
        true
    });
}

pub(super) fn raise(
    mut purchases: ResMut<Purchases>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut ids: ResMut<EntityIdPool>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    let Purchases { open, reuse } = &mut *purchases;
    reuse.retain(|_, until| now < *until);
    open.retain_mut(|purchase| {
        match purchase.paid.as_mut().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return true,
            Some(Err(TryRecvError::Closed)) => return false,
            Some(Ok(())) => {},
        }
        reuse.insert(purchase.character, now + REUSE);
        let Some(unique_id) = ids.request_id() else {
            tracing::error!(character = purchase.character, "No unique ID is left for a Dimension Hole");
            return false;
        };
        tracing::info!(character = purchase.character, hole = purchase.arena.name, "Dimension Hole opened");
        commands.spawn((
            GameEntity { unique_id, ref_id: HOLE_GATE_BUILDING },
            purchase.place,
            HoleGate {
                character: purchase.character,
                owner: std::mem::take(&mut purchase.owner),
                arena: purchase.arena,
                copy: None,
                closes_at: now + minutes(settings.dungeons.forgotten_world.gate_minutes),
            },
        ));
        false
    });
}

/// 705A from the window of the gate. The members come by the recall pillar inside.
pub(super) fn enter(
    mut requests: MessageReader<PlayerInputEvent<GateTravel>>, mut door: Door,
    temple: crate::game::egypt_temple::Entrance, lookup: Res<crate::world::EntityLookup>,
) {
    for request in requests.read() {
        let GateTravelTarget::Instance(_) = request.input.target else { continue };
        // The gates of the shrines send the same request.
        if temple.claims(&request.input, &lookup) {
            continue;
        }
        let Ok(row) = door.players.get(request.player) else { continue };
        if row.recovering {
            continue;
        }
        let checked = match door.hole_gate_near(request.player, request.input.unique_id) {
            None => Err(Refusal::TooFar),
            Some((_, gate)) if gate.character != row.player.character.id => Err(Refusal::Closed),
            Some((entity, gate)) => {
                let copy = gate.copy;
                door.admit(request.player, gate.arena).and_then(|target| match (target, copy) {
                    (target, copy) if target == copy => Ok((entity, gate.arena)),
                    // The party has the copy of another gate.
                    (Some(_), _) => Err(Refusal::Elsewhere),
                    (None, _) => Err(Refusal::Over),
                })
            },
        };
        match checked {
            Ok((gate, arena)) => door.count_entry(request.player, arena, Origin::Hole { gate }),
            Err(refusal) => row.client.send(GateTravelResult::Failure { code: refusal.enter_code() }),
        }
    }
}

/// A gate goes with its copy, or when nobody used it.
pub(super) fn close(
    instances: Res<Instances>, time: Res<Time<Real>>, gates: Query<(Entity, &HoleGate)>, mut commands: Commands,
) {
    for (entity, gate) in &gates {
        let open = match gate.copy {
            Some(copy) => instances.copies.contains_key(&copy),
            None => time.elapsed() < gate.closes_at,
        };
        if !open {
            commands.entity(entity).try_despawn();
        }
    }
}

/// Local choice, after the texts of the quests: a Dimension Pillar appears among ordinary monsters,
/// Envy comes out of it, and Envy has the hole. The data has no places and no chances. The last boss
/// of a dungeon and its treasure boxes leave talismans, see `collection`.
pub(super) fn haunt(
    mut deaths: MessageReader<EntityDeath>,
    dead: Query<(&Position, &SpawnedBy, &Monster)>,
    standing: Query<&GameEntity, With<Monster>>,
    killers: Query<&Leveled, With<Player>>,
    parties: Res<Parties>,
    settings: Res<GameConfig>,
    mut spawns: MessageWriter<SpawnMonster>,
    mut drops: MessageWriter<SpawnDrop>,
) {
    let mut rng = rand::rng();
    for death in deaths.read() {
        let Some(killer) = death.killer else { continue };
        let Ok(level) = killers.get(killer.0) else { continue };
        let Ok((place, origin, mob)) = dead.get(death.died.0) else { continue };
        let reference = death.died.1.ref_id;
        let mut appear = |ref_id| {
            spawns.write(SpawnMonster {
                ref_id, location: place.location(), beside: Some(*place), spawner: None, rarity: None,
            });
        };
        let shared_party = parties.loot_party(killer.0);
        let mut leave = |item| {
            let Some(model) = WorldData::characters().find_id(reference) else { return };
            if !settings.loot.allows_monster_loot(level.level_before_rewards(), model.level, mob.rarity) {
                return;
            }
            let Some(item) = WorldData::items().find_id(item) else { return };
            let Ok(item) = crate::game::alchemy::processing::output(WorldData::items(), item.code()) else { return };
            drops.write(SpawnDrop {
                item, origin: *place, fallback_y: place.position().y, owner: Some(killer).filter(|_| shared_party.is_none()),
                shared_party, quest_id: None, trader: None,
            });
        };
        if let Some(source) = SOURCES.iter().find(|source| source.pillar == reference) {
            appear(source.envy);
        } else if let Some(source) = SOURCES.iter().find(|source| source.envy == reference) {
            leave(rng.random_range(source.holes.clone()));
        } else if in_forgotten(place.position().region()) {
            if settings.systems.collection_book {
                let rate = settings.dungeons.forgotten_world.talisman_rate;
                collection::spoils(reference, rate, &mut rng).into_iter().for_each(leave);
            }
        } else if matches!(origin, SpawnedBy::Spawner(_)) && place.copy_number() == 0 {
            let region = place.position().region();
            let level = WorldData::characters().find_id(reference).map_or(0, |model| model.level);
            let source = SOURCES.iter().find(|source| (source.levels.0..=source.levels.1).contains(&level));
            let Some(source) = source.filter(|_| !region.is_dungeon() && !is_town(region)) else { continue };
            if rng.random_bool(settings.dungeons.forgotten_world.pillar_chance.clamp(0., 1.))
                && standing.iter().filter(|monster| is_pillar(monster.ref_id)).count() < MOST_PILLARS
            {
                appear(source.pillar);
            }
        }
    }
}

/// The pillar or what comes out of it.
fn is_pillar(reference: u32) -> bool {
    SOURCES.iter().any(|source| reference == source.pillar || reference == source.envy)
}

/// They do not stay for ever, and a pillar does not walk.
pub(super) fn settle_pillars(
    mut appeared: Query<(Entity, &GameEntity, &mut RandomStroll), Added<Monster>>, mut commands: Commands,
) {
    for (entity, monster, mut stroll) in &mut appeared {
        if !is_pillar(monster.ref_id) {
            continue;
        }
        commands.entity(entity).try_insert(Despawn::despawn_after_seconds(PILLAR_SECONDS));
        if SOURCES.iter().any(|source| source.pillar == monster.ref_id) {
            (stroll.radius, stroll.leash) = (0., 0.);
        }
    }
}
