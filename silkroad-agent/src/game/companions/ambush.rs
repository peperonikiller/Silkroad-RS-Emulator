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
use cgmath::MetricSpace;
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

fn wave_size(amount: u32, factor: u32, double: bool) -> u8 {
    let attackers = amount.div_ceil(factor.max(1)).min(8) as u8;
    if double {
        attackers * 2
    } else {
        attackers
    }
}

// Only living, dressed escorts in the same area influence a personal wave.
fn party_risk(owner: u8, escorts: impl Iterator<Item = u8>, cargo: u8) -> (u8, u8) {
    escorts.fold((owner, cargo), |(level, count), ally| {
        (level.max(ally), (count + 1).min(8))
    })
}

fn freight(model: u32, target: bool, boxes: u16, danger: u32, safe: bool) -> u32 {
    match (model, target) {
        (35752..=35754, true) => u32::from(boxes),
        (35755..=35761, false) if !safe => danger,
        _ => 0,
    }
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
    fn ready(&mut self, id: Entity, now: Duration, busy: bool, interval: Duration) -> bool {
        let due = self.due.entry(id).or_insert(now + interval);
        if busy || now < *due {
            return false;
        }
        *due = now + interval;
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
        Option<&crate::game::quest::QuestJournal>,
    )>,
    parties: Option<Res<crate::game::party::Parties>>,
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
    let rates = jobs::rates();
    let mut eligible = HashSet::new();
    let mut rng = rng();
    for (id, cart, object, pos, hp) in &carts {
        if cart.in_town || hp.is_dead() || pos.location().region().is_dungeon() {
            continue;
        }
        let owner = cart.owner;
        let Ok((player, level, health, place, keeper, bag, career, journal)) = players.get(owner) else {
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
        if active.pet != super::summons::CALLED || keeper.get(active.pet).is_none() {
            continue;
        }
        let freight = freight(
            object.ref_id,
            career.target_trade,
            career.boxes,
            journal.map_or(0, |q| q.job_freight(jobs::job_type(job))),
            journal.is_some_and(crate::game::quest::QuestJournal::safe_mode),
        );
        let risk = wave_size(freight, rates.factor as u32, false);
        if risk == 0 {
            continue;
        }
        eligible.insert(id);
        if !schedule.ready(
            id,
            now,
            raiders.iter().any(|r| r.cart == id),
            Duration::from_secs(rates.wave as u64),
        ) {
            continue;
        }
        let escorts = parties
            .as_ref()
            .and_then(|p| p.members(owner))
            .unwrap_or_default()
            .iter()
            .filter(|&&e| e != owner)
            .filter_map(|&e| {
                let (ally, rank, hp, location, _, kit, _, quest) = players.get(e).ok()?;
                (ally.user.job == job
                    && ally.character.state == SpawningState::Finished
                    && !hp.is_dead()
                    && jobs::side_of(kit) == Some(jobs::job_type(job))
                    && !quest.is_some_and(crate::game::quest::QuestJournal::safe_mode)
                    && !super::raid::in_town(pos, Some(location))
                    && pos.distance_to(location) <= 1000.0 * 1000.0)
                    .then(|| rank.current_level())
            });
        let (level, count) = party_risk(level.current_level(), escorts, risk);
        let outside_gate = |point: GlobalLocation| {
            !WorldData::teleports().values().any(|gate| {
                gate.active
                    && gate.spawn_region == point.region()
                    && crate::game::recovery::teleport_position(gate)
                        .location()
                        .0
                        .distance2(point.0)
                        < 100.0 * 100.0
            })
        };
        let double = rng.random_range(0..100) < rates.double;
        let variant = rng.random_range(0..10);
        for i in 0..if double { count * 2 } else { count } {
            let Some(location) = (0..8)
                .map(|_| GlobalLocation(pos.location().0.random_in_radius(100.0)))
                .find(|p| {
                    outside_gate(*p)
                        && !p.region().is_dungeon()
                        && mesh
                            .raider_walk(pos.position(), *p, |step| !is_town(step.region()))
                            .is_some()
                })
            else {
                continue;
            };
            let Some(ref_id) = enemy(job, level.min(140), (variant + u32::from(i)) % 10) else {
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
fn personal_road_encounters() {
    assert_eq!(freight(35752, true, 60, 0, false), 60);
    assert_eq!(freight(35752, false, 60, 0, false), 0);
    assert_eq!(freight(35755, false, 60, 15, true), 0);
    assert_eq!(freight(35755, false, 60, 15, false), 15);
    assert_eq!(freight(35755, true, 60, 15, false), 0);
    assert_eq!(freight(42, false, 60, 15, false), 0);
    assert_eq!(party_risk(73, [42, 95, 68].into_iter(), 3), (95, 6));
    assert_eq!(party_risk(100, [42, 95, 68].into_iter(), 7), (100, 8));
}

#[test]
fn risk_and_wave_cadence() {
    assert_eq!(
        [0, 1, 24, 25, 60, 120, 999].map(|n| wave_size(n, 24, false)),
        [0, 1, 1, 2, 3, 5, 8]
    );
    assert_eq!(wave_size(60, 24, true), 6);
    let mut waves = Schedule::default();
    let mut ready = |s, busy| {
        waves.ready(
            Entity::PLACEHOLDER,
            Duration::from_secs(s),
            busy,
            Duration::from_secs(60),
        )
    };
    assert!(!ready(0, false));
    assert!(!ready(59, false));
    assert!(ready(60, false));
    assert!(!ready(119, false));
    assert!(!ready(120, true));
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
