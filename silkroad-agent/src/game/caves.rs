//! The gates of the caves: which zone or building leads where, who may pass and where a player
//! stands afterwards. See docs/systems/caves.md.
use super::companions::PetKeeper;
use super::exchange::Exchanges;
use super::recovery::{self, Recovery, ReturnPointSave};
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::ext::Navmesh;
use crate::world::WorldData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use pk2_sync::sync::readonly::Pk2;
use silkroad_data::teleport::{TeleportLink, TeleportLocation};
use silkroad_definitions::Region;
use silkroad_game_base::{Race, SpawningState};
use silkroad_navmesh::GlobalNavmesh;
use silkroad_protocol::world::GateTravelResult;
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::OnceLock;
use std::time::Duration;

/// Messages of the client for a gate that stays shut (00CD9A40).
pub(super) const BUSY: u16 = 0x1C0B;
pub(in crate::game) const WITH_TRANSPORT: u16 = 0x1C10;
pub(super) const LEVEL_TOO_LOW: u16 = 0x1C15;
pub(super) const WHILE_RIDING: u16 = 0x1C30;

/// The name of an event zone in a mesh, and the gate it belongs to.
static ZONES: OnceLock<HashMap<String, u16>> = OnceLock::new();

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        enter_zone.after(crate::agent::AgentSet::Execute).run_if(|settings: Res<GameConfig>| settings.systems.caves),
    );
}

pub(crate) fn load(media: &Pk2<impl Read + Seek>) -> std::io::Result<()> {
    let mut raw = Vec::new();
    let mut file = media
        .open_file("/server_dep/silkroad/textdata/EventZoneData.txt")
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    file.read_to_end(&mut raw)?;
    let words: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    let gates: HashMap<&str, u16> = WorldData::teleports().values().map(|gate| (gate.code.as_str(), gate.ref_id)).collect();
    let _ = ZONES.set(parse_zones(&String::from_utf16_lossy(&words), &gates));
    Ok(())
}

/// Column 3 is the name in the mesh and column 10 the code of the gate.
fn parse_zones(table: &str, gates: &HashMap<&str, u16>) -> HashMap<String, u16> {
    let entry = |line: &str| {
        let columns: Vec<_> = line.trim_start_matches('\u{feff}').split('\t').collect();
        let gate = gates.get(columns.get(9)?)?;
        (columns[0] == "1" && columns[3] == "TELEPORT").then(|| (columns[2].to_ascii_lowercase(), *gate))
    };
    table.lines().filter_map(entry).collect()
}

/// The gate whose zone a player stands in.
pub(super) fn zone_at(position: &Position, navmesh: &GlobalNavmesh) -> Option<u16> {
    let place = position.position().to_local();
    let gates = ZONES.get()?;
    // Outside, the height of a player who walks by keys can lag behind the steps of a building.
    let height = |own: f32| if place.0.is_dungeon() { place.1.y } else { own };
    let zones = navmesh.zones(place.0).iter().filter(|zone| zone.contains(place.1.x, height(zone.centre().1), place.1.z));
    zones.filter_map(|zone| gates.get(&zone.name.to_ascii_lowercase()).copied()).next()
}

fn minimum_level(link: &TeleportLink) -> u8 {
    let level = link.restrictions.iter().filter(|(kind, ..)| *kind == 1).map(|(_, min, _)| *min).max();
    level.unwrap_or(0).clamp(0, u8::MAX.into()) as u8
}

pub(super) fn ends(link: &TeleportLink) -> Option<(&'static TeleportLocation, &'static TeleportLocation)> {
    let usable = link.active && link.bind_method == 0 && link.runtime_method <= 1;
    let gate = |id: u16| WorldData::teleports().get(&id).filter(|gate| gate.active);
    Some((gate(link.source_id)?, gate(link.target_id)?))
        .filter(|_| usable && !super::instance::separate_copy(link.target_id))
}

/// The way from the field into a dungeon.
#[derive(Clone, Copy)]
pub(crate) struct WayIn {
    /// The highest level that a gate on this way asks for.
    pub(crate) level: u8,
    /// The gate in the field.
    pub(crate) entrance: &'static TeleportLocation,
}

/// Every dungeon that players can reach through open gates.
pub(crate) fn ways_in(navmesh: &GlobalNavmesh) -> HashMap<Region, WayIn> {
    let mut ways: HashMap<Region, WayIn> = HashMap::new();
    let links: Vec<_> = WorldData::gate_links()
        .iter()
        .filter_map(|link| ends(link).map(|(from, to)| (minimum_level(link), from, to)))
        .filter(|(_, from, to)| {
            to.spawn_region.is_dungeon() && navmesh.has_region(from.spawn_region) && navmesh.has_region(to.spawn_region)
        })
        .collect();
    loop {
        let mut changed = false;
        for (level, from, to) in &links {
            let way = if from.spawn_region.is_dungeon() {
                let Some(way) = ways.get(&from.spawn_region) else { continue };
                WayIn { level: way.level.max(*level), ..*way }
            } else {
                WayIn { level: *level, entrance: from }
            };
            if ways.get(&to.spawn_region).is_none_or(|known| way.level < known.level) {
                ways.insert(to.spawn_region, way);
                changed = true;
            }
        }
        if !changed {
            return ways;
        }
    }
}

/// Whether a scroll may bring a player of this level there. The field has no such rule.
pub(crate) fn admits(region: Region, level: u8, navmesh: &GlobalNavmesh) -> bool {
    !region.is_dungeon() || ways_in(navmesh).get(&region).is_some_and(|way| level >= way.level)
}

/// A building in the field that leads into a dungeon or to another field. The copies of the
/// Pharaoh's Tomb put up their own.
pub(crate) fn is_entrance(gate: &TeleportLocation) -> bool {
    let in_copy = gate.npc_id.is_some_and(|id| super::instance::buildings().any(|own| own == u32::from(id.get())));
    !gate.spawn_region.is_dungeon() && !in_copy && targets(gate).next().is_some()
}

pub(crate) fn is_open(gate: &TeleportLocation, navmesh: &GlobalNavmesh) -> bool {
    targets(gate).any(|target| navmesh.has_region(target.spawn_region))
}

fn targets(gate: &TeleportLocation) -> impl Iterator<Item = &'static TeleportLocation> {
    let source = gate.ref_id;
    let links = WorldData::gate_links().iter().filter(move |link| link.source_id == source);
    links.filter_map(|link| Some(ends(link)?.1))
}

/// Where a player enters the game. Nobody starts in or under a cave without a floor, or in one
/// that no gate leads to: they start in their return town.
pub(crate) fn settle(position: Position, race: Race, saved: Option<u16>, navmesh: &Navmesh) -> Position {
    let place = position.position();
    if !place.region().is_dungeon() {
        return position;
    }
    // The shrines of the temple send away whoever may not be there.
    if super::egypt_temple::with_shrines(ways_in(navmesh), navmesh).contains_key(&place.region()) {
        if let Some(floor) = navmesh.dungeon_floor(place) {
            return Position::new(place.to_location().with_y(floor), position.rotation());
        }
    }
    recovery::player_return_point(race, saved, navmesh)
        .or_else(|| recovery::player_return_point(race, None, navmesh))
        .unwrap_or(position)
}

#[derive(SystemParam)]
pub(crate) struct Riders<'w> {
    #[cfg(feature = "riding-horses")]
    rides: Option<Res<'w, super::mounts::Rides>>,
    #[cfg(not(feature = "riding-horses"))]
    rides: std::marker::PhantomData<&'w ()>,
}

impl Riders<'_> {
    #[cfg(feature = "riding-horses")]
    pub(super) fn mounted(&self, player: Entity) -> bool {
        self.rides.as_ref().is_some_and(|rides| rides.mounted(player))
    }

    #[cfg(not(feature = "riding-horses"))]
    pub(super) fn mounted(&self, _: Entity) -> bool {
        false
    }
}

type Walker = (
    Entity,
    &'static Client,
    &'static mut Player,
    &'static Position,
    &'static Health,
    &'static Leveled,
    &'static PlayerInventory,
    &'static mut Visibility,
    &'static mut GoalTracker,
    &'static mut AgentStateQueue,
    Option<&'static PetKeeper>,
);

/// A gate without a building works as soon as somebody walks into its zone. The client sends no
/// request for it. Whoever arrives in a zone, or was refused there, has to leave it first.
fn enter_zone(
    mut players: Query<Walker, (Without<Recovery>, Without<ReturnPointSave>)>,
    mut known: Local<HashMap<Entity, Option<u16>>>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    exchanges: Option<Res<Exchanges>>,
    riders: Riders,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let before = std::mem::take(&mut *known);
    for (entity, client, mut player, position, health, level, bag, mut visibility, mut goals, mut queue, pets) in &mut players {
        if player.character.state != SpawningState::Finished || position.copy_number() != 0 {
            continue;
        }
        let zone = zone_at(position, &navmesh);
        known.insert(entity, zone);
        let Some(gate) = zone.filter(|_| before.get(&entity).is_some_and(|old| *old != zone)) else { continue };
        if health.is_dead() {
            continue;
        }
        let level = level.current_level();
        let links = WorldData::gate_links().iter().filter(|link| link.source_id == gate && link.cost == 0);
        let Some((link, target)) = links.filter_map(|link| Some((link, ends(link)?.1))).next() else { continue };
        let into_dungeon = target.spawn_region.is_dungeon();
        let refusal = if !link.available(level, settings.max_level) {
            Some(LEVEL_TOO_LOW)
        } else if pets.is_some_and(PetKeeper::has_cargo) {
            Some(WITH_TRANSPORT)
        } else if into_dungeon && riders.mounted(entity) {
            Some(WHILE_RIDING)
        } else if bag.busy() || exchanges.as_ref().is_some_and(|exchanges| exchanges.busy(entity)) {
            Some(BUSY)
        } else {
            None
        };
        if let Some(code) = refusal {
            client.send(GateTravelResult::Failure { code });
            continue;
        }
        let Some(destination) = recovery::gate_position(link.target_id, &navmesh)
            .filter(|place| !settings.disabled_regions.contains(&place.position().region().id()))
        else {
            continue;
        };
        player.reverse.recall(*position);
        let deadline = time.elapsed() + Duration::from_secs(settings.client_timeout.into());
        recovery::start_teleport(
            entity, client, &mut player, &mut visibility, &mut goals, &mut queue, destination, None, deadline, &mut commands,
        );
    }
}

#[cfg(test)]
#[path = "caves_tests.rs"]
mod tests;
