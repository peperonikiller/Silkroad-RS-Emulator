use crate::agent::state::Dead;
use crate::comp::monster::{Monster, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{EntityDeath, SpawnMonster, UniqueKilledEvent};
use crate::ext::Navmesh;
use crate::world::WorldData;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use cgmath::{Vector2, Vector3};
use rand::prelude::IndexedRandom;
use rand::{RngExt, rng};
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_game_base::{GlobalLocation, LocalPosition, SpawningState};
use silkroad_protocol::world::GameNotification;
use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;
use std::time::Duration;
use tracing::debug;

/// Tracks Unique Boss HP-threshold minion summon waves (mirrors SR_GameServer.exe
/// `CAISkill_Unique_Summon_A/B/C` at 80% / 50% / 20% HP).
#[derive(Component, Default, Copy, Clone, Debug)]
pub(crate) struct UniqueSummonState {
    pub wave_80: bool,
    pub wave_50: bool,
    pub wave_20: bool,
}

fn escort_codes_for_unique(unique_code: &str) -> &'static [&'static str] {
    match unique_code {
        "MOB_CH_TIGERWOMAN" => &["MOB_CH_TIGER", "MOB_CH_BLACKTIGER"],
        "MOB_EU_KERBEROS" => &["MOB_EU_WOLF", "MOB_EU_HUNGRYWOLF"],
        "MOB_AM_IVY" => &["MOB_AM_SEAGULL", "MOB_AM_BLOODYWOLF"],
        "MOB_OA_URUCHI" => &["MOB_OA_THIEF", "MOB_OA_THIEFBOWMAN"],
        "MOB_KK_ISYUTARU" => &["MOB_KK_YETI", "MOB_KK_DEVILYETI"],
        "MOB_TK_BONELORD" => &["MOB_TK_MUJIGI", "MOB_TK_UJIGI"],
        "MOB_RM_TAHOMET" => &["MOB_RM_ROC_SOLDIER", "MOB_RM_SHAKRAM"],
        _ => &[],
    }
}

fn summon_count(min: u8, max: u8, remaining: usize, rng: &mut impl rand::Rng) -> usize {
    if min > max || remaining == 0 {
        return 0;
    }
    usize::from(rng.random_range(min..=max)).min(remaining)
}

#[test]
fn bounded_summon_count() {
    let mut r = rng();
    assert_eq!(summon_count(4, 3, 32, &mut r), 0);
    assert_eq!(summon_count(8, 8, 5, &mut r), 5);
    assert_eq!(summon_count(3, 3, 32, &mut r), 3);
}

// Regional spawns bypass do_spawn_mobs. Index summon skills once, then inspect
// new monsters only. Escorts cannot create additional waves.
pub(super) fn initialize_summoners(
    mut commands: Commands,
    mut index: Local<Option<HashSet<u32>>>,
    added: Query<(Entity, &GameEntity, &Monster, &SpawnedBy), (Added<Monster>, Without<UniqueSummonState>)>,
) {
    let skills = index.get_or_insert_with(|| {
        WorldData::skills()
            .iter()
            .filter(|s| {
                s.params.iter().any(
                    |p| matches!(p,silkroad_data::skilldata::SkillParam::SummonMonster{rows,..} if !rows.is_empty()),
                )
            })
            .map(|s| s.ref_id)
            .collect()
    });
    for (e, id, mob, parent) in &added {
        if matches!(parent, SpawnedBy::Monster(_) | SpawnedBy::Player(_)) {
            continue;
        }
        if matches!(mob.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
            || WorldData::characters()
                .find_id(id.ref_id)
                .is_some_and(|c| c.skills.iter().any(|k| skills.contains(k)))
        {
            commands.entity(e).try_insert(UniqueSummonState::default());
        }
    }
}

pub(super) fn cleanup_escorts(
    mut commands: Commands,
    escorts: Query<(Entity, &SpawnedBy), (With<Monster>, Without<crate::comp::Despawn>)>,
    alive: Query<&Health, (With<Monster>, Without<Dead>)>,
) {
    for (e, parent) in &escorts {
        if let SpawnedBy::Monster(owner) = parent {
            if !alive.get(*owner).is_ok_and(|hp| !hp.is_dead()) {
                commands
                    .entity(e)
                    .try_insert(crate::comp::Despawn::despawn_after_seconds(1));
            }
        }
    }
}

pub(crate) fn unique_minion_waves(
    nav: Res<Navmesh>,
    mut uniques: Query<
        (Entity, &GameEntity, &Position, &Health, &mut UniqueSummonState),
        (With<Monster>, Without<Dead>),
    >,
    mut spawner: MessageWriter<SpawnMonster>,
) {
    let characters = WorldData::characters();
    let mut rng = rng();

    for (boss_ent, game_entity, pos, health, mut summon_state) in uniques.iter_mut() {
        if health.is_dead() || health.max_health == 0 {
            continue;
        }
        let hp_pct = (u64::from(health.current_health) * 100 / u64::from(health.max_health)) as u8;
        let trigger_wave = if !summon_state.wave_80 && hp_pct <= 80 {
            summon_state.wave_80 = true;
            Some(3usize)
        } else if !summon_state.wave_50 && hp_pct <= 50 {
            summon_state.wave_50 = true;
            Some(4usize)
        } else if !summon_state.wave_20 && hp_pct <= 20 {
            summon_state.wave_20 = true;
            Some(5usize)
        } else {
            None
        };

        let Some(minion_count) = trigger_wave else {
            continue;
        };
        let Some(boss_def) = characters.find_id(game_entity.ref_id) else {
            continue;
        };

        let candidate_ids: Vec<u32> = escort_codes_for_unique(boss_def.code())
            .iter()
            .filter_map(|code| characters.find_code(code).map(|c| c.ref_id()))
            .collect();
        use EntityRarityType::{Champion, Elite, Giant, Normal, Strong, Titan};
        use silkroad_data::skilldata::SkillParam;
        let wave = minion_count - 3;
        let skills = WorldData::skills();
        let tables: Vec<_> = boss_def
            .skills
            .iter()
            .filter_map(|id| skills.find_id(*id))
            .flat_map(|s| s.params.iter())
            .filter_map(|p| match p {
                SkillParam::SummonMonster { rows, .. } => Some(rows),
                _ => None,
            })
            .collect();
        let code = format!(
            "MSKILL_{}_SUMMON{:02}",
            boss_def.code().trim_start_matches("MOB_"),
            wave + 1
        );
        let table = tables
            .get(wave)
            .copied()
            .or_else(|| {
                skills.find_code(&code).and_then(|s| {
                    s.params.iter().find_map(|p| match p {
                        SkillParam::SummonMonster { rows, .. } => Some(rows),
                        _ => None,
                    })
                })
            })
            .or_else(|| tables.last().copied());
        let mut plan = Vec::new();
        if let Some(rows) = table {
            // Never cycle the last summon repeatedly for ordinary monsters.
            if wave >= tables.len()
                && !matches!(
                    boss_def.rarity.kind(),
                    EntityRarityType::Unique | EntityRarityType::Unique2
                )
            {
                continue;
            }
            for row in rows {
                let Ok(kind @ (Normal | Champion | Giant | Elite | Strong | Titan)) =
                    EntityRarityType::try_from(row.rarity)
                else {
                    continue;
                };
                let Some(def) = characters.find_id(row.ref_id) else {
                    continue;
                };
                if !def.code().starts_with("MOB_")
                    || row.ref_id == game_entity.ref_id
                    || matches!(def.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
                {
                    continue;
                }
                let n = summon_count(row.min, row.max, 32 - plan.len(), &mut rng);
                plan.extend(std::iter::repeat_n((row.ref_id, kind), n));
            }
        } else {
            plan.extend(
                candidate_ids
                    .into_iter()
                    .cycle()
                    .take(minion_count)
                    .map(|id| (id, Normal)),
            );
        }
        let minion_count = plan.len();
        let origin = pos.location();
        for (idx, (minion_ref_id, rarity)) in plan.into_iter().enumerate() {
            let angle = (idx as f32) * (std::f32::consts::TAU / minion_count as f32);
            let dist = rng.random_range(35.0f32..75.0f32);
            let offset = Vector2::new(angle.cos() * dist, angle.sin() * dist);
            let spawn_loc = GlobalLocation(origin.0 + offset);
            if is_town(spawn_loc.region())
                || nav.walkable_height_near(spawn_loc, pos.position().0.y).is_none()
                || !nav.clear_segment(pos, spawn_loc, |_| true)
            {
                continue;
            }
            spawner.write(SpawnMonster {
                ref_id: minion_ref_id,
                location: spawn_loc,
                beside: Some(*pos),
                spawner: Some(SpawnedBy::Monster(boss_ent)),
                rarity: Some(rarity.into()),
            });
        }
        debug!(
            unique = boss_def.code(),
            hp_pct, minion_count, "Unique boss summoned escort minion wave"
        );
    }
}

/// Connections on character select or still loading are not in the world yet.
fn announce(players: &Query<(&Client, &Player)>, notice: GameNotification) {
    for (client, _) in players.iter().filter(|(_, player)| player.character.state == SpawningState::Finished) {
        client.send(notice.clone());
    }
}

pub(crate) fn unique_spawned(
    query: Query<(&GameEntity, &Monster), Added<Monster>>,
    notify: Query<(&Client, &Player)>,
) {
    for (entity, _) in query
        .iter()
        .filter(|(_, monster)| monster.rarity == EntityRarityType::Unique)
    {
        announce(&notify, GameNotification::uniquespawned(entity.ref_id));
    }
}

/// The client compares the killer with this word and then says only that the unique has
/// disappeared (00D9F3F1, 00D9F91C).
const NOBODY: &str = "???";

/// Each death is reported once, by the hit or the damage tick that caused it.
/// Announce the same uniques whose spawn was announced.
pub(super) fn record_unique_kills(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<&Monster>,
    players: Query<(&Player, super::jobs::Dress)>,
    mut kills: MessageWriter<UniqueKilledEvent>,
) {
    for death in deaths.read() {
        if !monsters.get(death.died.0).is_ok_and(|monster| monster.rarity == EntityRarityType::Unique) {
            continue;
        }
        // The killer may have logged out before a damage tick landed. In a job outfit everybody
        // nearby sees the alias, so the notice does not give the real name away either.
        let killer = death.killer.and_then(|killer| players.get(killer.0).ok());
        let player = killer.map_or_else(
            || NOBODY.to_owned(),
            |(player, dress)| dress.public_name(&player.character.name),
        );
        kills.write(UniqueKilledEvent { player, unique: death.died.1 });
    }
}

pub(crate) fn unique_killed(mut events: MessageReader<UniqueKilledEvent>, notify: Query<(&Client, &Player)>) {
    for kill in events.read() {
        announce(&notify, GameNotification::uniquekilled(kill.unique.ref_id, kill.player.clone()));
    }
}

pub(crate) fn update_timers(
    time: Res<Time>,
    mut timers: ResMut<UniqueTimers>,
    monsters: Query<(&GameEntity, &Health), With<Monster>>,
    mut deaths: MessageReader<EntityDeath>,
    mut writer: MessageWriter<SpawnMonster>,
) {
    for death in deaths.read() {
        if let Some(entry) = timers.0.iter_mut().find(|entry| entry.reference == death.died.1.ref_id) {
            entry.timer = new_timer(&entry.interval);
        }
    }
    for entry in &mut timers.0 {
        entry.timer.tick(time.delta());
    }
    if !timers.0.iter().any(|entry| entry.timer.is_finished()) {
        return;
    }
    let alive: HashSet<u32> = monsters
        .iter()
        .filter(|(_, health)| !health.is_dead())
        .map(|(entity, _)| entity.ref_id)
        .collect();
    for entry in &mut timers.0 {
        if !entry.timer.is_finished() {
            continue;
        }
        if alive.contains(&entry.reference) {
            entry.timer = Timer::from_seconds(15.0, TimerMode::Once);
            continue;
        }
        let location = *entry.locations.choose(&mut rng()).unwrap();
        writer.write(SpawnMonster {
            ref_id: entry.reference,
            location,
            beside: None,
            spawner: None,
            rarity: None,
        });
        entry.timer = new_timer(&entry.interval);
    }
}

struct UniqueSpawn {
    reference: u32,
    timer: Timer,
    interval: RangeInclusive<u64>,
    locations: Vec<GlobalLocation>,
}

#[derive(Resource, Default)]
pub(crate) struct UniqueTimers(Vec<UniqueSpawn>);

pub(crate) fn setup_unique_timers(mut commands: Commands, config: Res<GameConfig>, navmesh: Res<Navmesh>) {
    let mut timers = UniqueTimers::default();
    if config.unique_spawns_enabled {
        let mut groups = BTreeMap::<u32, UniqueSpawn>::new();
        for line in include_str!("../../data/world-uniques-1696.tsv").lines() {
            let row: Vec<_> = line.split('\t').collect();
            let id = row[0].parse().unwrap();
            let region = silkroad_definitions::Region::new(row[1].parse().unwrap());
            let eligible = WorldData::characters()
                .find_id(id)
                .is_some_and(|entry| entry.common.service && entry.rarity == EntityRarityType::Unique);
            if !eligible || is_town(region) || config.disabled_regions.contains(&region.id()) {
                continue;
            }
            let local = LocalPosition(
                region,
                Vector3::new(
                    row[2].parse().unwrap(),
                    row[3].parse().unwrap(),
                    row[4].parse().unwrap(),
                ),
            );
            let location = local.to_global().to_location();
            if navmesh.walkable_height(location).is_none() {
                continue;
            }

            let group = groups.entry(id).or_insert_with(|| {
                let interval = configured_interval(&config, id)
                    .unwrap_or_else(|| row[5].parse().unwrap()..=row[6].parse().unwrap());
                UniqueSpawn {
                    reference: id,
                    timer: new_timer(&interval),
                    interval,
                    locations: vec![],
                }
            });
            group.locations.push(location);
        }
        timers.0 = groups.into_values().collect();
        for unique in &timers.0 {
            debug!(
                reference = unique.reference,
                seconds = unique.timer.remaining_secs(),
                "Scheduled world unique"
            );
        }
    }
    commands.insert_resource(timers);
}

fn new_timer(interval: &RangeInclusive<u64>) -> Timer {
    Timer::new(
        Duration::from_secs(rng().random_range(interval.clone())),
        TimerMode::Once,
    )
}

fn configured_interval(config: &GameConfig, id: u32) -> Option<RangeInclusive<u64>> {
    let options = &config.spawner.unique;
    let override_config = match id {
        1954 => &options.tiger_woman,
        1982 => &options.uruchi,
        2002 => &options.isyutaru,
        3810 => &options.bonelord,
        _ => return None,
    };
    let range = override_config.spawn_range();
    if *range.start() == 0 || range.is_empty() {
        return None;
    }
    Some((*range.start() as u64 * 60)..=(*range.end() as u64 * 60))
}

#[test]
fn a_unique_kill_is_reported_once_with_the_killers_name() {
    use crate::comp::EntityReference;
    let mut app = App::new();
    app.add_message::<EntityDeath>()
        .add_message::<UniqueKilledEvent>()
        .add_systems(Update, record_unique_kills);
    let killer = app.world_mut().spawn(Player::for_test("Slayer")).id();
    let fall = |app: &mut App, rarity, killer: Option<Entity>| {
        let id = GameEntity { unique_id: 5, ref_id: 1954 };
        let boss = app.world_mut().spawn(Monster { target: None, rarity: silkroad_definitions::rarity::EntityRarity::new(false, rarity) }).id();
        app.world_mut().write_message(EntityDeath {
            died: EntityReference(boss, id),
            // A damage over time kill carries no model ID.
            killer: killer.map(|e| EntityReference(e, GameEntity { unique_id: 1, ref_id: 0 })),
        });
        app.update();
        app.update();
        app.world_mut().resource_mut::<Messages<UniqueKilledEvent>>().drain()
            .map(|kill| (kill.player, kill.unique.ref_id)).collect::<Vec<_>>()
    };
    assert_eq!(fall(&mut app, EntityRarityType::Unique, Some(killer)), [("Slayer".to_string(), 1954)]);
    assert!(fall(&mut app, EntityRarityType::Normal, Some(killer)).is_empty());
    // Nothing says that the original announces the bosses of the caves and of the desert.
    assert!(fall(&mut app, EntityRarityType::Unique2, Some(killer)).is_empty());
    let nobody = [("???".to_string(), 1954)];
    assert_eq!(fall(&mut app, EntityRarityType::Unique, None), nobody);
    let left = app.world_mut().spawn(Player::for_test("Gone")).id();
    app.world_mut().despawn(left);
    assert_eq!(fall(&mut app, EntityRarityType::Unique, Some(left)), nobody);
    // In a job outfit only the alias is public.
    app.world_mut().entity_mut(killer).insert(crate::comp::inventory::PlayerInventory::for_test(20));
    super::jobs::dress_for_test(app.world_mut(), killer, 3);
    assert_eq!(fall(&mut app, EntityRarityType::Unique, Some(killer)), [("*Al".to_string(), 1954)]);
}

#[test]
fn unique_notices_reach_only_players_in_the_world() {
    use silkroad_definitions::rarity::EntityRarity;
    use skrillax_server::Connection;
    let mut app = App::new();
    app.add_message::<UniqueKilledEvent>()
        .add_systems(Update, (unique_spawned, unique_killed));
    let mut join = |state: Option<SpawningState>| {
        let (connection, peer) = Connection::detached();
        let mut entity = app.world_mut().spawn(Client(connection));
        if let Some(state) = state {
            let mut player = Player::for_test("player");
            player.character.state = state;
            entity.insert(player);
        }
        peer
    };
    let playing = join(Some(SpawningState::Finished));
    let waiting = [join(None), join(Some(SpawningState::Loading))];
    let id = GameEntity { unique_id: 5, ref_id: 1954 };
    app.world_mut().spawn((id, Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Unique) }));
    app.world_mut().write_message(UniqueKilledEvent { player: "Slayer".into(), unique: id });
    app.update();
    assert_eq!(std::iter::from_fn(|| playing.sent()).count(), 2);
    assert!(waiting.iter().all(|peer| peer.sent().is_none()));
}
