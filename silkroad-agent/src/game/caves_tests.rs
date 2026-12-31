use super::*;
use crate::agent::component::{Agent, AgentGoalReachedEvent, MovementState};
use crate::agent::goal::{apply_goal, AgentGoal};
use crate::agent::state::{run_transitions, Idle, Moving, MovementTarget, StateTransitionEvent};
use crate::comp::monster::Monster;
use crate::comp::spawner::Spawner;
use crate::comp::GameEntity;
use crate::game::player_activity::{update_player_activity, PlayerActivity};
use crate::game::quest::StarterQuests;
use cgmath::{MetricSpace, Vector2, Vector3};
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, LocalPosition};
use silkroad_navmesh::dungeon::DungeonMesh;
use silkroad_navmesh::region::GridRegion;
use silkroad_protocol::movement::PlayerMovementRequest;
use silkroad_protocol::world::WorldReset;
use skrillax_server::{Connection, DetachedPeer};
use std::collections::{HashSet, VecDeque};

const DONWHANG: u16 = 0x8001;

fn place(region: u16, x: f32, y: f32, z: f32) -> Position {
    Position::new(LocalPosition(region.into(), Vector3::new(x, y, z)).to_global(), Heading(0.))
}

fn local(position: &Position) -> (u16, f32, f32, f32) {
    let LocalPosition(region, at) = position.position().to_local();
    (region.id(), at.x, at.y, at.z)
}

/// Two floors above each other. A wall with an end stands on the lower one.
fn two_floors() -> Navmesh {
    let floors = [([-400., -400.], [400., 400.], 0.), ([-400., -400.], [400., 400.], 200.)];
    let mut mesh = GlobalNavmesh::default();
    mesh.insert_dungeon(DONWHANG.into(), DungeonMesh::flat(&floors, &[([0., -400.], [0., 100.], 0.)]));
    mesh.into()
}

fn world(navmesh: Navmesh) -> App {
    let mut app = App::new();
    let mut settings = GameConfig::default();
    settings.max_level = 110;
    (settings.spawner.amount, settings.spawner.radius) = (2, 100.);
    app.init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .insert_resource(settings)
        .init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<crate::world::EntityLookup>()
        .init_resource::<crate::ext::EntityIdPool>()
        .init_resource::<PlayerActivity>()
        .init_resource::<super::super::party::Parties>()
        .init_resource::<Exchanges>()
        .insert_resource(navmesh)
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<crate::event::EntityDeath>()
        .add_message::<crate::input::PlayerInputEvent<PlayerMovementRequest>>()
        .add_message::<crate::input::PlayerInputEvent<silkroad_protocol::combat::PerformAction>>();
    #[cfg(feature = "riding-horses")]
    app.init_resource::<super::super::mounts::Rides>();
    app
}

fn join(app: &mut App, level: u8, at: Position) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("Explorer");
    player.character.state = SpawningState::Finished;
    let entity = app.world_mut().spawn((
        (Client(connection), player, GameEntity { unique_id: 1, ref_id: 1907 }, at, Health::new(100_000)),
        (Leveled::new(level, level), PlayerInventory::for_test(20), Visibility::with_radius(500.)),
        (GoalTracker::default(), AgentStateQueue::default(), Agent::default(), MovementState::default_player(), Idle),
    ));
    (entity.id(), peer)
}

/// How many messages of this kind arrived.
fn sent<T: 'static>(peer: &DetachedPeer) -> usize {
    crate::chat::fixture::received::<T>(peer).len()
}

fn tick(app: &mut App, milliseconds: u64) {
    let delta = Duration::from_millis(milliseconds);
    app.world_mut().resource_mut::<Time>().advance_by(delta);
    app.world_mut().resource_mut::<Time<Real>>().advance_by(delta);
    app.update();
}

fn at(app: &App, entity: Entity) -> Position {
    *app.world().get::<Position>(entity).unwrap()
}

#[test]
fn zones_name_their_gate_in_any_case() {
    let gates = HashMap::from([("GATE_A", 10), ("GATE_B", 11)]);
    let table = "\u{feff}1\t1\tGATE_A\tTELEPORT\t0\t0\t0\t0\t0\tGATE_A\txxx\r\n\
        0\t2\tGATE_B\tTELEPORT\t0\t0\t0\t0\t0\tGATE_B\txxx\r\n1\t3\tX\tQUEST\t0\t0\t0\t0\t0\tGATE_B\txxx\r\nbroken";
    assert_eq!(parse_zones(table, &gates), HashMap::from([("gate_a".to_owned(), 10)]));
}

#[test]
fn heights_and_sight_belong_to_one_floor() {
    let mesh = two_floors();
    let (low, high) = (place(DONWHANG, -50., 3., 0.), place(DONWHANG, -50., 201., 0.));
    assert_eq!(mesh.dungeon_floor(low.position()), Some(0.));
    assert_eq!(mesh.dungeon_floor(high.position()), Some(200.));
    assert_eq!(mesh.dungeon_floor(place(DONWHANG, -50., 100., 0.).position()), None);
    let behind = place(DONWHANG, 50., 0., 0.);
    assert!(mesh.separated(&low, &behind) && mesh.separated(&low, &high));
    assert!(!mesh.separated(&high, &place(DONWHANG, 50., 200., 0.)));
    assert_eq!(mesh.footing(high.position(), behind.location()), Some(200.));
    // The way leads around the end of the wall, on the same floor.
    let (mut here, mut steps) = (low, 0);
    while mesh.separated(&here, &behind) {
        let next = mesh.next_waypoint(&here, &behind, |_| true).expect("there is a way around the wall");
        let height = mesh.walk(&here, next, |_| true).expect("each leg is free");
        assert_eq!(height, 0.);
        here = Position::new(next.with_y(height), Heading(0.));
        steps += 1;
        assert!(steps < 20);
    }
    assert!(steps > 0);
    assert!(mesh.next_waypoint(&low, &high, |_| true).is_none(), "no stairs lead up");
}

#[test]
fn a_player_stops_at_a_wall_and_never_falls_to_another_floor() {
    let mut app = world(two_floors());
    app.add_systems(
        Update,
        (crate::agent::system::movement_input, apply_goal, run_transitions, crate::agent::system::movement).chain(),
    );
    let walk = |app: &mut App, player, x: i32, y: i32| {
        let kind = silkroad_protocol::movement::MovementTarget::targetlocation(DONWHANG, x, y, 0);
        app.world_mut().write_message(crate::input::PlayerInputEvent::new(player, PlayerMovementRequest { kind }));
        for _ in 0..300 {
            tick(app, 50);
        }
        let (region, x, y, _) = local(&at(app, player));
        assert_eq!(region, DONWHANG);
        assert!(app.world().get::<Moving>(player).is_none());
        (x, y)
    };
    let (player, _peer) = join(&mut app, 60, place(DONWHANG, -100., 0., 0.));
    let (x, y) = walk(&mut app, player, 100, 0);
    assert!((-10. ..=0.).contains(&x) && y == 0., "{x} {y}");
    assert_eq!(walk(&mut app, player, -150, 0), (-150., 0.));
    // Above the wall the way is free.
    *app.world_mut().get_mut::<Position>(player).unwrap() = place(DONWHANG, -100., 200., 0.);
    assert_eq!(walk(&mut app, player, 100, 200), (100., 200.));
    // Past the edge there is no floor.
    let (x, y) = walk(&mut app, player, 900, 200);
    assert!((390. ..=400.).contains(&x) && y == 200., "{x} {y}");
    // Only a gate leads out. A click on the field does nothing.
    let kind = silkroad_protocol::movement::MovementTarget::targetlocation(25000, 100u16, 0i16, 100u16);
    app.world_mut().write_message(crate::input::PlayerInputEvent::new(player, PlayerMovementRequest { kind }));
    tick(&mut app, 50);
    assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
}

fn load(name: &str) -> Pk2<std::fs::File> {
    Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap()
}

/// All dungeons, and the field around each gate of a cave. The zone of an entrance can be in the
/// region next to the one where the way out ends.
fn real_data() -> (Pk2<std::fs::File>, GlobalNavmesh) {
    real_data_around(&[11, 55, 171, 172, 1, 2, 5])
}

fn real_data_around(gates: &[u16]) -> (Pk2<std::fs::File>, GlobalNavmesh) {
    let media = load("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    super::load(&media).unwrap();
    let fields: HashSet<u16> = gates.iter().map(|id| WorldData::teleports()[id].spawn_region)
        .flat_map(|region| region.with_grid_neighbours()).map(|region| region.id()).collect();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
        region.is_dungeon() || fields.contains(&region.id())
    });
    (media, navmesh.unwrap())
}

/// Walks through the whole cave from here and returns the gates whose zones it meets.
fn gates_reached(navmesh: &Navmesh, start: Position) -> HashSet<u16> {
    const STEP: f32 = 20.;
    let origin = start.location().0;
    let tile = |p: GlobalPosition| {
        let step = |value: f32| (value / STEP).round() as i32;
        (step(p.0.x - origin.x), step(p.0.z - origin.y), (p.0.y / 40.).round() as i32)
    };
    let (mut seen, mut open, mut found) = (HashSet::from([tile(start.position())]), VecDeque::from([start]), HashSet::new());
    while let Some(here) = open.pop_front() {
        found.extend(zone_at(&here, navmesh));
        for (dx, dz) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let next = GlobalLocation(here.location().0 + Vector2::new(dx, dz) * STEP);
            let Some(y) = navmesh.walk(&here, next, |_| true) else { continue };
            let spot = Position::new(next.with_y(y), Heading(0.));
            // Some zones are only a narrow strip.
            let half = GlobalLocation(here.location().0 + Vector2::new(dx, dz) * (STEP / 2.));
            found.extend(zone_at(&Position::new(half.with_y(y), Heading(0.)), navmesh));
            if seen.insert(tile(spot.position())) {
                open.push_back(spot);
            }
        }
    }
    found
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn every_gate_of_the_real_caves_works_and_nobody_is_locked_in() {
    let (media, mesh) = real_data();
    let ways = ways_in(&mesh);
    let mut open: Vec<_> = ways.iter().map(|(region, way)| (region.id(), way.level, way.entrance.ref_id)).collect();
    open.sort();
    // The rooms of the temple of Jupiter are only there in copies.
    // The temple can be entered from two gates.
    assert_eq!(open.iter().map(|entry| (entry.0, entry.1)).collect::<Vec<_>>(), [
        (0x8001, 50), (0x8004, 70), (0x8005, 70), (0x8006, 70), (0x8007, 70), (0x8010, 105)
    ]);
    assert!(admits(0x8001.into(), 50, &mesh) && !admits(0x8001.into(), 49, &mesh));
    assert!(admits(25000.into(), 1, &mesh) && !admits(0x8003.into(), 110, &mesh));

    // Each zone of an open cave sends the player to the place that the table names.
    let navmesh = Navmesh::from(mesh);
    let zones = ZONES.get().unwrap();
    let mut pairs = HashSet::new();
    let regions: HashSet<Region> = open.iter().map(|entry| entry.0.into())
        .chain([11, 55].iter().flat_map(|gate| WorldData::teleports()[gate].spawn_region.with_grid_neighbours())).collect();
    let mut app = world(navmesh);
    app.add_systems(Update, enter_zone);
    let (player, peer) = join(&mut app, 110, place(25000, 100., 0., 100.));
    for region in regions {
        let navmesh = app.world().resource::<Navmesh>();
        let spots: Vec<_> = navmesh.zones(region).iter()
            // A building is listed in each region that it touches.
            .filter(|zone| region.is_dungeon() || (0. ..1920.).contains(&zone.centre().0) && (0. ..1920.).contains(&zone.centre().2))
            .filter_map(|zone| Some((*zones.get(&zone.name.to_ascii_lowercase())?, zone.centre()))).collect();
        for (gate, (x, y, z)) in spots {
            let link = WorldData::gate_links().iter().find(|link| link.source_id == gate && link.active);
            let inside = place(region.id(), x, y, z);
            let navmesh = app.world().resource::<Navmesh>();
            assert_eq!(zone_at(&inside, navmesh), Some(gate));
            let expected = link.map(|link| recovery::gate_position(link.target_id, navmesh).expect("a floor at the arrival"));
            // Outside of every zone first, then inside.
            for at in [place(25000, 100., 0., 100.), inside] {
                app.world_mut().entity_mut(player).remove::<Recovery>();
                app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Finished;
                *app.world_mut().get_mut::<Position>(player).unwrap() = at;
                tick(&mut app, 16);
            }
            let arrival = app.world().get::<Recovery>(player).and_then(Recovery::destination);
            assert_eq!(arrival.map(|p| local(&p)), expected.map(|p| local(&p)), "gate {gate}");
            if let Some(link) = link {
                pairs.insert((link.source_id, link.target_id));
            }
        }
    }
    for (a, b) in [(10, 11), (55, 56), (57, 59), (117, 126), (127, 132), (128, 133), (129, 134), (130, 135)] {
        assert!(pairs.contains(&(a, b)) && pairs.contains(&(b, a)), "gates {a} and {b}");
    }
    assert!(pairs.contains(&(173, 171)) && pairs.contains(&(174, 172)));
    // The buildings in front of the temple offer the way in from level 105 on.
    let navmesh = app.world().resource::<Navmesh>();
    for gate in [171, 172] {
        assert!(is_open(&WorldData::teleports()[&gate], navmesh));
        for (level, open) in [(104, false), (105, true)] {
            assert_eq!(recovery::has_city_route(gate, level, 110, navmesh, &HashSet::new()), open);
        }
    }
    let resets = sent::<WorldReset>(&peer);
    assert!(resets >= pairs.len(), "{resets} of {}", pairs.len());

    // From each arrival a gate can be reached that leads on, and at last one leads outside.
    let navmesh = app.world().resource::<Navmesh>();
    let arrivals: HashSet<u16> = pairs.iter().map(|(_, to)| *to).chain([173, 174])
        .filter(|to| WorldData::teleports()[to].spawn_region.is_dungeon()).collect();
    let arrivals: Vec<_> = arrivals.into_iter().collect();
    fn work(navmesh: &Navmesh, gates: &[u16]) -> Vec<(u16, HashSet<u16>)> {
        let from = |gate: &u16| recovery::gate_position(*gate, navmesh).unwrap();
        gates.iter().map(|gate| (*gate, gates_reached(navmesh, from(gate)))).collect()
    }
    let onward: HashMap<u16, HashSet<u16>> = std::thread::scope(|scope| {
        let part = arrivals.len().div_ceil(6);
        let threads: Vec<_> = arrivals.chunks(part).map(|gates| scope.spawn(move || work(navmesh, gates))).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    let mut free: HashSet<u16> = HashSet::new();
    loop {
        let before = free.len();
        let more: Vec<u16> = onward.iter().filter(|(_, zones)| {
            pairs.iter().any(|(from, to)| zones.contains(from)
                && (!WorldData::teleports()[to].spawn_region.is_dungeon() || free.contains(to)))
        }).map(|(gate, _)| *gate).collect();
        free.extend(more);
        if free.len() == before {
            break;
        }
    }
    let locked: Vec<_> = onward.keys().filter(|gate| !free.contains(gate)).collect();
    assert!(locked.is_empty(), "nobody gets out again after gates {locked:?}");

    // Too low, or already inside: nothing happens.
    for (level, first, refused) in [(49, place(25000, 100., 0., 100.), true), (110, place(27027, 1814., 452., 1834.), false)] {
        let (guest, peer) = join(&mut app, level, first);
        let navmesh = app.world().resource::<Navmesh>();
        let zone = navmesh.zones(27028.into()).iter().find(|zone| zone.name.eq_ignore_ascii_case("GATE_DUNGEON_DH_IN")).unwrap();
        let (x, y, z) = zone.centre();
        if !refused {
            // Somebody who enters the game in the zone stays where they are.
            *app.world_mut().get_mut::<Position>(guest).unwrap() = place(27028, x, y, z);
        }
        tick(&mut app, 16);
        *app.world_mut().get_mut::<Position>(guest).unwrap() = place(27028, x, y, z);
        tick(&mut app, 16);
        tick(&mut app, 16);
        assert!(app.world().get::<Recovery>(guest).is_none());
        let refusals = sent::<GateTravelResult>(&peer);
        assert_eq!(refusals, usize::from(refused));
    }

    // Saved places: on a floor, under it, in a floor of the tomb without a way in, and outside.
    let navmesh = app.world().resource::<Navmesh>();
    let enter = |at| local(&settle(at, Race::Chinese, None, navmesh));
    let (_, x, y, z) = local(&recovery::gate_position(10, navmesh).unwrap());
    assert_eq!(enter(place(DONWHANG, x, y + 20., z)), (DONWHANG, x, y, z));
    let town = local(&recovery::player_return_point(Race::Chinese, None, navmesh).unwrap());
    assert!(town.0 < 0x8000);
    for lost in [place(DONWHANG, x, y - 400., z), place(DONWHANG, 20_000., 0., 20_000.), place(0x8003, 0., 0., 0.), place(0x801F, 0., 0., 0.)] {
        assert_eq!(enter(lost), town);
    }
    assert_eq!(enter(place(26284, 960., 111., 1662.)), (26284, 960., 111., 1662.));

    // Reverse scrolls: the places of the table, with their level.
    for (id, level, region) in [(30, 50, DONWHANG), (33, 70, 0x8006), (34, 70, 0x8005), (39, 70, 0x8004)] {
        let target = recovery::optional_teleport_to_id(id, level, navmesh).expect("a floor below the place");
        assert_eq!(local(&target).0, region);
        assert!(recovery::optional_teleport_to_id(id, level - 1, navmesh).is_none());
        assert!(super::super::reverse::allowed(&target, navmesh));
    }
    assert!(!super::super::reverse::allowed(&place(0x8003, 0., 0., 0.), navmesh));

    let npcs: crate::ext::NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    for spawn in npcs.iter().filter(|spawn| regions_with_way(&open, spawn.region) && (spawn.x, spawn.z) != (0., 0.)) {
        let spot = place(spawn.region, spawn.x, spawn.y, spawn.z);
        assert!(navmesh.dungeon_floor(spot.position()).is_some(), "{} at {:?}", spawn.npc_id, local(&spot));
    }
}

fn regions_with_way(open: &[(u16, u8, u16)], region: u16) -> bool {
    open.iter().any(|entry| entry.0 == region)
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_quests_of_the_donwhang_cave_have_targets() {
    let media = load("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    super::load(&media).unwrap();
    let npcs: crate::ext::NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    let quests = |caves: bool| {
        let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
            caves || !region.is_dungeon()
        });
        StarterQuests::from_world(&npcs, &mesh.unwrap(), true).offered(110)
    };
    let (with, without) = std::thread::scope(|scope| {
        let with = scope.spawn(|| quests(true));
        (quests(false), with.join().unwrap())
    });
    let (without, with) = (with, without);
    // Some of these monsters also live in a field region that the shipped settings close.
    assert!((1206..=1235).all(|id| with.contains(&id)));
    let added: Vec<u32> = with.difference(&without).copied().collect();
    // The Tomb of Qin-Shi, the Egypt temple, Flame Mountain in the Forgotten World and the Donwhang cave.
    let tomb = [254, 255, 256, 257, 258, 259, 261, 263, 265, 266, 267, 268, 269, 270, 271, 272, 274, 278, 280, 281, 284, 293, 302];
    // The tombstone ghosts of the way to the berserk level live in the tomb too.
    let bell = [348];
    // The gods of the shrines and the points of the two unions.
    let shrines: Vec<u32> = (552..=555).chain([557, 558]).collect();
    let temple = [605, 606];
    let contest: Vec<u32> = (613..=617).chain(619..=623).chain(631..=635).chain(637..=641).collect();
    let flame = (759..=783).filter(|id| ![760, 763].contains(id)).collect::<Vec<_>>();
    let donwhang = [1206, 1207, 1209, 1210, 1212, 1213, 1214, 1215, 1218, 1220, 1221];
    assert_eq!(added, [&tomb[..], &bell, &shrines, &temple, &contest, &flame, &donwhang].concat());
    assert!(without.is_subset(&with), "the open world keeps its quests");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn monsters_of_the_donwhang_cave_spawn_on_the_floor_and_reach_a_player() {
    let (media, mesh) = real_data();
    let mut app = world(mesh.into());
    app.add_systems(
        Update,
        (
            update_player_activity, crate::world::spawn_monsters, crate::game::movement::movement_monster, apply_goal,
            run_transitions, crate::agent::system::movement,
        )
            .chain(),
    );
    let settings = app.world().resource::<GameConfig>().spawner.clone();
    let nests = crate::world::monster_data::nest_rules();
    let npcs = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap();
    for spawn in npcs.iter().filter(|spawn| spawn.region == DONWHANG) {
        let reference = WorldData::characters().find_id(spawn.npc_id).unwrap();
        let key = crate::world::monster_data::nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
        let nest = *nests.get(&key).expect("each nest of the cave has rules");
        let spawner = Spawner::new(&settings, reference, Some(nest));
        app.world_mut().spawn((spawner, place(spawn.region, spawn.x, spawn.y, spawn.z)));
    }
    let start = recovery::gate_position(10, app.world().resource::<Navmesh>()).unwrap();
    let (player, _peer) = join(&mut app, 60, start);
    for _ in 0..10 {
        tick(&mut app, 100);
    }
    let monsters: Vec<(Entity, Position)> = app.world_mut()
        .query_filtered::<(Entity, &Position), With<Monster>>().iter(app.world()).map(|(e, p)| (e, *p)).collect();
    assert!(!monsters.is_empty());
    let navmesh = app.world().resource::<Navmesh>();
    for (_, position) in &monsters {
        let floor = navmesh.dungeon_floor(position.position()).expect("on a floor");
        assert!((floor - position.position().0.y).abs() < 1.);
    }
    // Hunt the player from a place that no straight line reaches.
    let hidden = monsters.iter().find_map(|(monster, here)| {
        let ahead = (0..32).find_map(|turn| {
            let (sin, cos) = (turn as f32 * std::f32::consts::TAU / 32.).sin_cos();
            let place = GlobalLocation(here.location().0 + Vector2::new(cos, sin) * 250.);
            let y = navmesh.dungeon_floor(place.with_y(here.position().0.y))?;
            let goal = Position::new(place.with_y(y), Heading(0.));
            (navmesh.separated(here, &goal) && navmesh.next_waypoint(here, &goal, |_| true).is_some()).then_some(goal)
        })?;
        Some((*monster, ahead))
    });
    let (monster, spot) = hidden.expect("some corner of the cave");
    *app.world_mut().get_mut::<Position>(player).unwrap() = spot;
    let mut entity = app.world_mut().entity_mut(monster);
    let mut stroll = entity.get_mut::<crate::comp::monster::RandomStroll>().unwrap();
    stroll.leash = 3000.;
    entity.get_mut::<GoalTracker>().unwrap().switch_goal(AgentGoal::attacking(player));
    let mut nearest = f32::INFINITY;
    for _ in 0..900 {
        tick(&mut app, 50);
        let here = at(&app, monster);
        let navmesh = app.world().resource::<Navmesh>();
        let floor = navmesh.dungeon_floor(here.position()).expect("never leaves the floor");
        assert!((floor - here.position().0.y).abs() < 1.);
        nearest = nearest.min(here.position().0.distance(spot.position().0));
        // Some of them throw stones as soon as they see the player.
        if app.world().get::<crate::agent::state::PerformingSkill>(monster).is_some() {
            assert!(!navmesh.separated(&here, &spot), "no attack through a wall");
            return;
        }
    }
    let state = app.world().get::<GoalTracker>(monster).unwrap();
    panic!("came no closer than {nearest}, goal {}", state.has_goal());
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_open_world_is_the_same_with_and_without_caves() {
    let media = load("SILKROAD_MEDIA_PK2");
    let build = |caves: bool| {
        let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
            caves && region.id() == DONWHANG || (25000..25010).contains(&region.id()) || (26270..26290).contains(&region.id())
        });
        Navmesh::from(mesh.unwrap())
    };
    let (with, without) = (build(true), build(false));
    assert!(with.has_region(DONWHANG.into()) && !without.has_region(DONWHANG.into()));
    let mut compared = 0;
    for spawn in silkroad_data::npc_pos::NpcPosition::from(&media).unwrap() {
        let here = place(spawn.region, spawn.x, spawn.y, spawn.z);
        if spawn.region >= 0x8000 || !with.has_region(spawn.region.into()) {
            continue;
        }
        compared += 1;
        assert_eq!(with.height_for(here.location()), without.height_for(here.location()));
        for (dx, dz) in [(90., 0.), (0., 90.), (-60., 60.), (300., -200.)] {
            let there = GlobalLocation(here.location().0 + Vector2::new(dx, dz));
            let old = without.clear_segment(here.location(), there, |_| true);
            assert_eq!(with.clear_segment(&here, there.with_y(-9000.), |_| true), old, "the height plays no part");
            let way = |mesh: &Navmesh| mesh.next_waypoint(&here, there, |_| true).map(|point| point.0);
            assert_eq!(way(&with), way(&without));
        }
    }
    assert!(compared > 50, "{compared}");
}

#[test]
fn a_direction_never_leads_through_a_wall() {
    let mut app = world(two_floors());
    app.add_systems(Update, (apply_goal, run_transitions, crate::agent::system::movement).chain());
    let (player, _peer) = join(&mut app, 60, place(DONWHANG, -100., 0., 0.));
    let mut goal = app.world_mut().get_mut::<GoalTracker>(player).unwrap();
    goal.switch_goal(AgentGoal::moving_in_direction(Heading(0.)));
    tick(&mut app, 50);
    let moving = app.world().get::<Moving>(player).expect("walks");
    assert!(matches!(moving.parameter, MovementTarget::Direction(_)));
    for _ in 0..200 {
        tick(&mut app, 50);
    }
    let (_, x, y, _) = local(&at(&app, player));
    assert!((-10. ..=0.).contains(&x) && y == 0., "{x} {y}");
}

#[test]
fn present_point_uses_the_highest_level_reached() {
    use silkroad_protocol::world::RebirthRequest;
    let mut app = world(two_floors());
    app.init_resource::<super::super::revival::Offers>()
        .add_message::<crate::input::PlayerInputEvent<RebirthRequest>>()
        .add_message::<super::super::prompts::Reply>()
        .add_systems(Update, recovery::begin_recovery);
    let spot = place(DONWHANG, 100., 0., 100.);
    let cases = [(10, 10, true), (10, 11, false), (11, 11, false), (11, 10, false)];
    for (current, highest, allowed) in cases {
        let (player, peer) = join(&mut app, current, spot);
        app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0;
        app.world_mut().entity_mut(player).remove::<Idle>()
            .insert((crate::agent::state::Dead, Leveled::new(current, highest)));
        let request = RebirthRequest { mode: RebirthRequest::PRESENT_POINT };
        // Standing up on the spot needs no loading screen.
        for _ in 0..2 {
            app.world_mut().write_message(crate::input::PlayerInputEvent::new(player, request));
        }
        tick(&mut app, 16);
        let body = app.world().entity(player);
        assert_eq!(body.contains::<recovery::Rising>(), allowed, "level {current}, highest {highest}");
        assert!(!body.contains::<Recovery>());
        assert_eq!(sent::<WorldReset>(&peer), 0);
        app.world_mut().despawn(player);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn a_dead_player_in_a_cave_rises_there_or_in_town() {
    use silkroad_protocol::world::RebirthRequest;
    let (_, mesh) = real_data();
    let mut app = world(mesh.into());
    app.init_resource::<super::super::revival::Offers>()
        .add_message::<crate::input::PlayerInputEvent<RebirthRequest>>()
        .add_message::<super::super::prompts::Reply>()
        .add_systems(Update, (recovery::begin_recovery, enter_zone).chain());
    let navmesh = app.world().resource::<Navmesh>();
    let spot = recovery::gate_position(10, navmesh).unwrap();
    let town = recovery::player_return_point(Race::Chinese, None, navmesh).unwrap();
    // The client offers the spot itself only up to level 10. Above that it takes a skill.
    for (level, mode, scroll, expected) in [
        (60, RebirthRequest::RETURN_POINT, false, Some(town)),
        (60, RebirthRequest::PRESENT_POINT, false, None),
        (10, RebirthRequest::PRESENT_POINT, false, Some(spot)),
        // A paid resurrection scroll, also against a click on the return point at the same moment.
        (60, RebirthRequest::RETURN_POINT, true, Some(spot)),
    ] {
        let (player, peer) = join(&mut app, level, spot);
        app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0;
        app.world_mut().entity_mut(player).remove::<Idle>().insert(crate::agent::state::Dead);
        if scroll {
            app.world_mut().entity_mut(player).insert(crate::game::boosters::Risen(0));
        }
        app.world_mut().write_message(crate::input::PlayerInputEvent::new(player, RebirthRequest { mode }));
        tick(&mut app, 16);
        assert!(!app.world().entity(player).contains::<crate::game::boosters::Risen>());
        let destination = app.world().get::<Recovery>(player).and_then(Recovery::destination);
        // Only the way back to town loads the world again.
        let home = expected.filter(|_| mode == RebirthRequest::RETURN_POINT && !scroll);
        assert_eq!(destination.map(|p| local(&p)), home.map(|p| local(&p)));
        assert_eq!(sent::<WorldReset>(&peer), usize::from(home.is_some()));
        let rises = app.world().entity(player).contains::<recovery::Rising>();
        assert_eq!(rises, expected.is_some() && home.is_none());
        assert_eq!(local(&at(&app, player)), local(&spot));
        app.world_mut().despawn(player);
    }
}

/// The request of the travel window, with the real links: the reason for each refusal, and a
/// transport on a ferry.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn gates_refuse_for_the_right_reason_and_ferries_carry_transports() {
    use crate::comp::gold::GoldPouch;
    use crate::comp::npc::{NpcMenu, NPC};
    use crate::game::recovery::ReturnGate;
    use crate::game::target::Target;
    use crate::input::PlayerInputEvent;
    use silkroad_protocol::world::{GateTravel, GateTravelTarget};
    const FERRIES: [(u16, u16); 7] = [(3, 4), (4, 3), (9, 6), (6, 9), (12, 14), (13, 15), (21, 22)];
    let ends = FERRIES.iter().flat_map(|(from, to)| [*from, *to]).chain([1, 2, 8, 34, 171, 172]);
    let (_, navmesh) = real_data_around(&ends.collect::<Vec<_>>());
    // Every ferry of the data is open to transports, and no town gate is.
    for link in WorldData::gate_links().iter().filter(|link| link.active) {
        let code = &WorldData::teleports()[&link.source_id].code;
        if code.contains("FERRY") || code.contains("FLYSHIP") || code.contains("TUNNEL") {
            assert!(!link.forbids_transport(), "{code}");
        } else if ["GATE_CH", "GATE_WC", "GATE_EU", "GATE_CA"].contains(&code.as_str()) {
            assert!(link.forbids_transport(), "{code}");
        }
    }
    let mut app = world(navmesh.into());
    app.add_message::<PlayerInputEvent<GateTravel>>().add_systems(Update, recovery::begin_gate_travel);
    #[derive(Clone, Copy, Default)]
    struct Case {
        level: u8, gold: u64, transport: bool, suit: Option<u8>, distance: f32,
        pouch: bool, loose: bool, stored: bool,
    }
    let mut ask = |from: u16, to: u16, case: Case| {
        let spot = place(25000, 900., 0., 900.);
        let near = Position::new(GlobalPosition(spot.position().0 + Vector3::new(case.distance, 0., 0.)), Heading(0.));
        let (player, peer) = join(&mut app, case.level, near);
        let world = app.world_mut();
        let model = GameEntity { unique_id: 77, ref_id: 1 };
        let gate = if WorldData::teleports()[&from].travel_npc().is_some() {
            world.spawn((spot, model, NPC { raw_heading: 0, menu: NpcMenu::Standard, option_mask: 0, travel: Some(from) })).id()
        } else {
            world.spawn((spot, model, ReturnGate { teleport_id: from, has_tax: false })).id()
        };
        world.resource_mut::<crate::world::EntityLookup>().add_entity(77, gate);
        world.entity_mut(player).insert((GoldPouch::new(case.gold), Target::for_test(gate)));
        if case.transport || case.pouch || case.loose || case.stored {
            let mut keeper = if case.stored {
                PetKeeper::loaded_for_test()
            } else if case.transport {
                PetKeeper::leading_for_test()
            } else {
                PetKeeper::pouch_for_test()
            };
            keeper.target_trade = case.pouch;
            world.entity_mut(player).insert(keeper);
        }
        world.get_mut::<Player>(player).unwrap().user.job = match case.suit {
            Some(2) => 2, Some(3) => 1, _ => 0,
        };
        if let Some(kind) = case.suit {
            crate::game::jobs::dress_for_test(world, player, kind);
            if case.loose || case.pouch {
                let mut career = world.get_mut::<crate::game::jobs::Career>(player).unwrap();
                career.boxes = 7;
                career.target_trade = case.pouch;
            }
        }
        world.write_message(PlayerInputEvent::new(player, GateTravel { unique_id: 77, target: GateTravelTarget::City(to.into()) }));
        app.update();
        let answers = crate::chat::fixture::received::<GateTravelResult>(&peer);
        assert_eq!(answers.len(), 1);
        let left = app.world().get::<Recovery>(player).and_then(Recovery::destination);
        assert_eq!(left.is_some(), answers[0] == GateTravelResult::Success);
        match answers[0] {
            GateTravelResult::Success => None,
            GateTravelResult::Failure { code } => Some(code),
        }
    };
    let rich = Case { level: 110, gold: 1_000_000, ..Case::default() };
    assert_eq!(ask(1, 2, rich), None);
    for outfit in [2, 3] {
        let suited = Case { suit: Some(outfit), ..rich };
        assert_eq!(ask(1, 2, suited), None, "outfit {outfit} should not prevent city travel");
        assert_eq!(ask(2, 1, suited), None);
        assert_eq!(ask(1, 2, Case { loose: true, ..suited }), None);
        assert_eq!(ask(1, 2, Case { stored: true, ..suited }), Some(0x1C10));
        assert_eq!(ask(1, 2, Case { gold: 4_999, ..suited }), Some(0x1C07));
        assert_eq!(ask(1, 2, Case { transport: true, ..suited }), Some(0x1C10));
        assert_eq!(ask(1, 2, Case { pouch: true, ..suited }), Some(0x1C10));
        for (from, to) in FERRIES {
            assert_eq!(ask(from, to, suited), None);
            assert_eq!(ask(from, to, Case { transport: true, ..suited }), None);
            assert_eq!(ask(from, to, Case { transport: true, pouch: true, ..suited }), None);
        }
    }
    assert_eq!(ask(1, 2, Case { gold: 4_999, ..rich }), Some(0x1C07));
    assert_eq!(ask(1, 2, Case { transport: true, ..rich }), Some(0x1C10));
    assert_eq!(ask(1, 2, Case { distance: 600., ..rich }), Some(4));
    assert_eq!(ask(1, 5, rich), Some(0), "no such link");
    for (from, to) in FERRIES {
        assert_eq!(ask(from, to, Case { transport: true, ..rich }), None, "ferry {from} to {to}");
    }
    assert_eq!(ask(3, 4, Case { gold: 499, transport: true, ..rich }), Some(0x1C07));
    assert_eq!(ask(3, 4, Case { distance: 600., ..rich }), Some(0x1C13));
    // The Den takes a registered pouch on foot. A vehicle still fails.
    let thief = Case { suit: Some(2), pouch: true, ..rich };
    assert_eq!(ask(34, 8, rich), None);
    assert_eq!(ask(34, 8, thief), None);
    assert_eq!(ask(34, 8, Case { transport: true, ..thief }), Some(0x1C10));
    assert_eq!(ask(34, 8, Case { suit: Some(3), ..rich }), Some(0x1C2F));
    assert_eq!(ask(34, 8, Case { distance: 600., ..thief }), Some(0x1C13));
    assert_eq!(ask(34, 2, thief), Some(0));
    assert_eq!(ask(1, 2, Case { pouch: true, ..rich }), Some(0x1C10));
    // Kind 3 is the outfit of a hunter and 2 that of a thief.
    for (from, to, own, other) in [(171, 173, 3, 2), (172, 174, 2, 3)] {
        assert_eq!(ask(from, to, Case { suit: Some(own), ..rich }), None);
        assert_eq!(ask(from, to, Case { suit: Some(own), level: 104, ..rich }), Some(0x1C15));
        assert_eq!(ask(from, to, Case { suit: Some(own), transport: true, ..rich }), Some(0x1C10));
        assert_eq!(ask(from, to, Case { suit: Some(other), ..rich }), Some(0x1C2F));
        assert_eq!(ask(from, to, rich), Some(0x1C2E));
    }
}

/// The gate of Mount Roc, the four in Egypt and all others that lead from field to field.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn gates_between_two_fields_stand_at_their_places_and_lead_on() {
    use crate::game::recovery::ReturnGate;
    const EGYPT: [(u16, u16); 4] = [(178, 180), (180, 178), (179, 181), (181, 179)];
    let (_, mesh) = real_data_around(&[160, 162, 178, 179, 180, 181]);
    let placed: HashSet<u16> = WorldData::return_gates().map(|(gate, ..)| gate.ref_id).collect();
    for link in WorldData::gate_links().iter().filter(|link| link.in_service(110)) {
        let Some((from, to)) = ends(link) else { continue };
        let Some(building) = from.npc_id.and_then(|id| WorldData::gate_building(id.get().into())) else { continue };
        let plain = building.common.type_id == silkroad_definitions::TypeId(4, 1, 1, 0);
        if plain && !from.spawn_region.is_dungeon() && !to.spawn_region.is_dungeon() {
            // Only the copies of the tomb and of the temple put up their own gates.
            let copied = matches!(from.ref_id, 165..=170 | 210..=224 | 246..=248);
            assert_eq!(placed.contains(&from.ref_id), !copied, "{}", from.code);
        }
    }

    let mut app = world(mesh.into());
    app.add_systems(Startup, crate::world::spawning::spawn_return_gates);
    app.update();
    let standing: Vec<_> = app.world_mut().query::<(&ReturnGate, &Position)>().iter(app.world())
        .map(|(gate, position)| (gate.teleport_id, *position)).collect();
    let navmesh = app.world().resource::<Navmesh>();
    for (gate, target) in EGYPT.into_iter().chain([(160, 162)]) {
        let spots: Vec<_> = standing.iter().filter(|(id, _)| *id == gate).collect();
        assert_eq!(spots.len(), 1, "gate {gate}");
        assert!(recovery::has_city_route(gate, 100, 110, navmesh, &HashSet::new()), "gate {gate}");
        assert!(recovery::gate_position(target, navmesh).is_some());
        // Whoever arrives at a gate can use it at once, or walk a few steps to it.
        let arrival = recovery::gate_position(gate, navmesh).unwrap();
        assert!(arrival.position().0.distance(spots[0].1.position().0) < 1000., "gate {gate}");
    }
    assert!(!recovery::has_city_route(160, 79, 110, navmesh, &HashSet::new()));
}

/// Hasim in Samarkand and the gate in the desert, which is an open field with two groups of monsters.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_dimensional_desert_is_open_from_level_91() {
    use crate::comp::npc::{NpcBundle, NpcMenu, NPC};
    use crate::comp::gold::GoldPouch;
    use crate::game::{desert, recovery::ReturnGate, target::Target};
    use crate::input::PlayerInputEvent;
    use silkroad_protocol::world::{GateTravel, GateTravelTarget};
    const HASIM: u32 = 44022;
    let media = load("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    super::load(&media).unwrap();
    let area = include_str!("../../../configs/cluster/region_bind_assoc.toml");
    assert!(area.lines().any(|line| line.trim() == "DIMENSIONAL_DESERT_FIELD = 1"));
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
        desert::holds(region) || Region::from(25480u16).with_grid_neighbours().any(|near| near == region)
    });
    let navmesh = Navmesh::from(mesh.unwrap());
    let spawns = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap();
    let level = |id: u32| WorldData::characters().find_id(id).unwrap().level;
    let there: Vec<_> = spawns.iter().filter(|spawn| desert::holds(spawn.region.into())).collect();
    let standing: Vec<_> = there.iter().filter(|spawn| desert::belongs(spawn.region.into(), level(spawn.npc_id), 110)).collect();
    assert_eq!((there.len(), standing.len()), (4060, 1160));
    let levels: HashSet<u8> = standing.iter().map(|spawn| level(spawn.npc_id)).collect();
    assert_eq!((levels.iter().min(), levels.iter().max()), (Some(&91), Some(&110)));
    let lost = standing.iter().filter(|spawn| {
        let height = navmesh.walkable_height(place(spawn.region, spawn.x, spawn.y, spawn.z).location());
        height.is_none_or(|height| (height - spawn.y).abs() > 100.)
    });
    assert_eq!(lost.count(), 0, "every nest has ground");

    let hasim = spawns.iter().find(|spawn| spawn.npc_id == HASIM).unwrap();
    let desk = place(hasim.region, hasim.x, hasim.y, hasim.z);
    let (arrival, back) = (recovery::gate_position(358, &navmesh).unwrap(), recovery::gate_position(357, &navmesh).unwrap());
    assert!(desert::holds(arrival.position().region()) && back.position().0.distance(desk.position().0) < 1000.);
    let mut app = world(navmesh);
    app.add_message::<PlayerInputEvent<GateTravel>>()
        .add_systems(Startup, crate::world::spawning::spawn_return_gates)
        .add_systems(Update, recovery::begin_gate_travel);
    app.update();
    let gates: Vec<_> = app.world_mut().query::<(&ReturnGate, &Position, &GameEntity)>().iter(app.world())
        .filter(|(gate, ..)| gate.teleport_id == 358).map(|(_, at, model)| (*at, model.unique_id)).collect();
    let [(exit, exit_id)] = gates[..] else { panic!("one gate leads back") };
    assert!(arrival.position().0.distance(exit.position().0) < 1000.);
    let bundle = NpcBundle::new(77, HASIM, desk.position().to_local(), 0, NpcMenu::Standard, 0, Agent::default());
    let npc = app.world_mut().spawn(bundle).id();
    assert_eq!(app.world().get::<NPC>(npc).unwrap().travel, Some(357));
    let exit_gate = app.world_mut().query::<(Entity, &GameEntity)>().iter(app.world())
        .find(|(_, model)| model.unique_id == exit_id).unwrap().0;
    let mut lookup = app.world_mut().resource_mut::<crate::world::EntityLookup>();
    lookup.add_entity(77, npc);
    lookup.add_entity(exit_id, exit_gate);
    let mut ask = |level: u8, cap: u8, at: Position, (gate, id): (Entity, u32), to: u16, times: usize| {
        app.world_mut().resource_mut::<GameConfig>().max_level = cap;
        let (player, peer) = join(&mut app, level, at);
        app.world_mut().entity_mut(player).insert((GoldPouch::new(0), Target::for_test(gate)));
        for _ in 0..times {
            let request = GateTravel { unique_id: id, target: GateTravelTarget::City(to.into()) };
            app.world_mut().write_message(PlayerInputEvent::new(player, request));
        }
        app.update();
        let answers = crate::chat::fixture::received::<GateTravelResult>(&peer);
        let successes = answers.iter().filter(|answer| **answer == GateTravelResult::Success).count();
        assert!(successes <= 1, "{answers:?}");
        app.world().get::<Recovery>(player).and_then(Recovery::destination).ok_or(answers)
    };
    let (hasim, gate) = ((npc, 77), (exit_gate, exit_id));
    let shut = |code| Err(vec![GateTravelResult::Failure { code }]);
    assert_eq!(ask(90, 110, desk, hasim, 358, 1).map(|place| local(&place)), shut(LEVEL_TOO_LOW));
    assert!(ask(91, 90, desk, hasim, 358, 1).is_err(), "the server ends below its level");
    assert!(ask(91, 110, exit, hasim, 358, 1).is_err(), "too far away");
    // Two players come to the same place, and a second request changes nothing.
    let first = ask(91, 110, desk, hasim, 358, 2).unwrap();
    let second = ask(110, 110, desk, hasim, 358, 1).unwrap();
    assert_eq!((local(&first), first.copy_number()), (local(&second), 0));
    assert_eq!(local(&first), local(&arrival));
    assert_eq!(local(&ask(91, 110, exit, gate, 357, 1).unwrap()), local(&back));
    // The next login is where the player left. No rule of the caves moves anybody out of a field.
    let navmesh = app.world().resource::<Navmesh>();
    assert_eq!(local(&settle(first, Race::Chinese, None, navmesh)), local(&first));
    assert!(crate::game::reverse::allowed(&first, navmesh));
}

/// The areas of RefRegion.txt with these names, switched on.
fn areas(media: &Pk2<std::fs::File>, names: &[&str]) -> silkroad_cluster_proto::region_bind::RegionBindAssocTable {
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut media.open_file("/server_dep/silkroad/textdata/refregion.txt").unwrap(), &mut raw).unwrap();
    let words: Vec<u16> = raw[2..].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    let mut areas = silkroad_cluster_proto::region_bind::RegionBindAssocTable::default();
    for name in names {
        areas.set_area_binding((*name).to_owned(), 1);
    }
    areas.load_refregion_tsv(&String::from_utf16(&words).unwrap());
    areas
}

/// How many people and nests stand in these regions, and those without ground at their height.
fn census(media: &Pk2<std::fs::File>, navmesh: &Navmesh, field: impl Fn(Region) -> bool) -> (usize, usize, Vec<(u32, u16, Option<f32>)>) {
    let (mut people, mut nests, mut lost) = (0, 0, Vec::new());
    for spawn in silkroad_data::npc_pos::NpcPosition::from(media).unwrap().iter().filter(|spawn| field(spawn.region.into())) {
        let model = WorldData::characters().find_id(spawn.npc_id).unwrap();
        let height = navmesh.walkable_height(place(spawn.region, spawn.x, spawn.y, spawn.z).location());
        if height.is_none_or(|height| (height - spawn.y).abs() > 100.) {
            lost.push((spawn.npc_id, spawn.region, height));
        }
        if model.common.id.starts_with("NPC_") { people += 1 } else { nests += 1 }
    }
    (people, nests, lost)
}

/// The gate in Constantinople, the camp behind it and the monsters of the field.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_field_of_jupiter_has_a_gate_people_and_ground() {
    let media = load("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    super::load(&media).unwrap();
    let areas = areas(&media, &["JUPITER_FIELD"]);
    let field = |region: Region| areas.is_region_enabled(region.id());
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
        field(region) || Region::from(25158u16).with_grid_neighbours().any(|near| near == region)
    });
    let navmesh = Navmesh::from(mesh.unwrap());
    let none = HashSet::new();
    let open = |gate, level, cap| recovery::has_city_route(gate, level, cap, &navmesh, &none);
    assert!(open(207, 106, 140) && open(208, 1, 140), "both ways");
    assert!(!open(207, 110, 110), "the server ends below the service level");
    let (arrival, back) = (recovery::gate_position(208, &navmesh).unwrap(), recovery::gate_position(207, &navmesh).unwrap());
    assert!(field(arrival.position().region()) && !field(back.position().region()));

    let (people, nests, lost) = census(&media, &navmesh, field);
    assert_eq!((people, nests), (9, 780));
    assert!(crate::game::unique::placed_for_test(&navmesh).contains(&40770), "Kidemonas");
    // One of the nests of Kidemonas has the height 0 in the file. The ground there is 166 higher.
    assert!(matches!(lost[..], [(40770, 22477, Some(_))]), "everybody has ground: {lost:?}");
}

/// Baghdad, its gates inside the city, the two on the way to the thieves, and everybody in the fields.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn arabia_has_gates_people_and_ground() {
    let media = load("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    super::load(&media).unwrap();
    let shipped = include_str!("../../../configs/cluster/region_bind_assoc.toml");
    let on: Vec<&str> = shipped.lines().filter_map(|line| line.trim().strip_suffix(" = 1")).filter(|area| area.starts_with("ARABIA_")).collect();
    assert_eq!(on, ["ARABIA_TOWN", "ARABIA_FIELD_01", "ARABIA_FIELD_02", "ARABIA_FIELD_03", "ARABIA_DUNGEON", "ARABIA_FIELD_02_BOSS"]);
    let areas = areas(&media, &on);
    // The two dungeons have a test of their own.
    let field = |region: Region| areas.is_region_enabled(region.id()) && !super::super::instance::in_arabia_dungeon(region);
    let alexandria = [23088u16, 23603].map(Region::from);
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
        field(region) || alexandria.iter().any(|gate| gate.with_grid_neighbours().any(|near| near == region))
    });
    let navmesh = Navmesh::from(mesh.unwrap());
    let none = HashSet::new();
    let open = |gate, level, cap| recovery::has_city_route(gate, level, cap, &navmesh, &none);
    // From Constantinople and from both gates of Alexandria.
    let way = |from, level, cap| WorldData::gate_links().iter().any(|link| (link.source_id, link.target_id) == (from, 238) && link.available(level, cap));
    for from in [5, 175, 176] {
        assert!(way(from, 116, 121) && !way(from, 115, 140) && !way(from, 116, 120), "from {from}");
    }
    assert!(field(recovery::gate_position(238, &navmesh).unwrap().position().region()));
    assert!(open(238, 1, 140), "back to Alexandria");
    for gate in 239..=242 {
        assert!(open(gate, 1, 140), "inside the city, {gate}");
    }
    for gate in [243, 244] {
        assert!(open(gate, 116, 140) && !open(gate, 115, 140), "to the thieves and back, {gate}");
    }
    for gate in [245, 249] {
        assert!(!open(gate, 140, 140), "only the copies are behind {gate}");
    }
    let (people, nests, lost) = census(&media, &navmesh, field);
    assert_eq!((people, nests), (80, 1347));
    // The file and the floor differ a little in ten nests. Three stand where nobody can walk.
    assert_eq!(lost.iter().filter(|spawn| spawn.2.is_none()).map(|spawn| (spawn.0, spawn.1)).collect::<Vec<_>>(), [(41035, 20823), (41035, 20827), (41027, 19547)], "{lost:?}");
    assert_eq!(lost.len(), 13, "{lost:?}");
    let bosses = crate::game::unique::placed_for_test(&navmesh);
    assert!(bosses.contains(&40769) && bosses.contains(&40767), "Karkadann and Mustafa");
}

/// The monk and the two prophets, the three temples behind them, their monsters, and the four unique ones.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_sky_temple_has_gates_monsters_and_ground() {
    let media = load("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    super::load(&media).unwrap();
    let shipped = include_str!("../../../configs/cluster/region_bind_assoc.toml");
    let on: Vec<&str> = shipped.lines().filter_map(|line| line.trim().strip_suffix(" = 1")).filter(|area| area.starts_with("OTHER_SKYTEMPLE_")).collect();
    assert_eq!(on, ["OTHER_SKYTEMPLE_A", "OTHER_SKYTEMPLE_B", "OTHER_SKYTEMPLE_C"]);
    let areas = areas(&media, &on);
    let field = |region: Region| areas.is_region_enabled(region.id());
    // The monk in Taklamakan, and the prophets in Baghdad and Hotan.
    let outside = [27011u16, 22106, 23687].map(Region::from);
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&load("SILKROAD_DATA_PK2"), |region| {
        field(region) || outside.iter().any(|gate| gate.with_grid_neighbours().any(|near| near == region))
    });
    let navmesh = Navmesh::from(mesh.unwrap());
    let none = HashSet::new();
    let open = |gate, level, cap| recovery::has_city_route(gate, level, cap, &navmesh, &none);
    let way = |from, to, level, cap| WorldData::gate_links().iter().any(|link| (link.source_id, link.target_id) == (from, to) && link.available(level, cap));
    assert!(way(348, 349, 125, 140) && !way(348, 349, 124, 140) && !way(348, 349, 125, 124), "the Ice Temple");
    assert!(way(348, 350, 131, 140) && !way(348, 350, 130, 140) && !way(348, 350, 131, 130), "the Fire Temple");
    for (gate, prophet) in [(353, 43990), (359, 43996)] {
        assert_eq!(WorldData::teleports()[&gate].travel_npc(), Some(prophet));
        assert!(open(gate, 125, 140) && !open(gate, 124, 140) && !open(gate, 125, 124), "the Temple of Destruction from {gate}");
    }
    for gate in [349, 350, 351] {
        assert!(field(recovery::gate_position(gate, &navmesh).unwrap().position().region()), "{gate}");
        assert!(open(gate, 131, 140), "the way out of {gate}");
    }
    for gate in [348, 353, 359] {
        assert!(!field(recovery::gate_position(gate, &navmesh).unwrap().position().region()), "{gate}");
    }
    // The link lets level 125 choose the way. The world turns everybody below 131 away.
    assert_eq!(crate::game::late_areas::lowest_level(351), 131);
    let (people, nests, lost) = census(&media, &navmesh, field);
    assert_eq!((people, nests), (0, 351));
    // The heights in the file are rough here. The monsters stand on the floor, as seen in the client.
    assert!(lost.len() == 86 && lost.iter().all(|spawn| spawn.2.is_some()), "somebody has no ground: {lost:?}");
    let bosses = crate::game::unique::placed_for_test(&navmesh);
    assert!((43991..=43994).all(|id| bosses.contains(&id)), "{bosses:?}");
}
