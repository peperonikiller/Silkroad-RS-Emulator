use super::combat_tests::{wolf, WOLF};
use super::pet::{Kind, Pet};
use super::tests::{item, shop_pet, Game, PET};
use super::way::{Searches, Step, SEARCHES};
use super::world::Companions;
use super::*;
use crate::comp::inventory::PlayerInventory;
use crate::comp::pos::{Copied, Position};
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity};
use crate::ext::Navmesh;
use silkroad_game_base::{GlobalPosition, Heading, LocalPosition};
use silkroad_navmesh::{dungeon::DungeonMesh, GlobalNavmesh};
use silkroad_protocol::mounts::{CompanionResponse, COMPANION_PICKUP};
use silkroad_protocol::movement::PlayerMovementResponse;
use silkroad_protocol::spawn::{EntitySpawn, EntityTypeSpawnData};
use silkroad_protocol::movement::EntityMovementState;
use skrillax_server::DetachedPeer;
use std::time::Duration;

const CAVE: u16 = 0x8001;

fn at(x: f32, y: f32, z: f32) -> Position {
    Position::new(LocalPosition(CAVE.into(), cgmath::Vector3::new(x, y, z)).to_global(), Heading(0.))
}

/// Two floors above each other. The wall on the lower one ends at z 100, the one at x 300 has no end.
fn cave() -> Navmesh {
    let floors = [([-400., -400.], [400., 400.], 0.), ([-400., -400.], [400., 400.], 200.)];
    let walls = [([0., -400.], [0., 100.], 0.), ([300., -400.], [300., 400.], 0.)];
    let mut mesh = GlobalNavmesh::default();
    mesh.insert_dungeon(CAVE.into(), DungeonMesh::flat(&floors, &walls));
    mesh.into()
}

fn with_wolf(place: Position) -> (Game, Entity, DetachedPeer) {
    let mut game = Game::arena();
    game.app.insert_resource(cave());
    let (owner, peer, _) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, wolf(1), i64::MAX), place);
    game.app.update();
    received(&peer);
    (game, owner, peer)
}

fn go(game: &mut Game, owner: Entity, place: Position) {
    *game.app.world_mut().get_mut::<Position>(owner).unwrap() = place;
}

fn pet_at(game: &Game, owner: Entity, kind: Kind) -> Position {
    game.app.world().resource::<Companions>().0[&(owner, kind)].position
}

/// Lets time pass. Every step of the pet stays on a floor and out of the walls.
fn walk(game: &mut Game, owner: Entity, kind: Kind, steps: u32, mut done: impl FnMut(&Game) -> bool) -> bool {
    for _ in 0..steps {
        let (before, id) = {
            let pet = &game.app.world().resource::<Companions>().0[&(owner, kind)];
            (pet.position, pet.object.unique_id)
        };
        game.wait(50);
        let pet = &game.app.world().resource::<Companions>().0[&(owner, kind)];
        if pet.object.unique_id == id {
            let nav = game.app.world().resource::<Navmesh>();
            let place = |at: &Position| at.position().to_local().1;
            assert!(!nav.separated(&before, &pet.position), "through a wall: {:?} {:?}", place(&before), place(&pet.position));
            let y = pet.position.position().0.y;
            assert!(nav.dungeon_floor(pet.position.position()).is_some_and(|floor| (floor - y).abs() < 1.));
        }
        if done(game) {
            return true;
        }
    }
    false
}

#[derive(Debug, PartialEq)]
enum Seen {
    Move(String),
    Spawn { moving: bool },
    Picked(Option<u16>),
}

fn received(peer: &DetachedPeer) -> Vec<Seen> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
        let packet = match packet.into_packet::<PlayerMovementResponse>() {
            Ok(step) => return Some(Seen::Move(format!("{step:?}"))),
            Err(packet) => packet,
        };
        let packet = match packet.into_packet::<EntitySpawn>() {
            Ok(EntitySpawn { data: EntityTypeSpawnData::Companion { movement, .. } }) => {
                return Some(Seen::Spawn { moving: matches!(movement, EntityMovementState::Moving { .. }) });
            },
            Ok(_) => return None,
            Err(packet) => packet,
        };
        match packet.into_packet::<CompanionResponse>() {
            Ok(CompanionResponse::Success { operation: COMPANION_PICKUP, .. }) => Some(Seen::Picked(None)),
            Ok(CompanionResponse::Failure { operation: COMPANION_PICKUP, reason, .. }) => Some(Seen::Picked(Some(reason))),
            _ => None,
        }
    }).collect()
}

/// This player sees the owner of a pet.
fn watch(game: &mut Game, viewer: Entity, owner: Entity) {
    let reference = EntityReference(owner, *game.app.world().get::<GameEntity>(owner).unwrap());
    game.app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(reference);
}

#[test]
fn a_pet_follows_around_the_corner_and_everybody_sees_the_same_way() {
    let (mut game, owner, peer) = with_wolf(at(-50., 0., 0.));
    let (viewer, others) = game.join(2, &[]);
    let (late, late_peer) = game.join(3, &[]);
    watch(&mut game, viewer, owner);
    game.app.update();
    assert_eq!(received(&others), [Seen::Spawn { moving: false }]);
    let goal = at(50., 0., 0.);
    go(&mut game, owner, goal);
    game.wait(50);
    watch(&mut game, late, owner);
    game.app.update();
    assert_eq!(received(&late_peer), [Seen::Spawn { moving: true }]);
    assert!(walk(&mut game, owner, Kind::Attack, 200, |game| {
        let place = pet_at(game, owner, Kind::Attack);
        place.distance_to(&goal) < 50. * 50. && !game.app.world().resource::<Navmesh>().separated(&place, &goal)
    }));
    walk(&mut game, owner, Kind::Attack, 40, |_| false);
    let steps = received(&peer);
    assert!((2..12).contains(&steps.len()) && steps.iter().all(|seen| matches!(seen, Seen::Move(_))), "{steps:?}");
    assert_eq!(received(&others), steps);
    assert!(steps.ends_with(&received(&late_peer)));
    walk(&mut game, owner, Kind::Attack, 100, |_| false);
    assert!(received(&peer).is_empty(), "it rests beside its owner");
}

#[test]
fn a_running_owner_is_followed_through_the_cave() {
    let (mut game, owner, _peer) = with_wolf(at(-200., 0., 0.));
    let turns = [at(-200., 0., 150.), at(150., 0., 150.), at(150., 0., -300.), at(20., 0., -300.)];
    let mut here = at(-200., 0., 0.);
    for turn in turns {
        while here.distance_to(&turn) > 1. {
            let way = turn.position().0 - here.position().0;
            let length = cgmath::InnerSpace::magnitude(way);
            here = at(0., 0., 0.).beside(GlobalPosition(here.position().0 + way * (4f32.min(length) / length)), Heading(0.));
            go(&mut game, owner, here);
            walk(&mut game, owner, Kind::Attack, 1, |_| false);
        }
    }
    let id = game.wolf(owner);
    assert!(walk(&mut game, owner, Kind::Attack, 200, |game| {
        pet_at(game, owner, Kind::Attack).distance_to(&here) < 50. * 50.
    }));
    assert_eq!(game.wolf(owner), id, "it came on foot");
}

#[test]
fn a_pet_without_a_way_appears_beside_its_owner() {
    // Behind a closed wall, on the floor above, and right above the pet.
    for goal in [at(350., 0., 0.), at(100., 200., 200.), at(250., 200., 0.)] {
        let (mut game, owner, peer) = with_wolf(at(250., 0., 0.));
        let (viewer, others) = game.join(2, &[]);
        watch(&mut game, viewer, owner);
        game.app.update();
        received(&others);
        let id = game.wolf(owner).unwrap();
        go(&mut game, owner, goal);
        walk(&mut game, owner, Kind::Attack, 20, |_| false);
        assert_eq!(game.wolf(owner), Some(id), "not at once");
        assert!(walk(&mut game, owner, Kind::Attack, 40, |game| game.wolf(owner).is_some_and(|new| new != id)));
        let pet = pet_at(&game, owner, Kind::Attack);
        assert!((100.0..=225.0).contains(&pet.distance_to(&goal)));
        assert!(!game.app.world().resource::<Navmesh>().separated(&pet, &goal));
        assert_eq!(received(&others), [Seen::Spawn { moving: false }]);
        received(&peer);
        walk(&mut game, owner, Kind::Attack, 100, |_| false);
        assert!(received(&peer).is_empty(), "and stays there");
    }
}

#[test]
fn another_room_copy_or_the_way_out_takes_the_pet_along() {
    let copy = Copied::new(1.try_into().unwrap(), at(0., 0., 0.).position());
    let other_room = Position::new(LocalPosition(0x8007.into(), cgmath::Vector3::new(0., 0., 0.)).to_global(), Heading(0.));
    for goal in [super::tests::place(1000.), other_room, at(-50., 0., 0.).inside(copy)] {
        let (mut game, owner, _peer) = with_wolf(at(-50., 0., 0.));
        // In the middle of a detour.
        go(&mut game, owner, at(50., 0., 0.));
        walk(&mut game, owner, Kind::Attack, 5, |_| false);
        go(&mut game, owner, goal);
        game.wait(50);
        let pet = pet_at(&game, owner, Kind::Attack);
        assert_eq!(pet.copy_number(), goal.copy_number());
        if goal.location().region().id() == CAVE {
            assert!((100.0..=225.0).contains(&pet.distance_to(&goal)));
        } else {
            // No mesh for those two destinations in this fixture. Never invent a floor.
            assert!(pet.position() == goal.position());
        }
        assert!(game.app.world().resource::<Companions>().0[&(owner, Kind::Attack)].destination.is_none());
    }
}

#[test]
fn a_drop_behind_a_corner_is_fetched_but_none_through_a_wall_or_a_floor() {
    let potion = || item(12, TypeId(3, 3, 1, 1), 1);
    // Around the corner, thinly behind the closed wall, right above the pet.
    for (start, place, reason) in [
        (at(-20., 0., 0.), at(20., 0., 0.), None),
        (at(295., 0., 0.), at(305., 0., 0.), Some(1)),
        (at(100., 0., 0.), at(100., 200., 0.), Some(1)),
    ] {
        let mut game = Game::new();
        game.app.insert_resource(cave());
        let (owner, peer) = game.join(1, &[]);
        let (bag, keeper) = shop_pet();
        game.app.world_mut().entity_mut(owner).insert((bag, keeper, start));
        let type_id = TypeId(3, 2, 1, 2).to_packed_le_bytes();
        game.send(owner, ItemUseRequest { slot: 17, type_id, extra: vec![] });
        game.finish_summon_save(owner, Kind::Pickup);
        let vehicle = game.app.world().resource::<Companions>().shown_pet(owner, PET).unwrap();
        let drop = game.drop_item(9001, 0., potion(), None);
        game.app.world_mut().entity_mut(drop).insert(place);
        received(&peer);
        game.send(owner, CompanionRequest { vehicle, operation: COMPANION_PICKUP, payload: 9001u32.to_le_bytes().to_vec() });
        let mut answers = received(&peer);
        walk(&mut game, owner, Kind::Pickup, 199, |_| {
            answers.extend(received(&peer));
            answers.iter().any(|seen| matches!(seen, Seen::Picked(_)))
        });
        assert_eq!(answers.iter().filter(|seen| matches!(seen, Seen::Picked(_))).collect::<Vec<_>>(), [&Seen::Picked(reason)]);
        assert_eq!(game.app.world().get_entity(drop).is_err(), reason.is_none());
        if reason.is_none() {
            assert!(!game.app.world().get::<PlayerInventory>(owner).unwrap().busy());
            assert!(walk(&mut game, owner, Kind::Pickup, 200, |game| {
                let pet = pet_at(game, owner, Kind::Pickup);
                pet.distance_to(&start) < 50. * 50. && !game.app.world().resource::<Navmesh>().separated(&pet, &start)
            }), "back to the owner");
        }
    }
}

#[test]
fn a_target_without_a_way_is_given_up_after_one_search() {
    let (mut game, owner, _peer) = with_wolf(at(250., 0., 0.));
    let nav = cave();
    let mut pets = game.app.world_mut().resource_mut::<Companions>();
    let pet = pets.get_mut(owner, Kind::Attack).unwrap();
    let mut searches = Searches::default();
    let mut now = Duration::from_secs(10);
    searches.deal(std::iter::empty());
    assert!(matches!(pet.approach(&nav, at(350., 0., 0.).position(), 5., 10., now, &mut searches), Step::NoWay));
    assert!(matches!(pet.approach(&nav, at(350., 0., 0.).position(), 5., 10., now, &mut searches), Step::Stay));
    now += Duration::from_secs(1);
    // A target in view needs no search. The pet stops before it.
    searches = Searches::default();
    assert!(matches!(pet.approach(&nav, at(150., 0., 0.).position(), 5., 10., now, &mut searches), Step::Go(_)));
    assert!((pet.destination.unwrap().0.x - at(155., 0., 0.).position().0.x).abs() < 0.1);
    // It moved a little. The pet keeps walking.
    assert!(matches!(pet.approach(&nav, at(145., 0., 0.).position(), 5., 10., now, &mut searches), Step::Stay));
    assert!(matches!(pet.approach(&nav, at(130., 0., 0.).position(), 5., 10., now, &mut searches), Step::Go(_)));
}

/// A leg that ends behind a wall, as when a gate closes in front of the pet.
#[test]
fn a_pet_stops_at_a_wall_that_was_not_there_before() {
    let (mut game, owner, _peer) = with_wolf(at(250., 0., 0.));
    for _ in 0..40 {
        let mut pets = game.app.world_mut().resource_mut::<Companions>();
        pets.get_mut(owner, Kind::Attack).unwrap().destination = Some(at(350., 0., 0.).position());
        walk(&mut game, owner, Kind::Attack, 1, |_| false);
    }
    let place = pet_at(&game, owner, Kind::Attack);
    assert!((290. ..300.).contains(&place.position().to_local().1.x));
}

/// `count` owners with a pet each, all of them behind the wall.
fn crowd(count: u32) -> (Game, Vec<Entity>) {
    let mut game = Game::arena();
    game.app.insert_resource(cave());
    let owners = (0..count).map(|number| {
        let (owner, _peer) = game.join(1 + number, &[]);
        let start = at(-150. + (number % 10) as f32 * 12., 0., -300. + (number / 10) as f32 * 12.);
        game.app.world_mut().entity_mut(owner).insert(start);
        let object = *game.app.world().get::<GameEntity>(owner).unwrap();
        let pet = Pet::new(PET, 14, Kind::Pickup, super::tests::model(), i64::MAX);
        let (bag, keeper) = shop_pet();
        game.app.world_mut().entity_mut(owner).insert((bag, keeper));
        game.app.world_mut().resource_scope(|world, mut pets: Mut<Companions>| {
            assert!(pets.summon(owner, object, start, &pet, &mut world.resource_mut::<crate::ext::EntityIdPool>()));
        });
        owner
    }).collect();
    game.app.update();
    (game, owners)
}

#[test]
fn many_pets_share_a_few_searches_and_each_gets_its_turn() {
    let (mut game, owners) = crowd(100);
    for &owner in &owners {
        let there = game.app.world().get::<Position>(owner).unwrap().position().to_local();
        go(&mut game, owner, at(-there.1.x.min(-20.), 0., there.1.z));
    }
    let started = |game: &Game| {
        let pets = game.app.world().resource::<Companions>();
        owners.iter().filter(|&&owner| pets.0[&(owner, Kind::Pickup)].destination.is_some()).count()
    };
    for frame in 1..=100 / SEARCHES {
        game.wait(1);
        assert!(started(&game) <= frame * SEARCHES, "frame {frame}: {}", started(&game));
    }
    game.wait(1);
    assert_eq!(started(&game), 100);
    for _ in 0..600 {
        game.wait(50);
    }
    let nav = game.app.world().resource::<Navmesh>();
    for &owner in &owners {
        let (pet, place) = (pet_at(&game, owner, Kind::Pickup), *game.app.world().get::<Position>(owner).unwrap());
        assert!(pet.distance_to(&place) <= 50. * 50. && !nav.separated(&pet, &place),
            "pet {:?}, owner {:?}", pet.position().to_local().1, place.position().to_local().1);
    }
}

/// The wolf goes around the wall before it bites, and gives up what it cannot reach.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn an_attack_pet_goes_around_the_wall_to_its_target() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    use silkroad_data::DataEntry;
    let model = crate::world::WorldData::characters().find_code("COS_P_WOLF_001").unwrap();
    let monster = crate::world::WorldData::characters().find_code("MOB_CH_MANGNYANG").unwrap();
    for (start, place, reachable) in [
        (at(-60., 0., 0.), at(60., 0., 0.), true),
        // Near enough to bite, but the wall is between them.
        (at(-4., 0., 0.), at(14., 0., 0.), true),
        (at(295., 0., 0.), at(305., 0., 0.), false),
        (at(100., 0., 0.), at(100., 200., 0.), false),
    ] {
        let mut game = Game::arena();
        game.app.insert_resource(cave());
        let (owner, _peer, uid) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, model, i64::MAX), start);
        let prey = game.prey(owner, 9001, monster.ref_id(), place, 100_000);
        game.send(owner, super::combat_tests::command(uid, COMPANION_ATTACK, Some(9001)));
        let bitten = walk(&mut game, owner, Kind::Attack, 200, |game| {
            game.app.world().get::<crate::comp::Health>(prey.0).unwrap().current_health < 100_000
        });
        assert_eq!(bitten, reachable, "{:?}", place.position().0);
        assert_eq!(game.fighting(owner), reachable);
        let pet = pet_at(&game, owner, Kind::Attack);
        assert_eq!(game.app.world().resource::<Navmesh>().separated(&pet, &place), !reachable);
    }
}

/// Owners run through the real caves with a pet each. Prints what a frame costs.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn pets_in_the_real_caves_stay_out_of_the_walls() {
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let npcs = silkroad_data::npc_pos::NpcPosition::from(&open("SILKROAD_MEDIA_PK2")).unwrap();
    let nav: Navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |r| r.is_dungeon())
        .unwrap().into();
    let (mut game, owners) = crowd(200);
    // Each owner stands at a spawn point, its pet at another one within 60 m and out of sight.
    let spots: Vec<Position> = npcs.iter().filter(|spawn| spawn.region >= 0x8000).filter_map(|spawn| {
        let place = LocalPosition(spawn.region.into(), cgmath::Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
        Some(Position::new(place.to_location().with_y(nav.dungeon_floor(place)?), Heading(0.)))
    }).collect();
    let pairs: Vec<_> = spots.iter().enumerate().filter_map(|(index, a)| {
        let b = spots[index + 1..].iter().find(|b| {
            a.location().region() == b.location().region() && a.distance_to(b) < 600. * 600. && nav.separated(a, b)
        })?;
        Some((*a, *b))
    }).collect();
    assert!(pairs.len() >= 200, "{}", pairs.len());
    let (mut slowest, mut without) = (Duration::ZERO, 0);
    for (a, b) in &pairs {
        let start = std::time::Instant::now();
        without += u32::from(nav.pet_waypoint(a.position(), b.position(), |_| true).is_none());
        slowest = slowest.max(start.elapsed());
    }
    println!("{} pairs, {without} without a way, slowest search {slowest:?}", pairs.len());
    game.app.insert_resource(nav);
    let step = pairs.len() / owners.len();
    for (&owner, (a, b)) in owners.iter().zip(pairs.iter().step_by(step)) {
        go(&mut game, owner, *b);
        let mut pets = game.app.world_mut().resource_mut::<Companions>();
        pets.get_mut(owner, Kind::Pickup).unwrap().position = *a;
    }
    let ids: Vec<_> = owners.iter().map(|owner| game.app.world().resource::<Companions>().0[&(*owner, Kind::Pickup)].object.unique_id).collect();
    let (mut frames, mut crossed) = (Vec::new(), Vec::new());
    for _ in 0..600 {
        let before: Vec<_> = owners.iter().map(|&owner| pet_at(&game, owner, Kind::Pickup)).collect();
        let start = std::time::Instant::now();
        game.wait(50);
        frames.push(start.elapsed());
        let pets = game.app.world().resource::<Companions>();
        let nav = game.app.world().resource::<Navmesh>();
        for ((owner, before), id) in owners.iter().zip(before).zip(&ids) {
            let pet = &pets.0[&(*owner, Kind::Pickup)];
            if pet.object.unique_id == *id && nav.separated(&before, &pet.position) {
                crossed.push((before.position().to_local().1, pet.position.position().to_local().1, pet.destination.map(|d| d.to_local().1)));
            }
        }
    }
    println!("{} crossings {:?}", crossed.len(), &crossed[..crossed.len().min(12)]);
    assert!(crossed.is_empty());
    let total: Duration = frames.iter().sum();
    frames.sort();
    println!("200 pets: mean {:?}, median {:?}, 99% {:?}, worst {:?}", total / 600, frames[300], frames[593], frames[599]);
    let mut placed = 0;
    for (&owner, id) in owners.iter().zip(&ids) {
        let pet = &game.app.world().resource::<Companions>().0[&(owner, Kind::Pickup)];
        placed += u32::from(pet.object.unique_id != *id);
        let place = game.app.world().get::<Position>(owner).unwrap();
        assert!(pet.position.distance_to(place) <= 50.5 * 50.5, "pet {:?}, owner {:?}, leg {:?}",
            pet.position.position().to_local().1, place.position().to_local().1, pet.destination.map(|p| p.to_local().1));
    }
    println!("{placed} of 200 were placed beside their owner");
}
