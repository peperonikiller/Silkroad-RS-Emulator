//! Dimension Holes, their gates and the copies behind them. The game around them is the one of the
//! battlefield tests.
use super::*;
use crate::comp::pos::Copied;
use crate::comp::gold::GoldPouch;
use crate::game::instance::forgotten::{in_forgotten, Ground, HoleGate, HOLES};
use crate::game::inventory::checkout::{self, Pending};
use crate::persistence::VitalWrites;
use silkroad_definitions::type_id::TypeId;
use silkroad_protocol::inventory::ItemUseResponse;

const FIRST: usize = 0;
const FLAME: usize = 6;
const WORD: TypeId = TypeId(3, 3, 12, 7);

fn hole_game() -> Game {
    let mut game = Game::new();
    {
        let mut settings = game.app.world_mut().resource_mut::<GameConfig>();
        settings.systems.forgotten_world = true;
        settings.dungeons.forgotten_world.pillar_chance = 1.;
    }
    game.app.init_resource::<Time>()
        .init_resource::<Pending>()
        .init_resource::<VitalWrites>()
        .add_message::<crate::event::ClientDisconnectedEvent>()
        .add_systems(Update, checkout::finish);
    let open = [FIRST, 1, FLAME].map(|index| {
        let place = HOLES[index].entrance().position();
        let stone = |id| (id, place, 0, Agent::default());
        let ground = Ground {
            lifetime: Duration::from_secs(120 * 60),
            stones: vec![stone(33345), stone(33346)],
            rulers: vec![(33634, place)],
            ..Ground::default()
        };
        (item_of(index), Arc::new(ground))
    });
    game.app.world_mut().resource_mut::<Instances>().grounds = Some(open.into());
    game
}

fn item_of(index: usize) -> u32 {
    HOLES[index].hole.as_ref().unwrap().item
}

/// Players of level 40 in a town, each with the easiest hole in slot 17.
fn join<const N: usize>(game: &mut Game) -> [(Entity, DetachedPeer); N] {
    std::array::from_fn(|index| {
        let (player, peer) = game.join(index as u32 + 1, 40);
        game.change(player, |player| { player.insert(GoldPouch::new(0)); });
        give(game, player, FIRST);
        (player, peer)
    })
}

fn give(game: &mut Game, player: Entity, index: usize) {
    game.change(player, |player| {
        let mut bag = player.get_mut::<PlayerInventory>().unwrap();
        let slot = bag.slot_from_raw(17).unwrap();
        bag.set_item(slot, crate::game::companions::tests::item(item_of(index), WORD, 1)).unwrap();
        bag.take_final_slots();
    });
}

fn holds(game: &Game, player: Entity) -> bool {
    let bag = game.app.world().get::<PlayerInventory>(player).unwrap();
    bag.get_item_at(bag.slot_from_raw(17).unwrap()).is_some()
}

fn request() -> ItemUseRequest {
    ItemUseRequest { slot: 17, type_id: WORD.to_packed_le_bytes(), extra: vec![] }
}

fn answers(peer: &DetachedPeer) -> Vec<Result<u16, u16>> {
    sent::<ItemUseResponse>(peer).into_iter().map(|reply| match reply {
        ItemUseResponse::Success { remaining_amount, .. } => Ok(remaining_amount),
        ItemUseResponse::Failure { error_code } => Err(error_code),
    }).collect()
}

/// Unique ID and entity of every gate.
fn gates(game: &mut Game) -> Vec<(u32, Entity)> {
    let mut gates = game.app.world_mut().query_filtered::<(&GameEntity, Entity), With<HoleGate>>();
    let found: Vec<_> = gates.iter(game.app.world()).map(|(object, entity)| (object.unique_id, entity)).collect();
    for &(uid, entity) in &found {
        game.app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
    }
    found
}

/// Uses the hole, with a database that says yes. Gives back the new gate.
fn dig(game: &mut Game, player: Entity) -> u32 {
    let before = gates(game);
    game.send(player, request());
    game.app.world_mut().resource_mut::<Pending>().answer_for_test(true);
    game.app.update();
    let new: Vec<_> = gates(game).into_iter().filter(|gate| !before.contains(gate)).collect();
    assert_eq!(new.len(), 1);
    new[0].0
}

fn walk_in(game: &mut Game, player: Entity, gate: u32) -> u32 {
    game.send(player, GateTravel { unique_id: gate, target: GateTravelTarget::Instance(0) });
    game.arrive(player);
    game.copy(player)
}

/// The exit and the recall pillar of a copy.
fn stones(game: &mut Game, copy: u32) -> [u32; 2] {
    let mut npcs = game.app.world_mut().query::<(Entity, &GameEntity, &NPC, &Position)>();
    let found: Vec<_> = npcs.iter(game.app.world()).filter(|(.., place)| place.copy_number() == copy)
        .map(|(entity, object, npc, _)| (entity, *object, npc.option_mask)).collect();
    [(33345, menu::LEAVE), (33346, menu::CALL_PARTY)].map(|(reference, bit)| {
        let &(entity, object, mask) = found.iter().find(|row| row.1.ref_id == reference).unwrap();
        assert_ne!(mask & 1 << bit, 0);
        game.app.world_mut().resource_mut::<EntityLookup>().add_entity(object.unique_id, entity);
        object.unique_id
    })
}

#[test]
fn a_hole_leads_the_party_into_a_copy_and_out_again() {
    let mut game = hole_game();
    let [(leader, pl), (member, pm), (stranger, ps)] = join(&mut game);
    game.party(&[leader, member]);
    let gate = dig(&mut game, leader);
    assert_eq!((answers(&pl), holds(&game, leader)), (vec![Ok(0)], false));
    // Only the owner goes through the gate.
    for (player, peer) in [(member, &pm), (stranger, &ps)] {
        assert_eq!(walk_in(&mut game, player, gate), 0);
        assert!(refused(peer).is_some());
    }
    let copy = walk_in(&mut game, leader, gate);
    assert!(copy != 0 && sent::<GateTravelResult>(&pl).contains(&GateTravelResult::Success));
    assert_eq!((game.region(leader), game.monsters().len()), (32484, 1));

    // The others come by the pillar beside the entrance.
    let [exit, pillar] = stones(&mut game, copy);
    game.send(leader, CallListRequest { npc: pillar });
    game.app.update();
    let rows = sent::<CallListReply>(&pl);
    assert!(matches!(&rows[..], [CallListReply::Rows(rows)]
        if rows.len() == 1 && rows[0].state == CallState::Possible && rows[0].level == 40), "{rows:?}");
    game.send(leader, CallRequest { member: 2 });
    let question = sent::<CallQuestion>(&pm).pop().unwrap();
    game.send(member, CallAnswer { call: question.call, unknown: 0, accepted: 1 });
    assert!(game.arrive(member));
    assert_eq!((game.copy(member), holds(&game, member)), (copy, true));

    // Out, and in again through the same gate.
    game.send(leader, LeaveDungeonRequest { npc: exit });
    assert_eq!(sent::<LeaveDungeonReply>(&pl), [LeaveDungeonReply::Success]);
    assert!(game.arrive(leader));
    assert_eq!((game.copy(leader), game.region(leader)), (0, 25000));
    assert_eq!(walk_in(&mut game, leader, gate), copy);
    assert_eq!(game.open_copies(), 1);
}

/// The wreck, seen in the official client: clicks past the edge of a map square did nothing.
#[test]
fn a_copy_of_many_regions_can_be_crossed_on_foot() {
    use bevy::ecs::system::RunSystemOnce;
    use silkroad_protocol::movement::{MovementTarget, PlayerMovementRequest};
    type Clicks = Messages<PlayerInputEvent<PlayerMovementRequest>>;
    let mut game = hole_game();
    game.app.init_resource::<Clicks>();
    let [(player, _peer)] = join(&mut game);
    let wreck = HOLES.iter().find(|hole| hole.entrance().position().region().id() == 29427).unwrap();
    let mut goes_to = |from: Position, region: u16, x: i32, z: i32| {
        game.change(player, |player| {
            let number = std::num::NonZeroU32::new(7).unwrap();
            let inside = from.inside(Copied::new(number, town().position()));
            player.insert((inside, GoalTracker::default()));
        });
        let kind = MovementTarget::targetlocation(region, x, -780, z);
        // Alone, because the other systems send everybody home whose copy does not exist.
        let world = game.app.world_mut();
        let there = silkroad_game_base::LocalLocation(region.into(), cgmath::Vector2::new(x as f32, z as f32)).to_global();
        world.insert_resource(Navmesh::flat_for_test(there.region()));
        world.resource_mut::<Clicks>().clear();
        world.write_message(PlayerInputEvent::new(player, PlayerMovementRequest { kind }));
        world.run_system_once(crate::agent::system::movement_input).unwrap();
        world.get::<GoalTracker>(player).unwrap().has_goal()
    };
    let mut heads_for = |from: Position, region: u16| goes_to(from, region, 1800, 1500);
    // West, east and south of the entrance lies the ship, a town does not.
    assert!([29427, 29426, 29428, 29171].iter().all(|&region| heads_for(wreck.entrance(), region)));
    assert!(!heads_for(wreck.entrance(), 25000));
    // The other wreck is another copy.
    assert!(!heads_for(wreck.entrance(), 28644));
    // The same in the Pharaoh's Tomb, and never from one depth to another.
    let arrival = Position::new(LocalPosition(29631u16.into(), cgmath::Vector3::new(900., 0., 900.)).to_global(), Heading::from(0u16));
    assert!(heads_for(arrival, 29632) && !heads_for(arrival, 31423));
    // A battlefield has one region.
    assert!(!heads_for(data::entrance(), data::entrance().position().region().id() + 1));
    // The client names the region it stands in, also for a place behind its border.
    assert!(goes_to(wreck.entrance(), 29427, -30, 963) && goes_to(wreck.entrance(), 29427, 1950, 963));
    let field = data::entrance();
    let region = field.position().region().id();
    assert!(goes_to(field, region, 30, 963) && !goes_to(field, region, -30, 963) && !goes_to(field, region, 30, 1950));
}

#[test]
fn whoever_may_not_use_the_hole_keeps_it() {
    use codes::hole::*;
    type Change = fn(&mut EntityWorldMut);
    let cases: [(Change, bool, u16); 8] = [
        (|_| {}, false, NO_PARTY),
        (|player| { player.insert(Leveled::new(51, 51)); }, true, LEVEL),
        // The level of today counts, not the highest one.
        (|player| { player.insert(Leveled::new(34, 50)); }, true, LEVEL),
        (|player| player.get_mut::<Health>().unwrap().current_health = 0, true, DEAD),
        (|player| player.get_mut::<PlayerInventory>().unwrap().quest_pending = true, true, BUSY),
        (|player| { player.insert(crate::game::free_pvp::FreePvp::in_team(1)); }, true, BUSY),
        (|player| {
            let place = LocalPosition(silkroad_definitions::Region::new(19019), cgmath::Vector3::new(500., 0., 500.));
            player.insert(Position::new(place.to_global(), Heading(0.)));
        }, true, NOT_IN_TOWN),
        (|player| {
            let place = player.get::<Position>().unwrap().inside(crate::comp::pos::Copied::new(
                std::num::NonZeroU32::new(900).unwrap(), town().position(),
            ));
            player.insert(place);
        }, true, UNAVAILABLE),
    ];
    for (index, (change, party, code)) in cases.into_iter().enumerate() {
        let mut game = hole_game();
        let [(leader, peer), (member, _pm)] = join(&mut game);
        if party {
            game.party(&[leader, member]);
        }
        game.change(leader, change);
        game.send(leader, request());
        assert_eq!((answers(&peer), holds(&game, leader)), (vec![Err(code)], true), "case {index}");
        assert_eq!(gates(&mut game).len(), 0, "case {index}");
    }
    let mut game = hole_game();
    let [(leader, pl), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    game.send(member, request());
    assert_eq!((answers(&pm), holds(&game, member)), (vec![Err(NOT_LEADER)], true));
    // Another type or something behind the request is no hole.
    for bad in [ItemUseRequest { type_id: [1, 2, 3, 4], ..request() }, ItemUseRequest { extra: vec![1], ..request() }] {
        game.send(leader, bad);
        assert_eq!((answers(&pl), holds(&game, leader)), (vec![Err(INVALID_ITEM)], true));
    }
}

#[test]
fn a_hole_is_only_gone_when_the_gate_stands() {
    let mut game = hole_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    // A second request while the first is stored changes nothing.
    game.send(leader, request());
    game.send(leader, request());
    assert_eq!(answers(&peer), [Err(codes::hole::BUSY)]);
    game.app.world_mut().resource_mut::<Pending>().answer_for_test(false);
    game.app.update();
    assert_eq!((answers(&peer), holds(&game, leader)), (vec![Err(codes::hole::BUSY)], true));
    assert!(gates(&mut game).is_empty());
    // It costs no waiting time either.
    dig(&mut game, leader);

    // Whoever leaves while the item is taken finds the gate later.
    let mut game = hole_game();
    let [(leader, _pl), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    game.send(leader, request());
    game.app.world_mut().resource_mut::<Pending>().answer_for_test(true);
    game.app.world_mut().despawn(leader);
    game.app.update();
    let gate = gates(&mut game)[0].0;
    let (back, _pb) = game.join(1, 40);
    game.party(&[back, member]);
    assert_eq!(walk_in(&mut game, member, gate), 0);
    assert!(refused(&pm).is_some());
    assert_ne!(walk_in(&mut game, back, gate), 0);
}

#[test]
fn the_same_player_waits_half_an_hour() {
    let mut game = hole_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let gate = dig(&mut game, leader);
    let again = |game: &mut Game| {
        give(game, leader, 1);
        sent::<ItemUseResponse>(&peer);
        game.send(leader, request());
        answers(&peer)
    };
    assert_eq!(again(&mut game), [Err(codes::hole::UNAVAILABLE)]);
    // Nobody went in, so the gate goes after ten minutes.
    game.step(9 * 60);
    assert_eq!(gates(&mut game)[0].0, gate);
    game.step(61);
    assert!(gates(&mut game).is_empty());
    assert_eq!(again(&mut game), [Err(codes::hole::TOO_EARLY)]);
    game.step(20 * 60);
    assert_eq!(again(&mut game), []);
    assert_eq!(game.app.world().resource::<Instances>().copies.len(), 0);
}

#[test]
fn the_gate_goes_with_its_copy() {
    let mut game = hole_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let gate = dig(&mut game, leader);
    let copy = walk_in(&mut game, leader, gate);
    let minutes = |peer: &DetachedPeer| -> Vec<u8> {
        sent::<GameNotification>(peer).into_iter()
            .filter_map(|note| if let GameNotification::DungeonCloses { minutes } = note { Some(minutes) } else { None })
            .collect()
    };
    let mut told = vec![];
    for _ in 0..119 {
        game.step(60);
        told.extend(minutes(&peer));
    }
    assert_eq!((told, game.copy(leader)), (vec![60, 10, 5], copy));
    assert_eq!(gates(&mut game).len(), 1);
    game.step(61);
    assert!(game.arrive(leader));
    game.step(1);
    assert_eq!((game.copy(leader), game.open_copies(), gates(&mut game).len()), (0, 0, 0));
    let mut left = game.app.world_mut().query::<&Position>();
    assert!(left.iter(game.app.world()).all(|place| place.copy_number() == 0));
}

#[test]
fn parties_stay_apart_and_only_four_fit() {
    let mut game = hole_game();
    let [(a, _pa), (b, pb), (c, pc), (d, _pd), (e, _pe), (f, _pf), (g, _pg)] = join(&mut game);
    let mut parties = Parties::for_test(&[a, b, c, d, e], 0);
    parties.form_for_test(&[f, g], 0);
    game.app.insert_resource(parties);
    let gates = [dig(&mut game, a), dig(&mut game, f)];
    let first = walk_in(&mut game, a, gates[0]);
    let second = walk_in(&mut game, f, gates[1]);
    assert!(first != 0 && second != 0 && first != second);
    let place = *game.app.world().get::<Position>(a).unwrap();
    for player in [b, c, d] {
        game.change(player, |player| { player.insert(place); });
    }
    let _ = stones(&mut game, first);
    let member = game.app.world().get::<GameEntity>(e).unwrap().unique_id;
    game.send(a, CallRequest { member });
    assert_eq!(sent::<CallReply>(&_pa), [CallReply::Failure { code: codes::call::FULL }]);
    // Whoever leaves the party leaves its copy, and a new leader cannot use the gate of the old one.
    let mut parties = Parties::for_test(&[b, a], 0);
    parties.form_for_test(&[f, g], 0);
    game.app.insert_resource(parties);
    game.step(1);
    game.change(b, |player| { player.insert(town()); });
    assert_eq!(walk_in(&mut game, b, gates[0]), 0);
    assert!(refused(&pb).is_some() && refused(&pc).is_none());
}

#[test]
fn the_window_of_the_gate_is_only_for_its_owner() {
    let mut game = hole_game();
    let [(leader, _pl), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    dig(&mut game, leader);
    let entity = gates(&mut game)[0].1;
    let gate = game.app.world().get::<HoleGate>(entity).unwrap();
    assert_eq!(gate.rows(1), Some(vec![silkroad_protocol::world::GateRow::Text("UIIT_STT_GOD_TOGUI".into())]));
    assert_eq!((gate.rows(2), gate.owner.as_str(), gate.item()), (None, "Player1", 33214));
}

#[test]
fn the_table_of_holes_is_complete() {
    let items: Vec<_> = (0..HOLES.len()).map(item_of).collect();
    assert_eq!(items, (33214..=33235).collect::<Vec<_>>());
    for arena in &HOLES {
        assert!(arena.holds(&arena.entrance()) && in_forgotten(arena.entrance().position().region()));
    }
}

/// The maps, monsters, exits and pillars of the real game data, and the monsters of a real copy.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn packed_forgotten_world_agrees_with_the_client_data() {
    use crate::ext::NpcPositionList;
    use crate::world::WorldData;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), in_forgotten);
    let navmesh = Navmesh::from(navmesh.unwrap());
    let mut npcs: NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    crate::game::quest_places::add(&GameConfig::default().systems, &mut npcs);
    let mut curses = vec![];
    for (index, arena) in HOLES.iter().enumerate() {
        let item = WorldData::items().find_id(item_of(index)).unwrap();
        assert!(item.common.type_id == WORD && item.common.service && item.max_stack_size == 1);
        let hole = arena.hole.as_ref().unwrap();
        let ground = Ground::read(hole, Duration::from_secs(60), &npcs, &navmesh).unwrap();
        let count = |id| ground.stones.iter().filter(|stone| stone.0 == id).count();
        println!("{}: {} nests, {} rulers, {} exits, {} pillars", arena.name, ground.nests.len(), ground.rulers.len(),
            count(33345), count(33346));
        assert!(count(33345) >= 1 && count(33346) >= 3 && ground.nests.len() >= 30, "{}", arena.name);
        curses.extend(ground.nests.iter().map(|nest| nest.monster.common.ref_id).filter(|id| (33614..=33617).contains(id)));
        // One ruler of the highest rank and its captains.
        let kings = ground.rulers.iter().filter(|(id, _)| (33634..=33655).contains(id)).count();
        assert!(kings == 1 && ground.rulers.len() >= 4, "{}", arena.name);
        let start = arena.entrance().position();
        let floor = |place: silkroad_game_base::GlobalPosition| if place.region().is_dungeon() {
            navmesh.dungeon_floor(place)
        } else {
            navmesh.walkable_height(place.to_location())
        };
        let height = floor(start).expect("the arrival has a floor");
        assert!((height - start.0.y).abs() < 60., "{}: {height} {}", arena.name, start.0.y);
        let wanted = ground.nests.iter().map(|nest| (nest.monster.common.ref_id, nest.place))
            .chain(ground.rulers.iter().copied())
            .chain(ground.stones.iter().map(|stone| (stone.0, stone.1)));
        for (id, place) in wanted {
            assert!(floor(place).is_some(), "{}: {id} has no floor", arena.name);
        }
    }
    // Quest 806 hunts them. One waits in each Shipwreck of these levels.
    curses.sort_unstable();
    assert_eq!(curses, [33614, 33615, 33616, 33617]);
}

#[test]
fn the_portals_of_the_egypt_temple_are_left_to_the_temple() {
    let mut game = hole_game();
    let [(player, peer)] = join(&mut game);
    let portal = game.app.world_mut().spawn(crate::game::egypt_temple::Portal::for_test()).id();
    game.app.world_mut().resource_mut::<EntityLookup>().add_entity(900, portal);
    for (gate, answered) in [(900, false), (901, true)] {
        game.send(player, GateTravel { unique_id: gate, target: GateTravelTarget::Instance(0) });
        assert_eq!(refused(&peer).is_some(), answered, "{gate}");
    }
}
