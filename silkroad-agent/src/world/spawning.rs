use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, Dead};
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::{Monster, MonsterAiBundle, MonsterBundle, RandomStroll, SpawnedBy};
use crate::comp::npc::{NpcBundle, NpcMenu};
use crate::comp::pos::Position;
use crate::comp::spawner::Spawner;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::game::caves;
use crate::game::player_activity::PlayerActivity;
use crate::game::quest::StarterQuests;
use crate::game::recovery::ReturnGate;
use crate::world::WorldData;
use crate::world::monster_data::{is_town, nest_key, nest_rules, NestRules};
use bevy::prelude::*;
use cgmath::Vector3;
use id_pool::IdPool;
use rand::RngExt;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::type_id::{ObjectEntity, ObjectMonster, ObjectNonPlayer, ObjectNpc, ObjectType};
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, Heading, LocalPosition, Vector2Ext};
use silkroad_navmesh::region::GridRegion;
use silkroad_navmesh::GlobalNavmesh;
use std::cmp::min;
use std::collections::{HashMap, HashSet};
use tracing::trace;

type NpcSpawnKey = (u32, u16, u32, u32, u32);

fn npc_spawn_key(ref_id: u32, region: u16, x: f32, y: f32, z: f32) -> NpcSpawnKey {
    (ref_id, region, x.to_bits(), y.to_bits(), z.to_bits())
}

fn npc_headings() -> HashMap<NpcSpawnKey, u16> {
    include_str!("../../data/npc-rotations-1696.tsv")
        .lines()
        .map(|line| {
            let fields = line.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 6, "Invalid NPC heading row");
            let key = npc_spawn_key(
                fields[0].parse().unwrap(),
                fields[1].parse().unwrap(),
                fields[2].parse().unwrap(),
                fields[3].parse().unwrap(),
                fields[4].parse().unwrap(),
            );
            (key, fields[5].parse().unwrap())
        })
        .collect()
}

pub(crate) fn spawn_return_gates(
    navmesh: Res<Navmesh>,
    mut commands: Commands,
    mut id_pool: ResMut<EntityIdPool>,
) {
    for (gate, building, has_tax) in WorldData::return_gates() {
        let other_use = gate.respawn_point || WorldData::city_gate(&gate.code);
        if !navmesh.has_region(building.region) || !other_use && caves::is_entrance(gate) && !caves::is_open(gate, &navmesh) {
            continue;
        }
        let location = LocalPosition(
            building.region,
            Vector3::new(building.x as f32, building.y as f32, building.z as f32),
        );
        commands.spawn((
            GameEntity {
                ref_id: building.common.ref_id,
                unique_id: id_pool.request_id().expect("Should have ID available for teleport gate"),
            },
            Position::new(location.to_global(), Heading::from(0u16)),
            ReturnGate { teleport_id: gate.ref_id, has_tax },
        ));
    }
}

/// Whether monsters appear at this place on their own.
pub(crate) fn is_nest(spawn: &silkroad_data::npc_pos::NpcPosition, monster: &RefCharacterData) -> bool {
    matches!(
        ObjectType::from_type_id(&monster.common.type_id),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(ObjectMonster::General))))
    ) && monster.common.service
        && matches!(monster.rarity.kind(),
            EntityRarityType::Normal | EntityRarityType::Champion | EntityRarityType::Giant | EntityRarityType::Elite)
        && !is_town(spawn.region.into())
        // One row of the tomb has no place.
        && (spawn.x, spawn.y, spawn.z) != (0., 0., 0.)
}

fn same_spot(a: &silkroad_data::npc_pos::NpcPosition, b: &silkroad_data::npc_pos::NpcPosition) -> bool {
    (a.npc_id, a.region) == (b.npc_id, b.region)
        && [a.x - b.x, a.y - b.y, a.z - b.z].iter().all(|gap| gap.abs() < 2.0)
}

#[test]
fn only_the_same_npc_on_the_same_spot_counts_as_a_copy() {
    let npc = |npc_id, region, x| silkroad_data::npc_pos::NpcPosition { npc_id, region, x, y: 0.0, z: 5.0 };
    let one = npc(33_346, 32_484, 1196.37);
    assert!(same_spot(&one, &npc(33_346, 32_484, 1196.39)));
    for other in [npc(33_345, 32_484, 1196.37), npc(33_346, 32_485, 1196.37), npc(33_346, 32_484, 1236.37)] {
        assert!(!same_spot(&one, &other));
    }
}

pub(crate) fn spawn_npcs(
    npc_spawns: Res<NpcPositionList>,
    settings: Res<GameConfig>,
    mut commands: Commands,
    mut id_pool: ResMut<EntityIdPool>,
    mut starter_quests: ResMut<StarterQuests>,
) {
    let headings = npc_headings();
    let nests = nest_rules();
    let mut placed: Vec<&silkroad_data::npc_pos::NpcPosition> = Vec::new();
    for spawn in npc_spawns.iter() {
        let character_data = WorldData::characters()
            .find_id(spawn.npc_id)
            .expect("Could not find character data for NPC to spawn.");
        let type_id = ObjectType::from_type_id(&character_data.common.type_id)
            .expect("Could not create type id from type 4-tuple.");
        if let ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::NPC(npc_kind))) = type_id {
            // The client lists some NPCs of the instances once per instance, all on one spot.
            if placed.iter().any(|other| same_spot(other, spawn)) {
                continue;
            }
            placed.push(spawn);
            let (menu, option_mask) = match npc_kind {
                ObjectNpc::Standard => {
                    let is_warehouse = character_data.common.id.contains("_WAREHOUSE");
                    let is_gacha_machine = character_data.common.id.contains("_GACHA_MACHINE");
                    let trade = settings.systems.jobs && settings.systems.companions
                        && crate::game::jobs::merchants::additional_shop(spawn.npc_id, settings.systems.job_robbery);
                    let has_shop = trade || (WorldData::has_npc_shop(spawn.npc_id) && !is_warehouse && !is_gacha_machine);
                    let mut mask = WorldData::compute_npc_option_mask(has_shop, &character_data.common.id);
                    if settings.systems.jobs {
                        mask |= crate::game::jobs::npc_options(&character_data.common.id);
                    }
                    if !settings.systems.avatar_options {
                        mask &= !(1 << silkroad_protocol::world::NPC_MENU_BIT_AVATAR_MAGIC);
                    }
                    if !settings.systems.item_extras {
                        mask &= !(1 << silkroad_protocol::world::NPC_MENU_BIT_WITHDRAW_SKILL);
                    }
                    if settings.systems.fortress_war {
                        mask |= crate::game::fortress::npc_options(&character_data.common.id);
                    }
                    let menu = if has_shop { NpcMenu::Shop } else { NpcMenu::Standard };
                    (menu, mask)
                },
                // Pulleys and dungeon stones have no function yet, only a way out.
                _ => (NpcMenu::Special, 1 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END),
            };
            let key = npc_spawn_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
            let heading = headings.get(&key).copied().unwrap_or_default();
            let uid = id_pool.request_id().expect("Should have ID available for NPC");
            starter_quests.register_npc(spawn, uid);
            commands.spawn(NpcBundle::new(
                uid,
                spawn.npc_id,
                LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)),
                heading,
                menu,
                option_mask,
                Agent::from_character_data(character_data),
            ));
        } else if is_nest(spawn, character_data) {
            let pos = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            let position = Position::new(pos, Heading(0.0));
            let key = nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
            commands.spawn((Spawner::new(&settings.spawner, character_data, nests.get(&key).copied()), position));
        }
    }
}

pub(crate) fn spawn_monsters(
    mut query: Query<(Entity, &mut Spawner, &Position)>,
    mut commands: Commands,
    activity: Res<PlayerActivity>,
    settings: Res<GameConfig>,
    navmesh: Res<Navmesh>,
    mut id_pool: ResMut<EntityIdPool>,
    time: Res<Time>,
    despawn_query: Query<(Entity, &SpawnedBy)>,
) {
    let delta = time.delta();
    let active_regions: HashSet<Region> = activity
        .active_regions()
        .flat_map(|region| region.with_grid_neighbours())
        .collect();

    for (entity, mut spawner, position) in query.iter_mut() {
        let region = position.position().region();
        let near = active_regions.contains(&region)
            && (!region.is_dungeon() || activity.is_dungeon_part_active(position.location(), spawner.active));
        let should_be_active = settings.spawner.amount > 0 && near;
        if !spawner.active && should_be_active {
            trace!(spawner = ?entity, "Activating spawner");
            activate_spawner(entity, &mut spawner, position, &mut commands, &navmesh, &mut id_pool, &settings.disabled_regions);
        } else if spawner.active {
            if !should_be_active {
                trace!(spawner = ?entity, "Deactivating spawner");
                deactivate_spawner(entity, &mut spawner, &mut commands, &despawn_query);
            } else if spawner.should_spawn(delta) {
                let empty_spots = spawner.available_spots();
                let max_spawn = min(empty_spots, 3); // Spawn at most 3 at once
                let to_spawn = rand::rng().random_range(1..=max_spawn);

                let spawned_amount = spawn_n_monsters(
                    entity,
                    &mut commands,
                    &navmesh,
                    &mut id_pool,
                    &mut spawner,
                    position,
                    to_spawn,
                    &settings.disabled_regions,
                );
                spawner.increase_alive_by(spawned_amount);
            }
        }
    }
}

fn spawn_n_monsters(
    spawner_entity: Entity,
    commands: &mut Commands,
    navmesh: &Navmesh,
    id_pool: &mut IdPool,
    spawner: &mut Spawner,
    position: &Position,
    to_spawn: usize,
    disabled_regions: &HashSet<u16>,
) -> usize {
    (0..to_spawn)
        .filter_map(|_| {
            if position.location().region().is_dungeon() {
                return dungeon_position(position, spawner.radius, navmesh);
            }
            (0..8)
                .find_map(|_| to_position(generate_position(position, spawner.radius), navmesh, disabled_regions))
        })
        .map(|pos| {
            spawn_monster(
                spawner_entity,
                spawner.reference,
                id_pool.request_id().unwrap(),
                pos,
                position,
                spawner.nest,
                commands,
            );
        }).count()
}

fn activate_spawner(
    entity: Entity,
    spawner: &mut Spawner,
    position: &Position,
    commands: &mut Commands,
    navmesh: &Navmesh,
    id_pool: &mut IdPool,
    disabled_regions: &HashSet<u16>,
) {
    let spawned = spawn_n_monsters(
        entity,
        commands,
        navmesh,
        id_pool,
        spawner,
        position,
        spawner.target_amount,
        disabled_regions,
    );
    spawner.increase_alive_by(spawned);
    spawner.active = true;
}

fn deactivate_spawner(
    entity: Entity,
    spawner: &mut Spawner,
    commands: &mut Commands,
    despawn_query: &Query<(Entity, &SpawnedBy)>,
) {
    for (spawned_entity, spawned_by) in despawn_query.iter() {
        match spawned_by {
            SpawnedBy::Spawner(e) if *e == entity => {
                commands.entity(spawned_entity).despawn();
            },
            _ => {},
        }
    }
    spawner.deactivate();
}

fn generate_position(source_position: &Position, radius: f32) -> GlobalLocation {
    let vec = source_position.location().0.random_in_radius(radius);
    GlobalLocation(vec)
}

/// A place around the nest that a monster can walk to from there, or the nest itself.
fn dungeon_position(nest: &Position, radius: f32, navmesh: &Navmesh) -> Option<Position> {
    let floor = navmesh.dungeon_floor(nest.position())?;
    let place = (0..8).find_map(|_| {
        let location = generate_position(nest, radius);
        let height = navmesh.walk(nest, location, |_| true)?;
        Some(location.with_y(height))
    });
    let heading = Heading(rand::rng().random_range(0..360) as f32);
    Some(Position::new(place.unwrap_or(nest.location().with_y(floor)), heading))
}

fn to_position(location: GlobalLocation, navmesh: &GlobalNavmesh, disabled_regions: &HashSet<u16>) -> Option<Position> {
    let local = location.to_local();
    if local.0.is_dungeon() || is_town(local.0) || disabled_regions.contains(&local.0.id()) {
        return None;
    }
    let height = navmesh.mesh_ref_for(local.0)?.walkable_height(local.1.x, local.1.y)?;
    let pos = location.with_y(height);
    let heading = Heading(rand::rng().random_range(0..360) as f32);
    Some(Position::new(pos, heading))
}

fn spawn_monster(
    spawner: Entity,
    reference: &RefCharacterData,
    unique_id: u32,
    target_location: Position,
    nest_center: &Position,
    nest: Option<NestRules>,
    cmd: &mut Commands,
) {
    let spawn_center = target_location.location();
    let mut stroll = RandomStroll::new(spawn_center, 300.0, 10..60);
    stroll.center = nest_center.location();
    stroll.home_floor = Some(target_location.position().0.y).filter(|_| spawn_center.region().is_dungeon());
    let mut rarity = reference.rarity;
    if let Some(nest) = nest {
        stroll.radius = nest.radius;
        stroll.leash = nest.radius.max(nest.trace);
        if nest.proactive {
            stroll.sight = nest.sight;
        }
        if rarity == EntityRarityType::Normal && nest.champion_percent > 0 {
            let mut rng = rand::rng();
            // Follow SILKROAD_R_SHARD Tab_RefNest.nChampionGenPercentage strictly (0% nests stay Normal).
            let mut kind = EntityRarityType::Normal;
            if rng.random_range(0..100) < nest.champion_percent {
                // Official iSRO/SRO-R rules: Level 1-4 starter monsters never spawn Giant;
                // Level 5+ nests split champion/giant rolls (~10% Giant, ~90% Champion).
                kind = if reference.level >= 5 && rng.random_range(0..100) < 10 {
                    EntityRarityType::Giant
                } else {
                    EntityRarityType::Champion
                };
                stroll.sight = nest
                    .champion_sight
                    .filter(|s| *s > 0.0)
                    .unwrap_or_else(|| nest.sight.max(100.0));
            }
            // Official iSRO/SRO-R rules: Party monsters never spawn in Level 1-10 starter hunting zones.
            let is_party = rarity.is_party()
                || (reference.level >= 11 && rng.random_range(0..100) < 10);
            if is_party && stroll.sight == 0.0 && nest.proactive {
                stroll.sight = nest.sight.max(100.0);
            }
            rarity = silkroad_definitions::rarity::EntityRarity::new(is_party, kind);
        }
    }
    let hp_mult: u32 = match (rarity.is_party(), rarity.kind()) {
        (false, EntityRarityType::Champion) => 2,
        (false, EntityRarityType::Giant) => 20,
        (false, EntityRarityType::Elite) => 5,
        (true, EntityRarityType::Normal) => 6,
        (true, EntityRarityType::Champion) => 12,
        (true, EntityRarityType::Giant) => 40,
        (true, EntityRarityType::Elite) => 15,
        _ => 1,
    };
    let scaled_hp = reference.hp.saturating_mul(hp_mult).max(1);
    let bundle = MonsterBundle {
        monster: Monster {
            target: None,
            rarity,
        },
        health: Health::new(scaled_hp),
        position: target_location,
        entity: GameEntity {
            ref_id: reference.ref_id(),
            unique_id,
        },
        visibility: Visibility::with_radius(500.0),
        spawner: SpawnedBy::Spawner(spawner),
        navigation: Agent::from_character_data(reference),
        state_queue: AgentStateQueue::default(),
        movement_state: MovementState::default_monster(),
        damage_receiver: DamageReceiver::default(),
        status: ActiveStatusEffects::default(),
    };

    let ai_bundle = MonsterAiBundle {
        stroll,
        goal: GoalTracker::default(),
    };

    cmd.spawn((bundle, ai_bundle));
}

pub(crate) fn collect_monster_deaths(
    mut spawner_query: Query<&mut Spawner>,
    entity_query: Query<&SpawnedBy, (With<Monster>, Added<Dead>)>,
) {
    for spawned_by in entity_query.iter() {
        let SpawnedBy::Spawner(e) = spawned_by else {
            continue;
        };

        let Ok(mut spawner) = spawner_query.get_mut(*e) else {
            continue;
        };

        spawner.decrease_alive();
    }
}
