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
use crate::game::desert;
use crate::game::instance;
use crate::comp::player::Player;
use crate::game::party::{in_range, Parties};
use crate::game::player_activity::PlayerActivity;
use crate::game::quest::{crowd, is_quarry, StarterQuests};
use crate::game::recovery::ReturnGate;
use crate::world::WorldData;
use crate::world::monster_data::{is_town, nest_key, nest_rules, NestRules};
use bevy::prelude::*;
use cgmath::Vector3;
use id_pool::IdPool;
use rand::RngExt;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::type_id::{ObjectEntity, ObjectMonster, ObjectNonPlayer, ObjectNpc, ObjectType};
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, Heading, LocalPosition, Vector2Ext};
use silkroad_navmesh::region::GridRegion;
use silkroad_navmesh::GlobalNavmesh;
use std::cmp::min;
use std::collections::{HashMap, HashSet};
use tracing::trace;

pub(crate) type NpcSpawnKey = (u32, u16, u32, u32, u32);

pub(crate) fn npc_spawn_key(ref_id: u32, region: u16, x: f32, y: f32, z: f32) -> NpcSpawnKey {
    (ref_id, region, x.to_bits(), y.to_bits(), z.to_bits())
}

pub(crate) fn npc_headings() -> HashMap<NpcSpawnKey, u16> {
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
    settings: Res<GameConfig>,
    mut commands: Commands,
    mut id_pool: ResMut<EntityIdPool>,
) {
    for (gate, building, has_tax) in WorldData::return_gates() {
        // It leads only into copies.
        if instance::closed(gate.ref_id, &settings) {
            continue;
        }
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

/// Whether monsters appear at this place on their own. Of the quest monsters only those that an
/// offered quest hunts.
pub(crate) fn is_nest(spawn: &silkroad_data::npc_pos::NpcPosition, monster: &RefCharacterData) -> bool {
    let kind = match ObjectType::from_type_id(&monster.common.type_id) {
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(kind)))) => kind,
        _ => return false,
    };
    (kind == ObjectMonster::General || kind == ObjectMonster::Quest && is_quarry(spawn.npc_id))
        && monster.common.service
        && matches!(monster.rarity.kind(),
            EntityRarityType::Normal | EntityRarityType::Champion | EntityRarityType::Giant | EntityRarityType::Elite)
        && !is_town(spawn.region.into())
        // One row of the tomb has no place.
        && (spawn.x, spawn.y, spawn.z) != (0., 0., 0.)
}

pub(crate) fn same_spot(a: &silkroad_data::npc_pos::NpcPosition, b: &silkroad_data::npc_pos::NpcPosition) -> bool {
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
    // These maps are only there in copies.
    let copied = |region: u16| {
        let region = region.into();
        instance::in_forgotten(region) || instance::in_temple(region) || instance::in_arabia_dungeon(region)
            || instance::in_shadows(region) || instance::in_cave(region)
    };
    for spawn in npc_spawns.iter().filter(|spawn| !copied(spawn.region)) {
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
                    // The survival counter lists a special currency we cannot debit.
                    // Its arena registration is added separately for each viewer.
                    let guild = silkroad_protocol::local_guild::is_guild_manager(&character_data.common.id);
                    let has_shop = trade || (WorldData::has_npc_shop(spawn.npc_id)
                        && !is_warehouse && !is_gacha_machine
                        && spawn.npc_id != silkroad_protocol::world::SURVIVAL_MANAGER_REF
                        && (!guild || settings.systems.guild_extras));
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
                        mask |= crate::game::fortress::npc_options(&character_data.common.id)
                            | crate::game::fortress::war_options(spawn.npc_id, &character_data.common.id, &settings.fortress);
                    }
                    let menu = if has_shop { NpcMenu::Shop } else { NpcMenu::Standard };
                    (menu, mask)
                },
                // Dungeon stones have no function yet, only a way out.
                _ => {
                    let mut mask = 1 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END;
                    if settings.systems.fortress_war {
                        mask |= crate::game::fortress::war_options(spawn.npc_id, &character_data.common.id, &settings.fortress);
                    }
                    (NpcMenu::Special, mask)
                },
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
        } else if !crate::game::statues::trap(spawn.npc_id)
            && is_nest(spawn, character_data)
            && !instance::in_tomb(spawn.region.into())
            && desert::belongs(spawn.region.into(), character_data.level, settings.max_level)
        {
            // The monsters of the tomb only stand in its copies.
            let pos = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            let position = Position::new(pos, Heading(0.0));
            let key = nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
            let mut spawner = Spawner::new(&settings.spawner, character_data, nests.get(&key).copied());
            spawner.target_amount = crowd(spawn.npc_id, spawner.target_amount);
            commands.spawn((spawner, position));
        }
    }
}

#[cfg(test)]
#[path = "jangan_tests.rs"]
mod jangan_tests;

// Check the rolled point, not just the nest or one of its active neighbouring regions.
fn near_sharing_party(point: &Position, pairs: &[(&Position, &Position)]) -> bool {
    pairs.iter().any(|&(a, b)| in_range(point, a) && in_range(point, b))
}

fn sharing_pairs<'a>(
    parties: &Parties,
    active: impl Iterator<Item = (Entity, &'a Position)>,
) -> Vec<(&'a Position, &'a Position)> {
    let mut pairs = Vec::new();
    let mut seen = std::collections::HashMap::new();
    for (entity, position) in active {
        let Some(group) = parties.exp_share_members(entity) else { continue };
        for other in group {
            if let Some(&prior) = seen.get(other) {
                if in_range(position, prior) {
                    pairs.push((prior, position));
                }
            }
        }
        seen.insert(entity, position);
    }
    pairs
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
    parties: Res<Parties>,
    players: Query<(Entity, &Player, &Position, &Health)>,
) {
    let pairs = sharing_pairs(&parties, players.iter().filter_map(|(id, player, position, health)| {
        (player.character.state == silkroad_game_base::SpawningState::Finished && !health.is_dead())
            .then_some((id, position))
    }));
    let delta = time.delta();
    // A player in a copy of a map wakes nothing in the open world or in another copy.
    let active_regions: HashSet<(u32, Region)> = activity
        .active_regions()
        .flat_map(|(copy, region)| region.with_grid_neighbours().map(move |region| (copy, region)))
        .collect();

    for (entity, mut spawner, position) in query.iter_mut() {
        let region = position.position().region();
        let near = active_regions.contains(&(position.copy_number(), region))
            && (!region.is_dungeon() || activity.is_dungeon_part_active(position, spawner.active));
        let should_be_active = settings.spawner.amount > 0 && near;
        if !spawner.active && should_be_active {
            trace!(spawner = ?entity, "Activating spawner");
            activate_spawner(entity, &mut spawner, position, &mut commands, &navmesh, &mut id_pool, &settings.disabled_regions, &pairs);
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
                    &pairs,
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
    pairs: &[(&Position, &Position)],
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
            let pos = position.beside(pos.position(), pos.rotation());
            // PARTYMONSTER_SPAWN is off in the Pharaoh's Tomb and the Forgotten World. The
            // monsters of the Cave of Discipline have ranks of their own.
            let ranks = position.copy_number() == 0 || instance::has_party_monsters(spawner.reference);
            let sharing = ranks && near_sharing_party(&pos, pairs);
            spawn_monster(
                spawner_entity,
                spawner.reference,
                id_pool.request_id().unwrap(),
                pos,
                position,
                spawner.nest,
                sharing,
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
    pairs: &[(&Position, &Position)],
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
        pairs,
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

// 1.696 target window CE2495 selects the rank first, then CE2DBB applies
// the party multiplier to that maximum. Keep current and maximum in lockstep.
pub(crate) fn monster_health(base: u32, rarity: EntityRarity) -> Health {
    let rank = match rarity.kind() {
        EntityRarityType::Champion => 2,
        EntityRarityType::Giant => 20,
        EntityRarityType::Elite if !rarity.is_party() => 5, // Keep ordinary nest balance unchanged.
        EntityRarityType::Elite => 4,
        EntityRarityType::Titan => 100,
        EntityRarityType::Strong => 30,
        _ => 1,
    };
    let factor = if rarity.is_party() { rank * 10 } else { rank };
    Health::new(base.saturating_mul(factor).max(1))
}

fn spawn_monster(
    spawner: Entity,
    reference: &RefCharacterData,
    unique_id: u32,
    target_location: Position,
    nest_center: &Position,
    nest: Option<NestRules>,
    sharing: bool,
    cmd: &mut Commands,
) {
    let spawn_center = target_location.location();
    let mut stroll = RandomStroll::new(spawn_center, 300.0, 10..60);
    stroll.center = nest_center.location();
    stroll.home_floor = Some(target_location.position().0.y).filter(|_| spawn_center.region().is_dungeon());
    let mut kind = reference.rarity.kind();
    if let Some(nest) = nest {
        stroll.radius = nest.radius;
        stroll.leash = nest.radius.max(nest.trace);
        if nest.proactive {
            stroll.sight = nest.sight;
        }
        if kind == EntityRarityType::Normal && nest.champion_percent > 0 {
            let mut rng = rand::rng();
            // Follow SILKROAD_R_SHARD Tab_RefNest.nChampionGenPercentage strictly (0% nests stay Normal).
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
        }
    }
    // Retain the existing starter protection and 10% roll. Even a party-tagged
    // template cannot produce a party variant for solo or distribution players.
    let is_party = sharing && reference.level >= 11
        && (reference.rarity.is_party() || rand::rng().random_range(0..100) < 10);
    let rarity = EntityRarity::new(is_party, kind);
    let bundle = MonsterBundle {
        monster: Monster {
            target: None,
            rarity,
        },
        health: monster_health(reference.hp, rarity),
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

#[cfg(test)]
mod party_tests {
    use super::*;

    fn point(x: f32) -> Position {
        Position::new(LocalPosition(25255u16.into(), Vector3::new(x, 0., 200.)).to_global(), Heading(0.))
    }

    #[test]
    fn only_a_close_xp_pair_qualifies_a_nearby_spawn() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let (one, two, far) = (point(10.), point(760.), point(761.));
        for settings in 0..=7 {
            let party = Parties::for_test(&[a, b], settings);
            assert!(sharing_pairs(&party, [(a, &one)].into_iter()).is_empty());
            assert!(sharing_pairs(&party, [(a, &one), (b, &far)].into_iter()).is_empty());
            let pairs = sharing_pairs(&party, [(a, &one), (b, &two)].into_iter());
            assert_eq!(near_sharing_party(&two, &pairs), settings & 1 != 0);
            assert!(!near_sharing_party(&far, &pairs));
        }
    }

    #[test]
    fn party_tagged_nest_respects_the_party_and_starter_rules_on_spawn() {
        let mut world = World::new();
        let nest = world.spawn_empty().id();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let (one, two) = (point(100.), point(600.));
        // A tagged template makes the eligible result deterministic without changing the roll.
        for (level, settings, x, expected) in [
            (10, 5, 200., false),
            (11, 4, 200., false),
            (11, 6, 200., false),
            (11, 5, 851., false),
            (11, 5, 850., true),
        ] {
            let mut mob = crate::game::exp::tests::test_mob(level, 1000);
            mob.rarity = EntityRarity::new(true, EntityRarityType::Champion);
            let party = Parties::for_test(&[a, b], settings);
            let pairs = sharing_pairs(&party, [(a, &one), (b, &two)].into_iter());
            let at = point(x);
            let near = near_sharing_party(&at, &pairs);
            spawn_monster(nest, &mob, 42, at, &one, None, near, &mut world.commands());
            world.flush();
            let (id, monster, hp) = world.query::<(Entity, &Monster, &Health)>().single(&world).unwrap();
            assert_eq!(monster.rarity.is_party(), expected);
            assert_eq!(hp.current_health, hp.max_health);
            assert_eq!(hp.max_health, if expected { 2000 } else { 200 });
            world.despawn(id);
        }
    }

    #[test]
    #[ignore = "manual sampling of natural party rolls, run with --nocapture"]
    fn sample_natural_party_spawns() {
        let mut world = World::new();
        let nest = world.spawn_empty().id();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let (one, two) = (point(100.), point(600.));
        let mob = crate::game::exp::tests::test_mob(14, 329);
        let mut query = world.query::<(Entity, &Monster, &Health)>();
        for (settings, x) in [(4, 200.), (6, 200.), (5, 851.), (5, 850.)] {
            let party = Parties::for_test(&[a, b], settings);
            let pairs = sharing_pairs(&party, [(a, &one), (b, &two)].into_iter());
            let at = point(x);
            let near = near_sharing_party(&at, &pairs);
            let mut count = 0;
            for uid in 1..=10_000 {
                spawn_monster(nest, &mob, uid, at, &one, None, near, &mut world.commands());
                world.flush();
                let (id, monster, hp) = query.single(&world).unwrap();
                assert_eq!(hp.current_health, hp.max_health);
                if monster.rarity.is_party() {
                    assert_eq!(hp.max_health, mob.hp * 10);
                    count += 1;
                }
                world.despawn(id);
            }
            println!("settings={settings} x={x} party={count}/10000");
            if settings == 5 && x == 850. {
                assert!((700..=1300).contains(&count));
            } else {
                assert_eq!(count, 0);
            }
        }
    }

    #[test]
    fn party_targets_start_full_at_the_displayed_maximum() {
        use EntityRarityType::*;
        for (rank, factor) in [(Normal, 10), (Champion, 20), (Giant, 200), (Elite, 40)] {
            let hp = monster_health(121, EntityRarity::new(true, rank));
            assert_eq!((hp.current_health, hp.max_health), (121 * factor, 121 * factor));
        }
        assert_eq!(monster_health(u32::MAX, EntityRarity::new(true, Giant)).current_health, u32::MAX);
    }
}
