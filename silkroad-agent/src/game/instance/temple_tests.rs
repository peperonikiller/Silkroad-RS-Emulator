//! Players and parties in the temple of Jupiter. The game around them is the one of the tomb.
use super::tomb_tests::unreached;
use super::*;
use crate::comp::pos::Copied;
use crate::comp::EntityReference;
use crate::event::EntityDeath;
use crate::game::instance::temple::{self, in_temple, Passage, Portal, Tier, PARTS};
use crate::game::instance::tomb::{Tomb, DEPTHS, TOMB_GATE};
use crate::game::recovery::ReturnGate;
use silkroad_definitions::Region;
use silkroad_game_base::GlobalPosition;
use silkroad_protocol::world::TOMB_GATE_BUILDING;

const WORSHIP_BEGINNER: usize = 0;
const WORSHIP: usize = 1;
const WORSHIP_ADVANCED: usize = 2;
const HIDEOUT_ADVANCED: usize = 5;
const GATE: u32 = 950;
const GATE_BUILDING: u32 = 38729;
const BAAL: u32 = 38642;

fn at(region: u16, x: f32, y: f32, z: f32) -> GlobalPosition {
    LocalPosition(Region::from(region), cgmath::Vector3::new(x, y, z)).to_global()
}

/// In front of the temple.
fn outside() -> Position {
    Position::new(at(22219, 500., 0., 500.), Heading(0.))
}

fn temple_game() -> Game {
    let mut game = Game::new();
    let systems = &mut game.app.world_mut().resource_mut::<GameConfig>().systems;
    (systems.jupiter_temple, systems.pharaoh_tomb) = (true, true);
    let ground = |arena: &'static Arena, gods, passages| {
        let place = arena.entrance().position();
        let exits = arena.tomb.as_ref().unwrap().exits.iter().map(|&(gate, building)| (gate, building, place)).collect();
        let lifetime = Duration::from_secs(120 * 60);
        (arena.gate, Arc::new(Tomb { lifetime, exits, nests: vec![], gods, later: vec![], people: vec![], passages }))
    };
    let altar = || vec![Portal::for_test()];
    game.app.world_mut().resource_mut::<Instances>().tombs = Some([
        ground(&DEPTHS[0], vec![], vec![]),
        ground(&PARTS[WORSHIP_BEGINNER], vec![], vec![]),
        ground(&PARTS[WORSHIP], vec![(38635, at(0x8013, 966., -134., 816.))], altar()),
        ground(&PARTS[WORSHIP_ADVANCED], vec![(38636, at(0x8013, 963., -134., 821.))], altar()),
        ground(&PARTS[HIDEOUT_ADVANCED], vec![(38641, at(0x8016, 0., 1., -1697.)), (BAAL, at(0x8016, 0., 1., -1987.))], vec![]),
    ].into());
    for (uid, teleport_id, ref_id) in [(GATE, temple::GATE, GATE_BUILDING), (GATE + 1, TOMB_GATE, TOMB_GATE_BUILDING)] {
        let gate = ReturnGate { teleport_id, has_tax: false };
        let entity = game.app.world_mut().spawn((GameEntity { unique_id: uid, ref_id }, outside(), gate)).id();
        game.app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
    }
    game
}

fn join<const N: usize>(game: &mut Game, level: u8) -> [(Entity, DetachedPeer); N] {
    std::array::from_fn(|index| {
        let (player, peer) = game.join(index as u32 + 1, level);
        game.change(player, |player| { player.insert(outside()); });
        (player, peer)
    })
}

fn ask_at(game: &mut Game, player: Entity, uid: u32, gate: u16) -> bool {
    game.send(player, GateTravel { unique_id: uid, target: GateTravelTarget::City(gate.into()) });
    game.waiting() == 1
}

fn ask(game: &mut Game, player: Entity, part: usize) -> bool {
    ask_at(game, player, GATE, PARTS[part].gate)
}

fn enter(game: &mut Game, player: Entity, part: usize) -> u32 {
    assert!(ask(game, player, part));
    game.counted(player, true);
    game.copy(player)
}

fn chosen(peer: &DetachedPeer) -> Vec<u16> {
    sent::<GameNotification>(peer).into_iter()
        .filter_map(|notice| if let GameNotification::TombDepthChosen { world } = notice { Some(world) } else { None })
        .collect()
}

/// Moves a player inside the copy, as walking does.
fn walk(game: &mut Game, player: Entity, place: GlobalPosition) {
    let here = *game.app.world().get::<Position>(player).unwrap();
    game.change(player, |player| { player.insert(here.beside(place, Heading(0.))); });
    game.app.update();
}

/// A boss that falls in this copy.
fn slay(game: &mut Game, copy: u32, boss: u32, place: GlobalPosition) {
    let rarity = silkroad_definitions::rarity::EntityRarity::new(false, silkroad_definitions::rarity::EntityRarityType::Unique);
    let place = Position::new(place, Heading(0.));
    let place = match std::num::NonZeroU32::new(copy) {
        Some(number) => place.inside(Copied::new(number, outside().position())),
        None => place,
    };
    let object = GameEntity { unique_id: 5000 + boss, ref_id: boss };
    let entity = game.app.world_mut().spawn((object, Monster { target: None, rarity }, place, Health::new(0))).id();
    game.app.world_mut().write_message(EntityDeath { died: EntityReference(entity, object), killer: None });
    game.app.update();
    game.app.world_mut().despawn(entity);
}

/// The gates and passages of a copy, by their region.
fn portals(game: &mut Game, copy: u32) -> Vec<(u16, u16)> {
    let mut found = game.app.world_mut().query::<(&Passage, &ReturnGate, &Position)>();
    let mut found: Vec<_> = found.iter(game.app.world()).filter(|(.., place)| place.copy_number() == copy)
        .map(|(_, gate, place)| (place.position().region().id(), gate.teleport_id)).collect();
    found.sort();
    found
}

#[test]
fn a_beginner_goes_alone_and_comes_back_to_the_same_copy() {
    let mut game = temple_game();
    let [(player, _pp), (other, _po)] = join(&mut game, 111);
    let copy = enter(&mut game, player, WORSHIP_BEGINNER);
    assert_eq!(game.region(player), 32236);
    assert_ne!(enter(&mut game, other, WORSHIP_BEGINNER), copy, "everybody has a copy of their own");
    game.change(player, |player| { player.insert(outside()); });
    assert_eq!(enter(&mut game, player, WORSHIP_BEGINNER), copy);
    // The others need a party.
    let [(third, peer)] = join(&mut game, 115);
    assert!(!ask(&mut game, third, WORSHIP));
    assert_eq!(refused(&peer), Some(codes::enter::PARTY_OF_TWO));
}

#[test]
fn a_party_shares_a_copy_and_only_known_worlds_are_named() {
    let mut game = temple_game();
    let [(leader, _pl), (member, pm)] = join(&mut game, 113);
    game.party(&[leader, member]);
    assert!(!ask(&mut game, member, WORSHIP));
    assert_eq!(refused(&pm), Some(codes::enter::LEADER_CHOOSES));
    let copy = enter(&mut game, leader, WORSHIP);
    assert_eq!(chosen(&pm), [86]);
    assert_eq!(enter(&mut game, member, WORSHIP), copy);
    // The client aborts for 93 and 94.
    let mut game = temple_game();
    let [(leader, _pl), (member, pm)] = join(&mut game, 113);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader, WORSHIP_BEGINNER);
    assert!(chosen(&pm).is_empty());
    // A party in the temple cannot open the tomb as well.
    assert!(!ask_at(&mut game, member, GATE + 1, DEPTHS[0].gate));
    assert!(refused(&pm).is_some_and(|code| code != codes::enter::LEADER_CHOOSES));
    assert_eq!(enter(&mut game, member, WORSHIP_BEGINNER), copy);
}

#[test]
fn each_part_has_its_level_its_building_and_its_switch() {
    for (part, level, fits) in [(WORSHIP, 110, false), (WORSHIP, 111, true), (WORSHIP_ADVANCED, 112, false), (HIDEOUT_ADVANCED, 118, true)] {
        let mut game = temple_game();
        let [(leader, peer), (member, _pm)] = join(&mut game, level);
        game.party(&[leader, member]);
        assert_eq!(ask(&mut game, leader, part), fits, "part {part} with level {level}");
        assert_eq!(refused(&peer), (!fits).then_some(codes::enter::LEVEL));
    }
    let mut game = temple_game();
    let [(player, peer)] = join(&mut game, 120);
    // The building of the tomb does not lead into the temple.
    assert!(!ask_at(&mut game, player, GATE + 1, PARTS[WORSHIP_BEGINNER].gate));
    assert_eq!(refused(&peer), Some(codes::enter::TOO_FAR));
    game.app.world_mut().resource_mut::<GameConfig>().systems.jupiter_temple = false;
    assert!(!ask(&mut game, player, WORSHIP_BEGINNER));
    let settings = game.app.world().resource::<GameConfig>();
    assert!(super::super::closed(temple::GATE, settings) && !super::super::closed(TOMB_GATE, settings));
    assert!(PARTS.iter().all(|arena| separate_copy(arena.gate)) && !separate_copy(temple::GATE));
}

#[test]
fn the_bosses_open_the_way_from_room_to_room() {
    let mut game = temple_game();
    let [(leader, _pl), (member, _pm)] = join(&mut game, 115);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader, WORSHIP_ADVANCED);
    enter(&mut game, member, WORSHIP_ADVANCED);
    game.app.update();
    assert_eq!(portals(&mut game, copy), [(31980, 0)]);
    walk(&mut game, leader, at(31980, 910., 1116., 520.));
    assert!(game.arrive(leader) && !game.arrive(member));
    assert_eq!((game.region(leader), game.copy(leader)), (0x8013, copy));
    // The leader stands where the portal appears and is not taken along at once.
    walk(&mut game, leader, at(0x8013, 955., -134., 790.));
    slay(&mut game, copy, 38636, at(0x8013, 963., -134., 821.));
    game.app.update();
    game.app.update();
    assert!(!game.arrive(leader));
    walk(&mut game, leader, at(0x8013, 955., -134., 900.));
    walk(&mut game, leader, at(0x8013, 955., -134., 790.));
    assert!(game.arrive(leader));
    assert_eq!(game.region(leader), 0x8014);
    slay(&mut game, copy, 38637, at(0x8014, 955., -134., 812.));
    walk(&mut game, leader, at(0x8014, 955., -134., 900.));
    // The dead stay where they are.
    game.change(leader, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    walk(&mut game, leader, at(0x8014, 955., -134., 790.));
    assert!(!game.arrive(leader));
    slay(&mut game, copy, 38638, at(0x8015, 956., -134., 810.));
    assert_eq!(portals(&mut game, copy), [(31980, 0), (0x8013, 0), (0x8014, 0), (0x8015, 211)]);
}

#[test]
fn the_easier_way_ends_after_the_first_boss() {
    let mut game = temple_game();
    let [(leader, _pl), (member, _pm)] = join(&mut game, 111);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader, WORSHIP);
    slay(&mut game, copy, 38635, at(0x8013, 966., -134., 816.));
    assert_eq!(portals(&mut game, copy), [(31980, 0), (0x8013, 210)]);
    // A boss that a game master calls in the open world opens nothing.
    slay(&mut game, 0, 38635, at(0x8013, 966., -134., 816.));
    assert!(portals(&mut game, 0).is_empty());
}

#[test]
fn baal_comes_when_babilion_falls() {
    let mut game = temple_game();
    let [(leader, _pl), (member, _pm)] = join(&mut game, 120);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader, HIDEOUT_ADVANCED);
    assert_eq!(game.monsters().len(), 1, "only Babilion waits");
    slay(&mut game, copy, 38641, at(0x8016, 0., 1., -1697.));
    let orders: Vec<_> = game.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect();
    assert_eq!(orders.iter().map(|order| (order.ref_id, order.beside.unwrap().copy_number())).collect::<Vec<_>>(), [(BAAL, copy)]);
}

/// The gates, regions, monsters, people and floors of the real game data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn packed_temple_agrees_with_the_client_data() {
    use crate::ext::NpcPositionList;
    use crate::world::WorldData;
    use silkroad_data::DataEntry;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |region| {
        in_temple(region) || region.id() == 22219
    });
    let navmesh = Navmesh::from(navmesh.unwrap());
    let npcs: NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    let gate = WorldData::return_gates().find(|(gate, ..)| gate.ref_id == temple::GATE).expect("the gate has a building");
    assert_eq!((gate.1.common.ref_id, gate.1.region.id()), (GATE_BUILDING, 22219));

    let mut placed = std::collections::BTreeSet::new();
    // Exits, nests, bosses, people and the portal at the altar.
    let expected = [(1, 0, 0), (1, 1, 1), (1, 3, 1), (4, 0, 0), (4, 1, 0), (4, 3, 0)];
    for (arena, expected) in PARTS.iter().zip(expected) {
        let depth = arena.tomb.as_ref().unwrap();
        let there = &WorldData::teleports()[&arena.gate];
        let place = arena.entrance().position().to_local();
        assert_eq!(there.spawn_region.id(), place.0.id());
        assert_eq!((there.spawn_x as f32, there.spawn_y as f32, there.spawn_z as f32), (place.1.x, place.1.y, place.1.z));
        let link = |from, to| WorldData::gate_links().iter().any(|link| (link.source_id, link.target_id) == (from, to));
        assert!(link(temple::GATE, arena.gate) && depth.exits.iter().all(|&(exit, _)| link(exit, temple::GATE)));
        for &(exit, building) in depth.exits {
            assert_eq!(WorldData::teleports()[&exit].npc_id.map(|id| u32::from(id.get())), Some(building));
        }
        let tomb = Tomb::read(depth, Duration::from_secs(60), &npcs, &navmesh).unwrap();
        println!("{}: {} nests, {} people", arena.name, tomb.nests.len(), tomb.people.len());
        assert_eq!((tomb.exits.len(), tomb.gods.len(), tomb.passages.len()), expected, "{}", arena.name);
        assert!(tomb.nests.len() > 50 && !tomb.people.is_empty());
        placed.extend(tomb.nests.iter().map(|nest| nest.monster.common.ref_id).chain(tomb.gods.iter().map(|god| god.0)));
        let beginner = depth.tier == Some(Tier::Beginner);
        assert!(tomb.nests.iter().all(|nest| nest.monster.code().ends_with("_CLONE") == beginner));
        // The rooms of the bosses are reached through the passages.
        let near = |place: &GlobalPosition| place.region().id() < 0x8000 || place.region().id() == 0x8016;
        let wanted = tomb.nests.iter().map(|nest| (nest.monster.common.ref_id, nest.place)).chain(tomb.gods.iter().copied())
            .chain(tomb.people.iter().map(|person| (person.0, person.1)))
            .chain(tomb.exits.iter().map(|&(_, building, place)| (building, place)))
            .chain(tomb.passages.iter().map(|portal| (0, portal.place)));
        let (halls, rooms): (Vec<_>, Vec<_>) = wanted.partition(|(_, place)| near(place));
        let mut far = unreached(&navmesh, arena.entrance().position(), halls);
        for room in [0x8013, 0x8014, 0x8015] {
            let mut wanted: Vec<_> = rooms.iter().copied().filter(|(_, place)| place.region().id() == room).collect();
            wanted.push((1, at(room, 955., -134., 790.)));
            far.extend(unreached(&navmesh, at(room, 955., -134., 1200.), wanted));
        }
        let far: Vec<_> = far.iter().map(|(id, place)| (id, place.region().id(), place.to_local().1)).collect();
        assert!(far.is_empty(), "nobody can walk to these in {}: {far:?}", arena.name);
    }
    let known: std::collections::BTreeSet<_> = npcs.iter().filter(|spawn| in_temple(spawn.region.into()))
        .filter(|spawn| WorldData::characters().find_id(spawn.npc_id).is_some_and(|model| model.common.service && model.code().starts_with("MOB_")))
        .map(|spawn| spawn.npc_id).collect();
    assert_eq!(placed, known, "every monster of the temple stands in some copy");
}
