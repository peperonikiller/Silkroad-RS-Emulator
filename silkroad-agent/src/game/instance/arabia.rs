//! The two places of Arabia that are only there in copies: the Baghdad dungeon, which Kerim opens,
//! and the hideout of Kalia behind the desert of the thieves. They work like the depths of the
//! Pharaoh's Tomb. See docs/systems/arabia-dungeon.md.
use super::data::Arena;
use super::tomb::{Area, Depth};
use super::{Instances, Stage};
use crate::comp::monster::Monster;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::event::{EntityDeath, SpawnMonster};
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_definitions::Region;
use silkroad_game_base::Heading;

/// GATE_BAGH_TO_ARABIA_DUNGEON. It has no building, only a person.
pub(super) const KERIM_GATE: u16 = 249;
pub(super) const KERIM: u32 = 40489;
/// GATE_MONG_TO_BOSS, the building at the end of the Phantom Desert.
pub(crate) const HIDEOUT_GATE: u16 = 245;

const HIDEOUT: u16 = 0x8019;
const KALIA: u32 = 40415;
const TOOTH: u32 = 40410;

const fn part(name: &'static str, gate: u16, tomb: Depth) -> Arena {
    // LEVEL_MINIMUM_NUM is 121 for both.
    Arena {
        name, gate, manager: 0, party: true, levels: (121, u8::MAX), tomb: Some(tomb), trial: None, hole: None, vault: None,
        scene: None, shadows: false,
    }
}

const fn depth(
    world: u16, region: u16, arrival: Vector3<f32>, area: Area, exits: &'static [(u16, u32)], front: u16,
) -> Depth {
    Depth {
        world, region, arrival, area, exits, front, entries: 3, warnings: super::keep::BATTLEFIELD_WARNINGS, copies: 100,
        alone: false, named: false, tier: None,
    }
}

/// teleportdata.txt, teleportbuilding.txt, gameworlddata.txt, gameworldconfigdata.txt and
/// refregion.txt of Media.pk2.
pub(super) static PARTS: [Arena; 2] = [
    part("baghdad-dungeon", 246, depth(
        112, 23636, Vector3::new(1577., -430., 1105.), Area::Square(82..=86, 91..=94), &[(246, 40797), (247, 40798)], KERIM_GATE,
    )),
    part("kalia-hideout", 248, depth(
        113, HIDEOUT, Vector3::new(0., 7., 360.), Area::Regions(&[HIDEOUT]), &[(248, 40799)], HIDEOUT_GATE,
    )),
];

pub(super) fn parts() -> impl Iterator<Item = &'static Depth> {
    PARTS.iter().filter_map(|arena| arena.tomb.as_ref())
}

/// Whether this region is only there in copies.
pub(crate) fn in_arabia_dungeon(region: Region) -> bool {
    parts().any(|depth| depth.holds(region))
}

/// Whether nothing here comes back after its death.
pub(super) fn is_hideout(depth: &Depth) -> bool {
    depth.front == HIDEOUT_GATE
}

/// The client has two texts for the hideout: "Thieves have appeared. Defeat them." and "Kalia has
/// appeared with her subordinates." So Kalia, her two Teeth and the three thieves next to the Teeth
/// come after the others. Which ones belong to her is a local choice, by their places.
pub(super) fn comes_with_kalia(spawn: &NpcPosition) -> bool {
    [KALIA, TOOTH].contains(&spawn.npc_id) || spawn.x.abs() < 100. && (-310. ..-270.).contains(&spawn.z)
}

/// Brings Kalia as soon as no thief of the hideout is left.
pub(super) fn call_kalia(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(Entity, &Position, &Health), With<Monster>>,
    mut instances: ResMut<Instances>,
    time: Res<Time<Real>>,
    mut spawns: MessageWriter<SpawnMonster>,
) {
    let died: Vec<Entity> = deaths.read().map(|death| death.died.0).collect();
    let mut copies: Vec<u32> = died.iter().filter_map(|&dead| Some(monsters.get(dead).ok()?.1.copy_number())).collect();
    copies.sort_unstable();
    copies.dedup();
    let instances = &mut *instances;
    for number in copies {
        let Some(copy) = instances.copies.get_mut(&number) else { continue };
        if copy.stage != Stage::Waiting || !copy.arena.tomb.as_ref().is_some_and(is_hideout) {
            continue;
        }
        let Some(ground) = instances.tombs.as_ref().and_then(|tombs| tombs.get(&copy.arena.gate)) else { continue };
        let left = monsters.iter()
            .any(|(monster, place, health)| place.copy_number() == number && !health.is_dead() && !died.contains(&monster));
        if left {
            continue;
        }
        copy.stage = Stage::Fighting { wave: 1, since: time.elapsed() };
        for &(ref_id, place) in &ground.later {
            spawns.write(SpawnMonster {
                ref_id, location: place.to_location(), beside: Some(copy.anchor.beside(place, Heading(0.))), spawner: None, rarity: None,
            });
        }
    }
}
