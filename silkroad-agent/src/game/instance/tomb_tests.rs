//! Parties in the Pharaoh's Tomb. The game around them is the one of the battlefield tests.
use super::*;
use crate::game::instance::tomb::{in_tomb, Tomb, DEPTHS, TOMB_GATE};
use crate::game::recovery::ReturnGate;
use crate::game::instance::clicks::Clicks;
use crate::game::target::Target;
use silkroad_definitions::Region;
use silkroad_protocol::world::{
    NpcTalkRequest, TargetEntity, TargetEntityResponse, TargetEntityResult, UnTargetEntity, TOMB_GATE_BUILDING,
};

const NOVICE: usize = 0;
const EXPERT: usize = 1;
const GATE: u32 = 950;

/// In front of the tomb. It is no town.
fn valley() -> Position {
    let place = LocalPosition(Region::new(19019), cgmath::Vector3::new(500., 0., 500.));
    Position::new(place.to_global(), Heading(0.))
}

fn tomb_game() -> Game {
    let mut game = Game::new();
    game.app.world_mut().resource_mut::<GameConfig>().systems.pharaoh_tomb = true;
    let open = [NOVICE, EXPERT].map(|index| {
        let place = DEPTHS[index].entrance().position();
        let exits = DEPTHS[index].tomb.as_ref().unwrap().exits.iter().map(|&(gate, building)| (gate, building, place)).collect();
        let tomb = Tomb { lifetime: Duration::from_secs(120 * 60), exits, nests: vec![], gods: vec![(32752, place)], later: vec![], people: vec![], passages: vec![] };
        (DEPTHS[index].gate, Arc::new(tomb))
    });
    game.app.world_mut().resource_mut::<Instances>().tombs = Some(open.into());
    build_gate(&mut game);
    game
}

fn build_gate(game: &mut Game) {
    let gate = ReturnGate { teleport_id: TOMB_GATE, has_tax: false };
    let entity = game.app.world_mut().spawn((GameEntity { unique_id: GATE, ref_id: TOMB_GATE_BUILDING }, valley(), gate)).id();
    game.app.world_mut().resource_mut::<EntityLookup>().add_entity(GATE, entity);
}

/// Players of level 105 in front of the tomb.
fn join<const N: usize>(game: &mut Game) -> [(Entity, DetachedPeer); N] {
    std::array::from_fn(|index| {
        let (player, peer) = game.join(index as u32 + 1, 105);
        game.change(player, |player| { player.insert(valley()); });
        (player, peer)
    })
}

fn ask(game: &mut Game, player: Entity, depth: usize) -> bool {
    let target = GateTravelTarget::City(DEPTHS[depth].gate.into());
    game.send(player, GateTravel { unique_id: GATE, target });
    game.waiting() == 1
}

fn enter(game: &mut Game, player: Entity, depth: usize) -> u32 {
    assert!(ask(game, player, depth));
    game.counted(player, true);
    game.copy(player)
}

/// What the gate out does to a player, see `begin_gate_travel`.
fn walk_out(game: &mut Game, player: Entity) {
    game.change(player, |player| { player.insert(valley()); });
}

fn chosen(peer: &DetachedPeer) -> Vec<u16> {
    sent::<GameNotification>(peer).into_iter()
        .filter_map(|notice| if let GameNotification::TombDepthChosen { world } = notice { Some(world) } else { None })
        .collect()
}

#[test]
fn the_leader_chooses_the_depth_and_the_party_follows() {
    let mut game = tomb_game();
    let [(leader, pl), (member, pm), (other, _po), (friend, _pf)] = join(&mut game);
    assert!(!ask(&mut game, leader, NOVICE));
    assert_eq!(refused(&pl), Some(codes::enter::PARTY_OF_TWO));
    // Nothing has to be shared.
    let mut parties = Parties::for_test(&[leader, member], 0);
    parties.form_for_test(&[other, friend], 0);
    game.app.insert_resource(parties);
    assert!(!ask(&mut game, member, NOVICE));
    assert_eq!((refused(&pm), chosen(&pm)), (Some(codes::enter::LEADER_CHOOSES), vec![]));

    let copy = enter(&mut game, leader, NOVICE);
    assert_eq!((game.region(leader), chosen(&pm), chosen(&pl)), (29631, vec![57], vec![]));
    assert!(!ask(&mut game, member, EXPERT));
    assert_eq!(refused(&pm), Some(codes::enter::LEADER_CHOOSES));
    assert_eq!(enter(&mut game, member, NOVICE), copy);
    // Another party has its own copy, also of another depth.
    let second = enter(&mut game, other, EXPERT);
    assert_eq!((second != copy, game.region(other), game.open_copies()), (true, 31423, 2));
    assert_eq!(enter(&mut game, friend, EXPERT), second);
}

#[test]
fn everything_stands_there_from_the_start() {
    let mut game = tomb_game();
    let [(leader, _pl), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader, NOVICE);
    let mut gates = game.app.world_mut().query::<(&ReturnGate, &GameEntity, &Position)>();
    let mut found: Vec<_> = gates.iter(game.app.world())
        .filter(|(.., place)| place.copy_number() == copy)
        .map(|(gate, object, _)| (gate.teleport_id, object.ref_id)).collect();
    found.sort();
    assert_eq!(found, [(165, 26987), (168, 26990)]);
    let gods = game.monsters();
    assert_eq!((gods.len(), game.copy(gods[0])), (1, copy));
    // Another member finds the same gods, and a dead one stays dead.
    enter(&mut game, member, NOVICE);
    game.app.world_mut().despawn(gods[0]);
    game.step(3600);
    assert!(game.monsters().is_empty());
    // It is no battlefield.
    game.send(leader, BattlefieldRequest::Begin);
    assert!(game.monsters().is_empty());
    let place = *game.app.world().get::<Position>(leader).unwrap();
    assert!(!game.app.world().resource::<Instances>().allows_nostrum(&place, 1, Duration::ZERO));
}

#[test]
fn whoever_does_not_fit_stays_outside() {
    use codes::enter::*;
    let cases: [(fn(&mut EntityWorldMut), u16); 5] = [
        // The present level counts here, not the highest one.
        (|player| { player.insert(Leveled::new(99, 110)); }, LEVEL),
        (|player| player.get_mut::<Health>().unwrap().current_health = 0, DEAD),
        (|player| player.get_mut::<PlayerInventory>().unwrap().quest_pending = true, BUSY),
        (|player| { player.insert(crate::game::free_pvp::FreePvp::in_team(1)); }, BUSY),
        (|player| { player.insert(town()); }, TOO_FAR),
    ];
    for (index, (prepare, code)) in cases.into_iter().enumerate() {
        let mut game = tomb_game();
        let [(leader, peer), (member, _pm)] = join(&mut game);
        game.party(&[leader, member]);
        game.change(leader, prepare);
        assert!(!ask(&mut game, leader, NOVICE), "case {index}");
        assert_eq!((refused(&peer), game.open_copies()), (Some(code), 0), "case {index}");
    }
    let mut game = tomb_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    // The third depth is not loaded in this test.
    assert!(!ask(&mut game, leader, 2));
    assert_eq!(refused(&peer), Some(UNAVAILABLE));
    assert!(ask(&mut game, leader, NOVICE));
    game.counted(leader, false);
    assert_eq!((refused(&peer), game.open_copies()), (Some(TOMB_ENTRIES_USED), 0));
    // The arena manager in the town does not open it.
    game.change(leader, |player| { player.insert(town()); });
    let target = GateTravelTarget::City(DEPTHS[NOVICE].gate.into());
    game.send(leader, GateTravel { unique_id: TOWN_NPC, target });
    assert_eq!((refused(&peer), game.waiting()), (Some(TOO_FAR), 0));
}

#[test]
fn coming_back_costs_another_entry() {
    let mut game = tomb_game();
    let [(leader, _pl), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader, NOVICE);
    enter(&mut game, member, NOVICE);
    walk_out(&mut game, member);
    // An entry is counted again, and the copy is the same one.
    assert_eq!(enter(&mut game, member, NOVICE), copy);
    walk_out(&mut game, member);
    assert!(ask(&mut game, member, NOVICE));
    game.counted(member, false);
    assert_eq!((refused(&pm).unwrap(), game.copy(member)), (codes::enter::TOMB_ENTRIES_USED, 0));
}

#[test]
fn a_lost_connection_and_a_new_leader_keep_the_copy() {
    let mut game = tomb_game();
    let [(leader, _pl), (member, _pm), (third, _pt)] = join(&mut game);
    let mut parties = Parties::for_test(&[leader, member, third], 0);
    game.app.insert_resource(parties);
    let copy = enter(&mut game, leader, NOVICE);
    enter(&mut game, member, NOVICE);
    // The place in the tomb is never saved.
    let place = *game.app.world().get::<Position>(leader).unwrap();
    assert_eq!(place.saved().region().id(), 19019);
    game.app.world_mut().despawn(leader);
    // The party keeps its number, and the next member leads it.
    parties = Parties::for_test(&[member, third], 0);
    game.app.insert_resource(parties);
    game.app.update();
    assert!(!game.arrive(member));
    assert_eq!(enter(&mut game, third, NOVICE), copy, "nobody has to open it again");
    // The old leader comes back into the party and into the copy.
    let [(back, _pb)] = join(&mut game);
    game.party(&[member, third, back]);
    assert_eq!(enter(&mut game, back, NOVICE), copy);
    // Whoever leaves the party leaves the tomb. When the party is gone, the rest may finish.
    game.party(&[member, back]);
    game.app.update();
    assert!(game.arrive(third) && !game.arrive(member) && !game.arrive(back));
    assert_eq!((game.copy(third), game.region(third)), (0, 19019));
    game.app.insert_resource(Parties::default());
    game.app.update();
    assert!(!game.arrive(member) && !game.arrive(back));
}

#[test]
fn the_time_ends_with_three_warnings() {
    let mut game = tomb_game();
    let [(leader, peer), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    enter(&mut game, leader, NOVICE);
    let gods = game.monsters();
    game.step(89 * 60);
    let mut warnings = Vec::new();
    for _ in 0..30 {
        game.step(60);
        warnings.extend(sent::<GameNotification>(&peer).into_iter().filter_map(|notice| match notice {
            GameNotification::DungeonCloses { minutes } => Some(minutes),
            _ => None,
        }));
    }
    assert_eq!(warnings, [30, 10, 5]);
    // The dead go home dead.
    game.change(leader, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    game.step(61);
    assert!(game.arrive(leader));
    game.step(1);
    assert_eq!((game.copy(leader), game.region(leader), game.open_copies()), (0, 19019, 0));
    let mut left = game.app.world_mut().query::<&Position>();
    assert!(left.iter(game.app.world()).all(|place| place.copy_number() == 0));
    assert!(game.app.world().get_entity(gods[0]).is_err());
    // The next one is new, and the leader chooses again.
    assert!(!ask(&mut game, member, NOVICE));
    assert_eq!(refused(&pm), Some(codes::enter::LEADER_CHOOSES));
}

#[test]
fn an_empty_copy_makes_room_for_another_depth() {
    let mut game = tomb_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let first = enter(&mut game, leader, NOVICE);
    walk_out(&mut game, leader);
    assert!(!ask(&mut game, leader, EXPERT));
    assert_eq!(refused(&peer), Some(codes::enter::LEADER_CHOOSES));
    for _ in 0..2 {
        game.step(301);
    }
    assert_ne!(enter(&mut game, leader, EXPERT), first);
}

#[test]
fn without_the_switch_the_tomb_is_closed() {
    let mut game = tomb_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    game.app.world_mut().resource_mut::<GameConfig>().systems.pharaoh_tomb = false;
    let request = GateTravel { unique_id: GATE, target: GateTravelTarget::City(165) };
    let settings = game.app.world().resource::<GameConfig>();
    assert!(!claims_travel(settings, &request) && !super::super::leads_inside(TOMB_GATE, settings));
    assert!(!ask(&mut game, leader, NOVICE));
    assert!(peer.sent().is_none());
    // The tomb works without the battlefields. No gate leads into the open world there.
    let systems = &mut game.app.world_mut().resource_mut::<GameConfig>().systems;
    (systems.pharaoh_tomb, systems.battlefield_of_infinity) = (true, false);
    enter(&mut game, leader, NOVICE);
    assert!(DEPTHS.iter().all(|arena| separate_copy(arena.gate)) && !separate_copy(TOMB_GATE));
}

#[test]
fn the_lifetime_has_a_limit() {
    let read = |text: &str| {
        let source = config::File::from_str(text, config::FileFormat::Toml);
        config::Config::builder().add_source(source).build().unwrap().try_deserialize::<DungeonConfig>()
    };
    for (text, minutes) in [("", 120), ("[pharaoh-tomb]\nminutes = 45", 45), ("[pharaoh-tomb]\nminutes = 999", 180)] {
        assert_eq!(super::super::tomb::tomb_lifetime(&read(text).unwrap()).as_secs(), minutes * 60);
    }
    assert!(read("[pharaoh-tomb]\nhours = 2").is_err());
}

/// The tomb with the system that answers a selection.
fn click_game() -> Game {
    use crate::game::target::player_update_target;
    let mut game = tomb_game();
    game.app
        .add_message::<PlayerInputEvent<TargetEntity>>()
        .add_message::<PlayerInputEvent<UnTargetEntity>>()
        .add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_systems(Update, player_update_target);
    game
}

fn click(game: &mut Game, player: Entity, unique_id: u32) {
    game.app.world_mut().write_message(PlayerInputEvent::new(player, TargetEntity { unique_id }));
}

fn waiting(game: &Game) -> usize {
    game.app.world().resource::<Clicks>().waiting()
}

fn read(game: &mut Game, player: Entity, left: [u8; 3]) {
    let (reply, entries) = tokio::sync::oneshot::channel();
    reply.send(Ok(left)).unwrap();
    game.app.world_mut().resource_mut::<Clicks>().answer_for_test(player, entries);
    game.app.update();
}

/// A question that the database never answers.
fn stall(game: &mut Game, player: Entity) -> tokio::sync::oneshot::Sender<Result<[u8; 3], sqlx::Error>> {
    let (reply, entries) = tokio::sync::oneshot::channel();
    game.app.world_mut().resource_mut::<Clicks>().answer_for_test(player, entries);
    reply
}

/// Every B045: the UID and the entries, or None for a refusal.
fn shown(peer: &DetachedPeer) -> Vec<Option<Vec<(u8, u8)>>> {
    sent::<TargetEntityResponse>(peer).into_iter().map(|reply| match reply.result {
        TargetEntityResult::Success(gate) => Some(gate.tomb_entries().unwrap_or_default().to_vec()),
        TargetEntityResult::Failure { .. } => None,
    }).collect()
}

fn selected(game: &Game, player: Entity) -> Option<Entity> {
    game.app.world().get::<Target>(player).map(Target::entity)
}

#[test]
fn the_building_shows_everybody_their_own_entries() {
    let mut game = click_game();
    let [(leader, pl), (member, pm)] = join(&mut game);
    click(&mut game, leader, GATE);
    click(&mut game, member, GATE);
    game.app.update();
    assert_eq!((waiting(&game), shown(&pl).len(), selected(&game, leader)), (2, 0, None), "nothing before the numbers");
    let member_read = stall(&mut game, member);
    read(&mut game, leader, [1, 2, 0]);
    assert_eq!(shown(&pm).len(), 0);
    member_read.send(Ok([2, 2, 2])).unwrap();
    game.app.update();
    assert_eq!(shown(&pl), [Some(vec![(1, 0), (2, 0), (0, 0)])]);
    assert_eq!(shown(&pm), [Some(vec![(2, 0); 3])]);
    let gate = game.app.world().resource::<EntityLookup>().get_entity_for_id(GATE);
    assert_eq!((selected(&game, leader), selected(&game, member), waiting(&game)), (gate, gate, 0));
}

#[test]
fn a_lost_or_slow_database_refuses_the_click() {
    let mut game = click_game();
    let [(player, peer)] = join(&mut game);
    // Nothing listens at the address of the tests.
    click(&mut game, player, GATE);
    for _ in 0..200 {
        game.app.update();
        if waiting(&game) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!((shown(&peer), selected(&game, player)), (vec![None], None));
    click(&mut game, player, GATE);
    game.app.update();
    let _reply = stall(&mut game, player);
    game.step(2);
    assert_eq!(waiting(&game), 1);
    game.step(2);
    assert_eq!((shown(&peer), waiting(&game), selected(&game, player)), (vec![None], 0, None));
}

#[test]
fn whoever_walks_away_or_leaves_gets_no_menu() {
    let mut game = click_game();
    let [(walker, pw), (gone, pg)] = join(&mut game);
    click(&mut game, walker, GATE);
    click(&mut game, gone, GATE);
    game.app.update();
    game.change(walker, |player| { player.insert(town()); });
    read(&mut game, walker, [2; 3]);
    assert_eq!((shown(&pw), selected(&game, walker)), (vec![None], None));
    game.app.world_mut().despawn(gone);
    game.app.update();
    assert_eq!((waiting(&game), shown(&pg).len()), (0, 0));
}

#[test]
fn every_click_gets_one_answer_in_its_order() {
    let mut game = click_game();
    let [(player, peer)] = join(&mut game);
    // Twice in one moment, and a third time later.
    click(&mut game, player, GATE);
    click(&mut game, player, GATE);
    game.app.update();
    let _reply = stall(&mut game, player);
    click(&mut game, player, GATE);
    game.app.update();
    assert_eq!((shown(&peer), waiting(&game)), (vec![None, None], 1));
    read(&mut game, player, [2, 1, 2]);
    assert_eq!(shown(&peer), [Some(vec![(2, 0), (1, 0), (2, 0)])]);
    game.app.update();
    assert!(shown(&peer).is_empty());

    // Something else is selected before the numbers are there.
    let [(other, _po), (chosen, _pc)] = [2, 3].map(|id| {
        let (friend, peer) = game.join(id, 105);
        game.change(friend, |friend| { friend.insert(valley()); });
        game.app.world_mut().resource_mut::<EntityLookup>().add_entity(id, friend);
        (friend, peer)
    });
    assert_ne!(other, chosen);
    click(&mut game, player, GATE);
    game.app.update();
    let _reply = stall(&mut game, player);
    click(&mut game, player, 3);
    game.app.update();
    assert_eq!((shown(&peer), selected(&game, player), waiting(&game)), (vec![None, Some(vec![])], Some(chosen), 0));
}

#[test]
fn closing_the_window_ends_the_question() {
    let mut game = click_game();
    let [(player, peer)] = join(&mut game);
    for unique_id in [0, GATE] {
        click(&mut game, player, GATE);
        // The old window closes in the same moment in which the building is clicked.
        game.app.world_mut().write_message(PlayerInputEvent::new(player, UnTargetEntity { unique_id }));
        game.app.update();
        let _reply = stall(&mut game, player);
        assert_eq!((waiting(&game), shown(&peer).len()), (1, 0));
        game.send(player, UnTargetEntity { unique_id });
        assert_eq!((shown(&peer), waiting(&game), selected(&game, player)), (vec![None], 0, None));
    }
}

/// Walks over the map as a player does, in steps of 5, and gives back what stays out of reach.
pub(super) fn unreached(
    navmesh: &Navmesh, start: silkroad_game_base::GlobalPosition, mut wanted: Vec<(u32, silkroad_game_base::GlobalPosition)>,
) -> Vec<(u32, silkroad_game_base::GlobalPosition)> {
    use silkroad_game_base::GlobalLocation;
    use silkroad_navmesh::stride::Stride;
    const CELL: f32 = 20.;
    let key = |place: &silkroad_game_base::GlobalPosition| {
        ((place.0.x / CELL).round() as i32, (place.0.z / CELL).round() as i32, (place.0.y / 60.).round() as i32)
    };
    let mut seen = std::collections::HashSet::from([key(&start)]);
    let mut open = std::collections::VecDeque::from([start]);
    while let Some(place) = open.pop_front() {
        // Close enough to use a gate or to fight.
        wanted.retain(|(_, target)| (target.0.x - place.0.x).hypot(target.0.z - place.0.z) > 80.);
        if wanted.is_empty() {
            break;
        }
        'ways: for (x, z) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let mut here = place;
            for _ in 0..4 {
                let next = GlobalLocation(here.to_location().0 + cgmath::Vector2::new(x, z) * CELL / 4.);
                if here.region().is_dungeon() {
                    let Some(floor) = navmesh.dungeon_floor(next.with_y(here.0.y)) else { continue 'ways };
                    let next = next.with_y(floor);
                    if !navmesh.clear_segment(here, next, |_| true) {
                        continue 'ways;
                    }
                    here = next;
                    continue;
                }
                let height = match navmesh.player_stride(here, next) {
                    Stride::Object(height) => Some(height),
                    Stride::Ground => navmesh.ground_height(next),
                    Stride::Blocked | Stride::Unknown => None,
                };
                let Some(height) = height else { continue 'ways };
                here = next.with_y(height);
            }
            if seen.insert(key(&here)) {
                open.push_back(here);
            }
        }
    }
    println!("{} places walked", seen.len());
    wanted
}

/// The gates, regions, monsters and floors of the real game data, and the monsters of a real copy.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn packed_tomb_agrees_with_the_client_data() {
    use crate::comp::monster::SpawnedBy;
    use crate::ext::NpcPositionList;
    use crate::game::player_activity::{update_player_activity, PlayerActivity};
    use crate::world::WorldData;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |region| {
        in_tomb(region) || region.id() == 19019
    });
    let navmesh = Navmesh::from(navmesh.unwrap());
    let npcs: NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    let gate = WorldData::return_gates().find(|(gate, ..)| gate.ref_id == TOMB_GATE).expect("the gate has a building");
    assert_eq!((gate.1.common.ref_id, gate.1.region.id()), (TOMB_GATE_BUILDING, 19019));
    assert!(crate::game::recovery::available_return_point(TOMB_GATE, &navmesh).is_none());
    for arena in &DEPTHS {
        let depth = arena.tomb.as_ref().unwrap();
        let there = &WorldData::teleports()[&arena.gate];
        let place = arena.entrance().position().to_local();
        assert_eq!(there.spawn_region.id(), place.0.id());
        assert_eq!((there.spawn_x as f32, there.spawn_y as f32, there.spawn_z as f32), (place.1.x, place.1.y, place.1.z));
        let link = |from, to| WorldData::gate_links().iter().any(|link| (link.source_id, link.target_id) == (from, to));
        assert!(link(TOMB_GATE, arena.gate) && depth.exits.iter().all(|&(exit, _)| link(exit, TOMB_GATE)));
        for &(exit, building) in depth.exits {
            assert_eq!(WorldData::teleports()[&exit].npc_id.map(|id| u32::from(id.get())), Some(building));
            assert!(crate::game::recovery::has_city_route(exit, 105, 110, &navmesh, &Default::default()), "{exit}");
        }
        let tomb = Tomb::read(depth, Duration::from_secs(60), &npcs, &navmesh).unwrap();
        assert_eq!((tomb.exits.len(), tomb.nests.len(), tomb.gods.len()), (2, 25, 5), "{}", arena.name);
        // The heights in the data are loose, up to 230 above the floor. Monsters stand on the terrain.
        let monsters = tomb.nests.iter().map(|nest| (nest.monster.common.ref_id, nest.place));
        let monsters: Vec<_> = monsters.chain(tomb.gods.iter().copied()).collect();
        for &(id, place) in &monsters {
            assert!(navmesh.walkable_height(place.to_location()).is_some(), "{id} has no floor");
        }
        let exits = tomb.exits.iter().map(|&(_, building, place)| (building, place));
        let far = unreached(&navmesh, arena.entrance().position(), monsters.into_iter().chain(exits).collect());
        let far: Vec<_> = far.iter().map(|(id, place)| (id, place.region().id(), place.0.x, place.0.y, place.0.z)).collect();
        assert!(far.is_empty(), "nobody can walk to these in {}: {far:?}", arena.name);
    }

    let mut game = Game::new();
    game.app.insert_resource(npcs).insert_resource(navmesh)
        .init_resource::<PlayerActivity>().init_resource::<Time>();
    {
        let mut settings = game.app.world_mut().resource_mut::<GameConfig>();
        settings.systems.pharaoh_tomb = true;
        (settings.spawner.amount, settings.spawner.radius) = (3, 100.);
    }
    game.app.add_systems(Update, crate::game::spawn::do_spawn_mobs);
    game.app.add_systems(PostUpdate, (update_player_activity, crate::world::spawning::spawn_monsters).chain());
    build_gate(&mut game);
    let [(leader, _pl), (member, _pm), (other, _po), (friend, _pf)] = join(&mut game);
    let mut parties = Parties::for_test(&[leader, member], 3);
    parties.form_for_test(&[other, friend], 3);
    game.app.insert_resource(parties);
    let copy = enter(&mut game, leader, NOVICE);
    enter(&mut game, member, NOVICE);
    let second = enter(&mut game, other, NOVICE);
    // Only the leader walks deeper, to Osiris.
    let mut monsters = game.app.world_mut().query::<(Entity, &GameEntity, &Monster, &Position, &SpawnedBy)>();
    let osiris = monsters.iter(game.app.world())
        .find(|(_, object, _, place, _)| object.ref_id == 32764 && place.copy_number() == copy).map(|row| *row.3).unwrap();
    for (.., place, _) in monsters.iter(game.app.world()) {
        assert!([copy, second].contains(&place.copy_number()), "nothing stands in the open world");
    }
    let mut count = |game: &mut Game, number: u32| {
        monsters.iter(game.app.world()).filter(|(.., place, from)| {
            place.copy_number() == number && place.position().region() == osiris.position().region()
                && matches!(from, SpawnedBy::Spawner(_))
        }).count()
    };
    game.change(leader, |player| { player.insert(osiris); });
    game.step(1);
    game.step(1);
    let (here, there) = (count(&mut game, copy), count(&mut game, second));
    println!("{here} monsters around Osiris in the first copy, {there} in the second");
    assert!(here > 0);
    assert_eq!(there, 0, "nobody walked there");
    let mut monsters = game.app.world_mut().query::<(&GameEntity, &Monster, &Position)>();
    let gods = monsters.iter(game.app.world()).filter(|(object, _, place)| {
        (32752..=32766).contains(&object.ref_id) && place.copy_number() == copy
    }).count();
    assert_eq!(gods, 5);
    assert!(monsters.iter(game.app.world()).all(|(_, monster, _)| !monster.rarity.is_party()));
}
