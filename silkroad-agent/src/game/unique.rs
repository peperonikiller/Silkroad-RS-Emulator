pub(crate) mod report;
use crate::agent::state::Dead;
#[cfg(test)]
use crate::comp::damage::DamageReceiver;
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
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, LocalPosition, SpawningState};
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
        if super::statues::trap(id.ref_id) || matches!(parent, SpawnedBy::Monster(_) | SpawnedBy::Player(_)) {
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
/// What happens in a copy of a map is only told in this copy.
fn announce(players: &Query<(&Client, &Player, Option<&Position>)>, copy: u32, notice: GameNotification) {
    let hears = |place: Option<&Position>| copy == 0 || place.is_some_and(|place| place.copy_number() == copy);
    for (client, ..) in players.iter().filter(|(_, player, place)| {
        player.character.state == SpawningState::Finished && hears(*place)
    }) {
        client.send(notice.clone());
    }
}

pub(crate) fn unique_spawned(
    query: Query<(&GameEntity, &Monster, Option<&Position>), Added<Monster>>,
    notify: Query<(&Client, &Player, Option<&Position>)>,
) {
    for (entity, _, place) in query
        .iter()
        .filter(|(_, monster, _)| has_timer(monster.rarity.kind()))
    {
        announce(&notify, place.map_or(0, Position::copy_number), GameNotification::uniquespawned(entity.ref_id));
    }
}

/// The client compares the killer with this word and then says only that the unique has
/// disappeared (00D9F3F1, 00D9F91C).
const NOBODY: &str = "???";

/// Each death is reported once, by the hit or the damage tick that caused it.
/// Announce the same uniques whose spawn was announced.
pub(super) fn record_unique_kills(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&Monster, Option<&Position>)>,
    players: Query<(Entity, &GameEntity, &Player, super::jobs::Dress)>,
    mut kills: MessageWriter<UniqueKilledEvent>,
) {
    for death in deaths.read() {
        let Ok((monster, place)) = monsters.get(death.died.0) else { continue };
        if !has_timer(monster.rarity.kind()) {
            continue;
        }
        // Damage resolution already selected the winning party and its strongest member.
        let player = death.killer.map(|killer| killer.0)
            .and_then(|entity| players.get(entity).ok())
            .map_or_else(|| NOBODY.to_owned(), |(_, _, player, dress)| dress.public_name(&player.character.name));
        kills.write(UniqueKilledEvent { player, unique: death.died.1, copy: place.map_or(0, Position::copy_number) });
    }
}

pub(crate) fn unique_killed(mut events: MessageReader<UniqueKilledEvent>, notify: Query<(&Client, &Player, Option<&Position>)>) {
    for kill in events.read() {
        announce(&notify, kill.copy, GameNotification::uniquekilled(kill.unique.ref_id, kill.player.clone()));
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
        let place = *entry.places.choose(&mut rng()).unwrap();
        writer.write(SpawnMonster {
            ref_id: entry.reference,
            location: place.to_location(),
            // In a dungeon the height decides the floor.
            beside: place.region().is_dungeon().then(|| Position::new(place, Heading(0.))),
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
    places: Vec<GlobalPosition>,
}

#[derive(Resource, Default)]
pub(crate) struct UniqueTimers(Vec<UniqueSpawn>);

pub(crate) fn setup_unique_timers(mut commands: Commands, config: Res<GameConfig>, navmesh: Res<Navmesh>) {
    commands.insert_resource(UniqueTimers::new(&config, &navmesh));
}

/// The bosses that have a place to appear at.
#[cfg(test)]
pub(crate) fn placed_for_test(navmesh: &Navmesh) -> std::collections::BTreeSet<u32> {
    let config = GameConfig { unique_spawns_enabled: true, ..Default::default() };
    UniqueTimers::new(&config, navmesh).0.iter().map(|unique| unique.reference).collect()
}

/// Uniques, and the bosses with a rarity of their own: the generals of the tomb and Apis.
pub(crate) fn has_timer(rarity: EntityRarityType) -> bool {
    matches!(rarity, EntityRarityType::Unique | EntityRarityType::Unique2)
}

/// Where a boss stands, if players can stand there too.
fn footing(place: GlobalPosition, navmesh: &Navmesh) -> Option<GlobalPosition> {
    let location = place.to_location();
    let height = if place.region().is_dungeon() {
        navmesh.dungeon_floor(place)?
    } else {
        navmesh.walkable_height(location)?
    };
    Some(location.with_y(height))
}

impl UniqueTimers {
    pub(super) fn mean_seconds(&self, id: u32) -> Option<u64> {
        let range = &self.0.iter().find(|entry| entry.reference == id)?.interval;
        Some(range.start() + (range.end() - range.start()) / 2)
    }

    /// Use the normal spawn locations, death notices and duplicate checks.
    pub(crate) fn request_all(&mut self) -> usize {
        for entry in &mut self.0 {
            entry.timer.set_elapsed(entry.timer.duration());
        }
        self.0.len()
    }

    fn new(config: &GameConfig, navmesh: &Navmesh) -> Self {
        let mut timers = UniqueTimers::default();
        if !config.unique_spawns_enabled {
            return timers;
        }
        let mut groups = BTreeMap::<u32, UniqueSpawn>::new();
        let temple = super::egypt_temple::enabled(config);
        let haroeris = config.egypt_temple.haroeris_row().filter(|_| temple);
        let packed = include_str!("../../data/world-uniques-1696.tsv").lines();
        let packed = packed.filter(|line| haroeris.is_none() || !line.starts_with("26681\t"));
        let mut lines: Vec<&str> = packed.chain(haroeris.as_deref()).collect();
        if config.systems.quest_places {
            super::quest_places::bosses().for_each(|line| lines.push(line));
        }
        for line in lines {
            let row: Vec<_> = line.split('\t').collect();
            let id = row[0].parse().unwrap();
            let region = silkroad_definitions::Region::new(row[1].parse().unwrap());
            let eligible = WorldData::characters()
                .find_id(id)
                .is_some_and(|entry| entry.common.service && has_timer(entry.rarity.kind()));
            if !eligible || is_town(region) || !temple && super::egypt_temple::in_shrine(region) || config.disabled_regions.contains(&region.id()) {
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
            let Some(place) = footing(local.to_global(), navmesh) else { continue };

            let group = groups.entry(id).or_insert_with(|| {
                let interval = configured_interval(config, id)
                    .unwrap_or_else(|| row[5].parse().unwrap()..=row[6].parse().unwrap());
                UniqueSpawn {
                    reference: id,
                    timer: new_timer(&interval),
                    interval,
                    places: vec![],
                }
            });
            group.places.push(place);
        }
        timers.0 = groups.into_values().collect();
        for unique in &timers.0 {
            debug!(
                reference = unique.reference,
                seconds = unique.timer.remaining_secs(),
                "Scheduled world unique"
            );
        }
        timers
    }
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
    let killer = app.world_mut().spawn((Player::for_test("Slayer"), GameEntity { unique_id: 1, ref_id: 0 })).id();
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
    assert_eq!(fall(&mut app, EntityRarityType::Unique2, Some(killer)), [("Slayer".to_string(), 1954)]);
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
fn unique_credit_counts_damage_not_threat_or_last_hit() {
    use crate::comp::EntityReference;
    use silkroad_definitions::rarity::EntityRarity;

    let mut app = App::new();
    app.add_message::<EntityDeath>()
        .add_message::<UniqueKilledEvent>()
        .add_systems(Update, record_unique_kills);
    let mut join = |name, unique_id| {
        let id = GameEntity { unique_id, ref_id: 0 };
        EntityReference(app.world_mut().spawn((Player::for_test(name), id)).id(), id)
    };
    let leader = join("Leader", 1);
    let last = join("Finisher", 2);
    let mut kill = |final_damage, killer| {
        let mut damage = DamageReceiver::default();
        damage.record_damage(1, 30);
        damage.record_damage(1, 40);
        damage.record_damage_with_threat(2, final_damage, 500);
        damage.provoke(2, 10_000);
        damage.record_damage(99, 500); // unrelated non-player
        let id = GameEntity { unique_id: 5, ref_id: 1954 };
        let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Unique) };
        let killer = super::credit::winner(&damage, killer, None, |uid| match uid {
            1 => Some(leader), 2 => Some(last), _ => None,
        });
        let boss = app.world_mut().spawn((id, monster, damage)).id();
        app.world_mut().write_message(EntityDeath { died: EntityReference(boss, id), killer });
        app.update();
        let mut events = app.world_mut().resource_mut::<Messages<UniqueKilledEvent>>();
        let mut notices = events.drain();
        let name = notices.next().unwrap().player;
        assert!(notices.next().is_none());
        name
    };
    assert_eq!(kill(60, Some(last)), "Leader");
    assert_eq!(kill(70, Some(last)), "Finisher");
    assert_eq!(kill(70, None), "Leader");
    assert_eq!(kill(80, Some(leader)), "Finisher");
}

#[test]
fn unique_notices_reach_only_players_in_the_world() {
    use silkroad_definitions::rarity::EntityRarity;
    use skrillax_server::Connection;
    let mut app = App::new();
    app.add_message::<UniqueKilledEvent>()
        .add_systems(Update, (unique_spawned, unique_killed).chain());
    let mut join = |state: Option<SpawningState>, region: u16| {
        let (connection, peer) = Connection::detached();
        let place = LocalPosition(region.into(), Vector3::new(100., 0., 100.)).to_global();
        let mut entity = app.world_mut().spawn((Client(connection), Position::new(place, Heading(0.))));
        if let Some(state) = state {
            let mut player = Player::for_test("player");
            player.character.state = state;
            entity.insert(player);
        }
        peer
    };
    let playing = [join(Some(SpawningState::Finished), 25000), join(Some(SpawningState::Finished), 23000)];
    let waiting = [join(None, 25000), join(Some(SpawningState::Loading), 25000)];
    let id = GameEntity { unique_id: 5, ref_id: 1954 };
    app.world_mut().spawn((id, Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Unique) }));
    app.world_mut().write_message(UniqueKilledEvent { player: "Slayer".into(), unique: id, copy: 0 });
    app.update();
    app.world_mut().write_message(UniqueKilledEvent { player: "Private".into(), unique: id, copy: 8 });
    app.update();
    for peer in playing {
        assert!(matches!(peer.sent().unwrap().as_packet::<GameNotification>(),
            Some(GameNotification::UniqueSpawned { ref_id: 1954 })));
        assert!(matches!(peer.sent().unwrap().as_packet::<GameNotification>(),
            Some(GameNotification::UniqueKilled { ref_id: 1954, player }) if player == "Slayer"));
        assert!(peer.sent().is_none());
    }
    assert!(waiting.iter().all(|peer| peer.sent().is_none()));
}

#[test]
fn loot_uses_the_configured_interval_even_when_the_live_timer_is_short() {
    let timers = UniqueTimers(vec![UniqueSpawn {
        reference: 1954,
        timer: new_timer(&(15..=15)),
        interval: 5400..=10800,
        places: vec![],
    }]);
    assert_eq!(timers.mean_seconds(1954), Some(8100));
    assert_eq!(timers.mean_seconds(1982), None);
}

/// A boss belongs to its timer alone. Nobody near, somebody near or somebody who comes back makes
/// no difference, and there is never a second one.
#[test]
fn a_boss_returns_only_when_its_time_is_over() {
    use crate::comp::EntityReference;
    let place = LocalPosition(0x8007.into(), Vector3::new(-37., 223., 5608.)).to_global();
    let mut app = App::new();
    app.init_resource::<Time>()
        .add_message::<EntityDeath>()
        .add_message::<SpawnMonster>()
        .insert_resource(UniqueTimers(vec![UniqueSpawn {
            reference: 14825,
            timer: new_timer(&(1800..=1800)),
            interval: 1800..=1800,
            places: vec![place],
        }]))
        .add_systems(Update, update_timers);
    let wait = |app: &mut App, seconds| {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
        app.update();
        app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect::<Vec<_>>()
    };
    assert!(wait(&mut app, 1799).is_empty(), "not at the start of the server");
    let spawned = wait(&mut app, 1);
    assert_eq!(spawned.len(), 1);
    assert!(spawned[0].beside.unwrap().position() == place, "the height decides the floor");
    let id = GameEntity { unique_id: 9, ref_id: 14825 };
    let monster = Monster { target: None, rarity: EntityRarityType::Unique2.into() };
    let boss = app.world_mut().spawn((id, Health::new(100), monster)).id();
    assert_eq!(app.world_mut().resource_mut::<UniqueTimers>().request_all(), 1);
    assert!(wait(&mut app, 1).is_empty(), "staff cannot duplicate a live boss");
    for _ in 0..200 {
        assert!(wait(&mut app, 60).is_empty(), "it is still alive");
    }
    app.world_mut().despawn(boss);
    app.world_mut().write_message(EntityDeath { died: EntityReference(boss, id), killer: None });
    assert!(wait(&mut app, 1).is_empty());
    assert!(wait(&mut app, 1798).is_empty());
    assert_eq!(wait(&mut app, 1).len(), 1);
    assert!(wait(&mut app, 1).is_empty());
    app.world_mut().resource_mut::<UniqueTimers>().request_all();
    assert_eq!(wait(&mut app, 1).len(), 1, "staff can accelerate the next cycle");
}

/// The places of the bosses are on loaded floors that players can walk to.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_generals_of_the_tomb_apis_and_the_gods_of_the_shrines_have_a_floor() {
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    WorldData::load_data_from(&open("SILKROAD_MEDIA_PK2")).unwrap();
    // The gates of the Tomb of Qin-Shi and of the temple in the field, for the way in.
    let gate = |id: u16| WorldData::teleports()[&id].spawn_region.id();
    let field = [19017, gate(55), gate(171), gate(172)];
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |region| {
        region.is_dungeon() || field.contains(&region.id())
    })
    .unwrap();
    let navmesh = Navmesh::from(mesh);
    let mut config = GameConfig::default();
    config.unique_spawns_enabled = true;
    config.systems.egypt_temple = false;
    let gods = [32767, 32768, 32769, 32770, 26681, 26683];
    let shrines = |timers: &UniqueTimers| timers.0.iter().filter(|unique| gods.contains(&unique.reference)).count();
    assert_eq!(shrines(&UniqueTimers::new(&config, &navmesh)), 0, "the temple is off");
    config.systems.egypt_temple = true;
    // The configuration moves Haroeris and does not add a second one.
    config.egypt_temple.haroeris_place = Some([8240., 102., 37.]);
    let moved = UniqueTimers::new(&config, &navmesh);
    let haroeris = moved.0.iter().find(|unique| unique.reference == 26681).unwrap();
    let [place] = haroeris.places[..] else { panic!("one place") };
    assert!((place.to_local().1.x - 8240.).abs() < 1.);
    config.egypt_temple.haroeris_place = None;
    let timers = UniqueTimers::new(&config, &navmesh);
    let ways = super::egypt_temple::with_shrines(super::caves::ways_in(&navmesh), &navmesh);
    for id in (14825..=14832).chain([32751]).chain(gods) {
        let rarity = WorldData::characters().find_id(id).unwrap().rarity;
        assert!(has_timer(rarity.kind()), "{id}");
        let boss = timers.0.iter().find(|unique| unique.reference == id).unwrap_or_else(|| panic!("{id} has no place"));
        assert_eq!(boss.places.len(), 1);
        let place = boss.places[0];
        let expected = match id {
            32751 => 10_800..=21_600,
            _ if gods.contains(&id) => 10_800..=10_800,
            _ => 1800..=3600,
        };
        assert_eq!(boss.interval, expected);
        assert!(boss.timer.duration().as_secs() >= *expected.start());
        if place.region().is_dungeon() {
            assert!(ways.contains_key(&place.region()), "{id} stands where nobody can go");
        }
        // Room to walk around it, not a single free spot.
        let here = Position::new(place, Heading(0.));
        let free = [(60., 0.), (-60., 0.), (0., 60.), (0., -60.)].into_iter()
            .filter(|(x, z)| {
                let next = GlobalLocation(place.to_location().0 + Vector2::new(*x, *z));
                navmesh.walk(&here, next, |_| true).is_some()
            })
            .count();
        assert!(free >= 3, "{id} is hemmed in");
    }
    config.unique_spawns_enabled = false;
    assert!(UniqueTimers::new(&config, &navmesh).0.is_empty());
}
