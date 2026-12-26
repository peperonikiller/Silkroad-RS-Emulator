//! Local encounter estimates. Only loaded transports on the open road
//! attract an opposing wave. A wave belongs to one visible cart.
use super::{raid::Cart, Companions, Kind, PetKeeper};
use crate::comp::{
    exp::Leveled, inventory::PlayerInventory, monster::SpawnedBy, player::Player, pos::Position, GameEntity, Health,
};
use crate::event::SpawnMonster;
use crate::ext::Navmesh;
use crate::game::jobs::{self, Career};
use crate::world::{monster_data::is_town, WorldData};
use bevy::prelude::*;
use rand::{rng, RngExt};
use silkroad_game_base::{GlobalLocation, SpawningState, Vector2Ext};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

#[derive(Component)]
pub(crate) struct Raider {
    pub owner: Entity,
    pub cart: Entity,
}

fn stars(amount: u32, capacity: u32) -> u8 {
    if amount == 0 || capacity == 0 {
        return 0;
    }
    1 + [14, 32, 50, 75]
        .into_iter()
        .filter(|&limit| amount * 100 > capacity * limit)
        .count() as u8
}

fn enemy(job: i16, level: u8, variant: u32) -> Option<u32> {
    let side = match job {
        1 => "THIEF",
        2 => "HUNTER",
        _ => return None,
    };
    for i in 0..10 {
        let index = u32::from(level.saturating_sub(1)) * 10 + (variant + i) % 10 + 1;
        let Some(data) = WorldData::characters().find_code(&format!("MOB_{side}_NPC_{index:04}")) else {
            continue;
        };
        let ref_id = data.common.ref_id;
        if data.level == level
            && data.hp > 0
            && crate::game::attack::Attack::find_attack_for_monster(GameEntity { unique_id: 0, ref_id }).is_some()
        {
            return Some(ref_id);
        }
    }
    None
}

#[derive(Default)]
pub(crate) struct Schedule {
    next: Duration,
    due: HashMap<Entity, Duration>,
}

impl Schedule {
    fn ready(&mut self, id: Entity, now: Duration, busy: bool) -> bool {
        let due = self.due.entry(id).or_insert(now + Duration::from_secs(45));
        if busy || now < *due {
            return false;
        }
        *due = now + Duration::from_secs(90);
        true
    }
}

pub(crate) fn waves(
    time: Res<Time>,
    mut schedule: Local<Schedule>,
    carts: Query<(Entity, &Cart, &GameEntity, &Position, &Health)>,
    players: Query<(
        &Player,
        &Leveled,
        &Health,
        &Position,
        &PetKeeper,
        &PlayerInventory,
        &Career,
    )>,
    raiders: Query<&Raider>,
    companions: Res<Companions>,
    mesh: Res<Navmesh>,
    mut spawn: MessageWriter<SpawnMonster>,
) {
    let now = time.elapsed();
    if now < schedule.next {
        return;
    }
    schedule.next = now + Duration::from_secs(2);
    let mut eligible = HashSet::new();
    let mut rng = rng();
    for (id, cart, object, pos, hp) in &carts {
        if cart.in_town || hp.is_dead() || pos.location().region().is_dungeon() {
            continue;
        }
        let owner = cart.owner;
        let Ok((player, level, health, place, keeper, bag, career)) = players.get(owner) else {
            continue;
        };
        let job = player.user.job;
        if health.is_dead()
            || player.character.state != SpawningState::Finished
            || super::raid::in_town(pos, Some(place))
            || jobs::side_of(bag) != Some(jobs::job_type(job))
        {
            continue;
        }
        let Some(active) = companions.0.get(&(owner, Kind::Transport)) else {
            continue;
        };
        if active.hidden || active.ending || active.object != *object || !active.viewers.contains(&owner) {
            continue;
        }
        let Some(pet) = keeper.get(active.pet) else { continue };
        let risk = if career.target_trade && active.pet == super::summons::CALLED {
            stars(u32::from(career.boxes), 120)
        } else {
            stars(
                pet.bag.items().map(|(_, item)| u32::from(item.stack_size())).sum(),
                u32::from(pet.bag.size()) * 40,
            )
        };
        if risk == 0 {
            continue;
        }
        eligible.insert(id);
        if !schedule.ready(id, now, raiders.iter().any(|r| r.cart == id)) {
            continue;
        }
        let level = level.current_level().saturating_add(risk - 1).min(140);
        for i in 0..rng.random_range(risk..=2 * risk) {
            let Some(location) = (0..8)
                .map(|_| GlobalLocation(pos.location().0.random_in_radius(100.0)))
                .find(|p| !is_town(p.region()) && mesh.walkable_height_near(*p, pos.position().y).is_some())
            else {
                continue;
            };
            let Some(ref_id) = enemy(job, level, rng.random_range(0..10)) else {
                continue;
            };
            let target = if i % 2 == 0 { id } else { owner };
            spawn.write(SpawnMonster {
                ref_id,
                location,
                beside: Some(*pos),
                rarity: None,
                spawner: Some(SpawnedBy::Ambush {
                    owner,
                    cart: id,
                    target,
                }),
            });
        }
    }
    schedule.due.retain(|id, _| eligible.contains(id));
}

#[test]
fn risk_and_wave_cadence() {
    assert_eq!(
        [0, 1, 14, 15, 32, 33, 50, 51, 75, 76, 100].map(|n| stars(n, 100)),
        [0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]
    );
    assert_eq!(stars(1, 0), 0);
    let mut waves = Schedule::default();
    let mut ready = |s, busy| waves.ready(Entity::PLACEHOLDER, Duration::from_secs(s), busy);
    assert!(!ready(0, false));
    assert!(!ready(44, false));
    assert!(ready(45, false));
    assert!(!ready(134, false));
    assert!(!ready(135, true));
    assert!(ready(150, false));
}

#[test]
#[ignore = "requires official 1.696 media"]
fn both_factions_have_working_road_enemies() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
        .unwrap();
    WorldData::load_data_from(&media).unwrap();
    for level in 1..=140 {
        for job in [1, 2] {
            assert!(enemy(job, level, 0).is_some(), "missing enemy at {job}/{level}");
        }
    }
}
