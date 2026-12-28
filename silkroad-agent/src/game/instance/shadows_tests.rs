//! The Dungeon of Vicious Shadows. The game around it is the one of the battlefield tests.
use super::*;
use crate::comp::gold::GoldPouch;
use crate::game::instance::shadows::{self, Ground, Stand, DUNGEON, EXIT, PRIEST, SLAVE, STONES, TICKETS};
use crate::game::instance::{binds_party, claims_travel, in_shadows, guides_inside, separate_copy};
use crate::game::inventory::checkout::{self, Pending};
use crate::persistence::VitalWrites;
use silkroad_definitions::type_id::TypeId;
use silkroad_protocol::dungeon::codes::{enter, shadows as codes};

const PRIEST_UID: u32 = 901;
const TICKET: TypeId = TypeId(3, 3, 13, 22);

fn away(x: f32) -> silkroad_game_base::GlobalPosition {
    let mut place = shadows::entrance().position();
    place.0.x -= x;
    place
}

/// In a row away from the arrival. The last one is out of reach from there.
fn stone_place(index: usize) -> silkroad_game_base::GlobalPosition {
    let mut place = shadows::entrance().position();
    place.0.z -= 120. * (index + 1) as f32;
    place
}

fn shadow_game() -> Game {
    let mut game = Game::new();
    game.app.world_mut().resource_mut::<GameConfig>().systems.vicious_shadows = true;
    game.app.init_resource::<Time>()
        .init_resource::<Pending>()
        .init_resource::<VitalWrites>()
        .add_message::<crate::event::ClientDisconnectedEvent>()
        .add_systems(Update, checkout::finish);
    let stand = |ref_id, place, option| Stand { ref_id, place, heading: 0, option, agent: Agent::default() };
    let mut stands = vec![stand(EXIT, away(0.), menu::LEAVE_SHADOWS), stand(SLAVE, away(0.), menu::START_SHADOWS)];
    stands.extend(STONES.iter().enumerate().map(|(i, stone)| stand(stone.0, stone_place(i), menu::RELEASE_SHADOW)));
    let bosses = std::array::from_fn(stone_place);
    game.app.world_mut().resource_mut::<Instances>().shadows = Some(Some(Arc::new(Ground { stands, bosses })));
    game.npc(PRIEST_UID, PRIEST, town());
    game
}

fn slot(bag: &PlayerInventory) -> silkroad_game_base::MainInventorySlot {
    bag.slot_from_raw(17).unwrap()
}

fn give(game: &mut Game, player: Entity, ticket: u32, amount: u16) {
    game.change(player, |player| {
        let mut bag = player.get_mut::<PlayerInventory>().unwrap();
        let slot = slot(&bag);
        bag.set_item(slot, crate::game::companions::tests::item(ticket, TICKET, amount)).unwrap();
        bag.take_final_slots();
    });
}

fn tickets(game: &Game, player: Entity) -> u16 {
    let bag = game.app.world().get::<PlayerInventory>(player).unwrap();
    bag.get_item_at(slot(bag)).map_or(0, |item| item.stack_size())
}

/// Players of level 80 in a town, each with two tickets.
fn join<const N: usize>(game: &mut Game) -> [(Entity, DetachedPeer); N] {
    std::array::from_fn(|index| {
        let (player, peer) = game.join(index as u32 + 1, 80);
        game.change(player, |player| { player.insert(GoldPouch::new(0)); });
        give(game, player, TICKETS[index % 3], 2);
        (player, peer)
    })
}

fn ask(game: &mut Game, player: Entity) {
    game.send(player, GateTravel { unique_id: PRIEST_UID, target: GateTravelTarget::City(341) });
}

fn orders(game: &Game) -> bool {
    game.app.world().resource::<Instances>().admissions.len() == 1
}

fn answer(game: &mut Game, saved: bool) {
    game.app.world_mut().resource_mut::<Pending>().answer_for_test(saved);
    game.app.update();
}

/// Pays and goes in. Gives back the copy.
fn enter(game: &mut Game, player: Entity) -> u32 {
    ask(game, player);
    assert!(orders(game));
    answer(game, true);
    assert!(game.arrive(player));
    game.app.update();
    game.copy(player)
}

fn stand_at(game: &mut Game, player: Entity, place: silkroad_game_base::GlobalPosition) {
    let there = game.app.world().get::<Position>(player).unwrap().beside(place, Heading(0.));
    game.change(player, |player| { player.insert(there); });
}

fn release(game: &mut Game, player: Entity, index: usize) {
    stand_at(game, player, stone_place(index));
    game.send(player, ShadowsRequest::Release { stone: STONES[index].0 });
}

/// References of the monsters that were ordered, with their copy.
fn ordered(game: &mut Game) -> Vec<(u32, u32)> {
    game.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain()
        .map(|order| (order.ref_id, order.beside.unwrap().copy_number())).collect()
}

fn state(running: u8, seconds: u32, released: u8) -> ShadowsNotice {
    ShadowsNotice::State { seconds, running, max_releases: 5, released }
}

fn failure(kind: u8, code: u16) -> ShadowsReply {
    ShadowsReply::failure(kind, code)
}

/// The messages of the dungeon in their order.
fn notices(peer: &DetachedPeer) -> Vec<ShadowsNotice> {
    sent::<ShadowsNotice>(peer)
}

/// Everything that came since the last look, because looking for one kind drops the others.
#[derive(Default)]
struct Seen {
    entered: bool,
    opened: bool,
    replies: Vec<ShadowsReply>,
    notices: Vec<ShadowsNotice>,
}

fn seen(peer: &DetachedPeer) -> Seen {
    use skrillax_packet::Packet;
    let mut seen = Seen::default();
    while let Some(packet) = peer.sent() {
        match packet.opcode() {
            GateTravelResult::ID => {
                seen.entered |= matches!(packet.into_packet::<GateTravelResult>(), Ok(GateTravelResult::Success));
            },
            GameNotification::ID => {
                seen.opened |= matches!(
                    packet.into_packet::<GameNotification>(), Ok(GameNotification::TombDepthChosen { world: 128 })
                );
            },
            ShadowsReply::ID => seen.replies.extend(packet.into_packet::<ShadowsReply>().ok()),
            ShadowsNotice::ID => seen.notices.extend(packet.into_packet::<ShadowsNotice>().ok()),
            _ => {},
        }
    }
    seen
}

#[test]
fn a_party_enters_with_tickets_starts_releases_and_leaves() {
    let mut game = shadow_game();
    let [(leader, pl), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    // The leader goes first.
    ask(&mut game, member);
    assert_eq!((refused(&pm), tickets(&game, member)), (Some(enter::LEADER_CHOOSES), 2));
    let copy = enter(&mut game, leader);
    assert_eq!((game.region(leader), tickets(&game, leader)), (0x801a, 1));
    let (l, m) = (seen(&pl), seen(&pm));
    assert!(l.entered && !l.opened && m.opened);
    assert_eq!((l.notices, m.notices), (vec![state(0, 1800, 0)], vec![]));
    assert_eq!(enter(&mut game, member), copy);
    assert_eq!((tickets(&game, member), game.open_copies()), (1, 1));
    assert_eq!((notices(&pl), notices(&pm)), (vec![], vec![state(0, 1800, 0)]));

    // Nothing can be released before the start, which anyone may give.
    release(&mut game, leader, 0);
    assert_eq!(sent::<ShadowsReply>(&pl), [failure(2, codes::NOT_PLAYING)]);
    game.send(member, ShadowsRequest::Start);
    let m = seen(&pm);
    assert_eq!((m.replies, m.notices), (vec![ShadowsReply::success(1)], vec![ShadowsNotice::Started]));
    assert_eq!(notices(&pl), [ShadowsNotice::Started]);
    game.send(member, ShadowsRequest::Start);
    assert_eq!(sent::<ShadowsReply>(&pm), [failure(1, codes::CANNOT_START)]);

    // The boss comes five seconds later, in this copy.
    release(&mut game, leader, 1);
    let told = ShadowsNotice::Released { player: "Player1".into(), monster: 42389 };
    let l = seen(&pl);
    assert_eq!((l.replies, l.notices), (vec![ShadowsReply::success(2)], vec![told.clone()]));
    assert_eq!(notices(&pm), [told]);
    game.step(4);
    assert_eq!(ordered(&mut game), []);
    game.step(1);
    assert_eq!(ordered(&mut game), [(42389, copy)]);
    game.step(1);
    assert_eq!(ordered(&mut game), []);

    // The way back is at its stone, and ends the membership in the party.
    stand_at(&mut game, leader, stone_place(4));
    game.send(leader, ShadowsRequest::Leave);
    assert_eq!((sent::<ShadowsReply>(&pl), game.copy(leader)), (vec![failure(3, codes::NOT_INSIDE)], copy));
    stand_at(&mut game, leader, away(0.));
    game.send(leader, ShadowsRequest::Leave);
    assert_eq!(sent::<ShadowsReply>(&pl), [ShadowsReply::success(3)]);
    assert!(game.arrive(leader));
    game.app.update();
    assert_eq!((game.copy(leader), game.region(leader)), (0, 25000));
    assert_eq!(notices(&pl), [ShadowsNotice::Closed]);
    assert!(game.app.world().resource::<Parties>().members(leader).is_none());
    // The rest may finish.
    game.step(1);
    assert_eq!(game.copy(member), copy);
}

#[test]
fn whoever_may_not_enter_keeps_the_ticket() {
    type Change = fn(&mut EntityWorldMut);
    let cases: [(Change, bool, u16); 8] = [
        (|_| {}, false, enter::PARTY_OF_TWO),
        // The level of today counts.
        (|player| { player.insert(Leveled::new(69, 90)); }, true, enter::LEVEL),
        (|player| player.get_mut::<Health>().unwrap().current_health = 0, true, enter::DEAD),
        (|player| { player.insert(crate::game::free_pvp::FreePvp::in_team(1)); }, true, enter::BUSY),
        (|player| player.get_mut::<PlayerInventory>().unwrap().quest_pending = true, true, enter::BUSY),
        (|player| {
            let id = player.id();
            player.world_scope(|world| { crate::game::jobs::dress_for_test(world, id, 3); });
        }, true, enter::JOB_OUTFIT),
        (|player| {
            let place = player.get::<Position>().unwrap().beside(
                LocalPosition(25000.into(), cgmath::Vector3::new(1500., 0., 500.)).to_global(), Heading(0.),
            );
            player.insert(place);
        }, true, enter::UNAVAILABLE),
        (|player| {
            let mut bag = player.get_mut::<PlayerInventory>().unwrap();
            let slot = slot(&bag);
            bag.set_item(slot, crate::game::companions::tests::item(42253, TICKET, 2)).unwrap();
        }, true, enter::NO_TICKET),
    ];
    for (index, (change, party, code)) in cases.into_iter().enumerate() {
        let mut game = shadow_game();
        let [(leader, peer), (member, _pm)] = join(&mut game);
        if party {
            game.party(&[leader, member]);
        }
        game.change(leader, change);
        ask(&mut game, leader);
        assert_eq!((refused(&peer), tickets(&game, leader)), (Some(code), 2), "case {index}");
        assert_eq!((orders(&game), game.open_copies()), (false, 0), "case {index}");
    }
    // The arena manager does not lead there, and the priest not into a battlefield.
    let mut game = shadow_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    for (unique_id, gate) in [(TOWN_NPC, 341), (PRIEST_UID, 230)] {
        game.send(leader, GateTravel { unique_id, target: GateTravelTarget::City(gate) });
        assert_eq!(refused(&peer), Some(enter::UNAVAILABLE));
    }
    // The map is not there.
    game.app.world_mut().resource_mut::<Instances>().shadows = Some(None);
    ask(&mut game, leader);
    assert_eq!((refused(&peer), tickets(&game, leader)), (Some(enter::UNAVAILABLE), 2));
}

#[test]
fn a_ticket_is_one_entry_also_when_something_goes_wrong() {
    let mut game = shadow_game();
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    // A second request while the first is stored takes nothing more.
    ask(&mut game, leader);
    ask(&mut game, leader);
    assert_eq!(refused(&peer), Some(enter::BUSY));
    // The write fails: no entry and no loss.
    answer(&mut game, false);
    game.app.update();
    assert_eq!((refused(&peer), tickets(&game, leader), game.open_copies()), (Some(enter::UNAVAILABLE), 2, 0));

    // The ticket is gone, but the player died in between. The next entry is free.
    ask(&mut game, leader);
    game.change(leader, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    answer(&mut game, true);
    assert_eq!((refused(&peer), tickets(&game, leader), game.open_copies()), (Some(enter::DEAD), 1, 0));
    game.change(leader, |player| player.get_mut::<Health>().unwrap().current_health = 100);
    ask(&mut game, leader);
    game.app.update();
    assert!(game.arrive(leader));
    assert!(game.copy(leader) != 0);
    assert_eq!(tickets(&game, leader), 1);

    // The same for a player who disconnected while the ticket was taken.
    ask(&mut game, member);
    game.app.world_mut().resource_mut::<Pending>().answer_for_test(true);
    game.app.world_mut().despawn(member);
    game.app.update();
    let (back, _pb) = game.join(2, 80);
    game.change(back, |player| { player.insert(GoldPouch::new(0)); });
    game.party(&[leader, back]);
    let party = game.app.world().resource::<Parties>().formed(leader).unwrap().0;
    let copy = game.copy(leader);
    game.app.world_mut().resource_mut::<Instances>().copies.get_mut(&copy).unwrap().party = Some(party);
    ask(&mut game, back);
    game.app.update();
    assert!(game.arrive(back));
    assert_eq!(game.copy(back), copy);
}

#[test]
fn five_releases_and_not_one_more() {
    let mut game = shadow_game();
    let [(leader, pl), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader);
    enter(&mut game, member);
    game.send(leader, ShadowsRequest::Start);
    sent::<ShadowsReply>(&pl);
    // Far from the stone, and for something that is no stone.
    for stone in [42404, 42388, 0] {
        game.send(leader, ShadowsRequest::Release { stone });
        assert_eq!(sent::<ShadowsReply>(&pl), [failure(2, codes::NO_MONSTER)]);
    }
    // The dead release nothing.
    stand_at(&mut game, leader, stone_place(0));
    game.change(leader, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    game.send(leader, ShadowsRequest::Release { stone: STONES[0].0 });
    assert!(sent::<ShadowsReply>(&pl).is_empty());
    game.change(leader, |player| player.get_mut::<Health>().unwrap().current_health = 100);
    // The same stone twice, then two players at the same moment for the last one.
    for index in [0, 0, 1, 2] {
        release(&mut game, leader, index);
        assert_eq!(sent::<ShadowsReply>(&pl), [ShadowsReply::success(2)]);
    }
    for player in [leader, member] {
        stand_at(&mut game, player, stone_place(4));
        game.app.world_mut().write_message(PlayerInputEvent::new(player, ShadowsRequest::Release { stone: STONES[4].0 }));
    }
    game.app.update();
    assert_eq!(sent::<ShadowsReply>(&pl), [ShadowsReply::success(2)]);
    assert_eq!(sent::<ShadowsReply>(&pm), [failure(2, codes::NO_RELEASE_LEFT)]);
    game.step(5);
    let mut bosses = ordered(&mut game);
    bosses.sort();
    assert_eq!(bosses, [42388, 42388, 42389, 42390, 42392].map(|boss| (boss, copy)));
    // Outside there is nothing to start or to release.
    let (outsider, po) = game.join(9, 80);
    for (request, kind) in [(ShadowsRequest::Start, 1), (ShadowsRequest::Release { stone: 42400 }, 2), (ShadowsRequest::Leave, 3)] {
        game.send(outsider, request);
        assert_eq!(sent::<ShadowsReply>(&po), [failure(kind, codes::NOT_INSIDE)]);
    }
}

#[test]
fn the_clock_starts_by_itself_and_sends_everybody_out() {
    let mut game = shadow_game();
    let [(leader, pl), (member, pm)] = join(&mut game);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader);
    notices(&pl);
    let mut told = vec![];
    for _ in 0..139 {
        game.step(60);
        told.extend(notices(&pl));
    }
    assert_eq!(told, [30, 20, 10, 5, 1].map(|minutes| ShadowsNotice::StartsIn { minutes }));
    game.step(60);
    assert_eq!(notices(&pl), [ShadowsNotice::Started]);
    // Whoever comes late sees the time that is left.
    game.step(10 * 60);
    release(&mut game, leader, 3);
    notices(&pl);
    assert_eq!(enter(&mut game, member), copy);
    assert_eq!(notices(&pm), [state(1, 1200, 1)]);
    let boss = game.monsters();
    let mut told = vec![];
    for _ in 0..19 {
        game.step(60);
        told.extend(notices(&pl));
    }
    assert_eq!(told, [10, 5, 1].map(|minutes| ShadowsNotice::ClosesIn { minutes }));
    assert!(sent::<GameNotification>(&pl).iter().all(|note| !matches!(note, GameNotification::DungeonCloses { .. })));
    // The dead go home dead.
    game.change(member, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    game.step(61);
    assert!(game.arrive(leader) && game.arrive(member));
    game.step(1);
    assert_eq!((game.copy(leader), game.region(leader), game.copy(member), game.open_copies()), (0, 25000, 0, 0));
    assert!(game.app.world().get::<Health>(member).unwrap().is_dead());
    assert_eq!((notices(&pl), notices(&pm)), (vec![ShadowsNotice::Closed], vec![ShadowsNotice::ClosesIn { minutes: 10 },
        ShadowsNotice::ClosesIn { minutes: 5 }, ShadowsNotice::ClosesIn { minutes: 1 }, ShadowsNotice::Closed]));
    assert!(boss.iter().all(|&boss| game.app.world().get_entity(boss).is_err()));
    let mut left = game.app.world_mut().query::<&Position>();
    assert!(left.iter(game.app.world()).all(|place| place.copy_number() == 0));
}

#[test]
fn two_parties_do_not_meet() {
    let mut game = shadow_game();
    let [(a, pa), (b, _pb), (c, pc), (d, _pd)] = join(&mut game);
    let mut parties = Parties::for_test(&[a, b], 0);
    parties.form_for_test(&[c, d], 0);
    game.app.insert_resource(parties);
    let (first, second) = (enter(&mut game, a), enter(&mut game, c));
    assert!(first != 0 && second != 0 && first != second);
    notices(&pa);
    notices(&pc);
    game.send(a, ShadowsRequest::Start);
    release(&mut game, a, 0);
    assert_eq!(notices(&pa).len(), 2);
    assert_eq!(notices(&pc), []);
    release(&mut game, c, 0);
    assert_eq!(sent::<ShadowsReply>(&pc), [failure(2, codes::NOT_PLAYING)]);
    game.step(5);
    assert_eq!(ordered(&mut game), [(42388, first)]);
    // A member follows the own leader.
    assert_eq!(enter(&mut game, d), second);
}

#[test]
fn whoever_leaves_in_another_way_can_come_back_for_a_ticket() {
    let mut game = shadow_game();
    let [(leader, pl), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader);
    enter(&mut game, member);
    notices(&pl);
    // Rising in the town after a death, a return scroll, or a new login.
    game.change(leader, |player| { player.insert(town()); });
    game.app.update();
    assert_eq!(notices(&pl), [ShadowsNotice::Closed]);
    assert_eq!((enter(&mut game, leader), tickets(&game, leader)), (copy, 0));
    assert_eq!(notices(&pl), [state(0, 1800, 0)]);
    game.change(leader, |player| { player.insert(town()); });
    ask(&mut game, leader);
    assert_eq!(refused(&pl), Some(enter::NO_TICKET));

    // A stranger is sent home. An empty copy goes after five minutes.
    game.party(&[leader, game.app.world().resource::<Parties>().members(leader).unwrap()[1]]);
    game.change(member, |player| { player.insert(town()); });
    for _ in 0..2 {
        game.step(301);
    }
    assert_eq!(game.open_copies(), 0);
}

/// A lost connection, a crash and a server stop all save this place.
#[test]
fn nobody_is_saved_inside() {
    let mut game = shadow_game();
    let [(leader, _pl), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let copy = enter(&mut game, leader);
    enter(&mut game, member);
    let place = game.app.world().get::<Position>(leader).unwrap();
    assert!(binds_party(place) && !binds_party(&town()));
    assert_eq!(place.saved().region().id(), 25000);
    // The others stay when one is gone.
    game.app.world_mut().despawn(leader);
    game.step(1);
    assert_eq!((game.copy(member), game.open_copies()), (copy, 1));
    game.send(member, ShadowsRequest::Start);
    game.step(29 * 60);
    assert_eq!(game.copy(member), copy);
}

#[test]
fn the_switch_and_the_gates() {
    let mut game = shadow_game();
    let request = GateTravel { unique_id: PRIEST_UID, target: GateTravelTarget::City(341) };
    let settings = game.app.world().resource::<GameConfig>();
    assert!(claims_travel(settings, &request) && guides_inside(PRIEST, settings));
    // It works without the other dungeons.
    let [(leader, peer), (member, _pm)] = join(&mut game);
    game.party(&[leader, member]);
    let systems = &mut game.app.world_mut().resource_mut::<GameConfig>().systems;
    (systems.battlefield_of_infinity, systems.pharaoh_tomb) = (false, false);
    assert_ne!(enter(&mut game, leader), 0);
    let mut game = shadow_game();
    game.app.world_mut().resource_mut::<GameConfig>().systems.vicious_shadows = false;
    let settings = game.app.world().resource::<GameConfig>();
    assert!(!claims_travel(settings, &request) && !guides_inside(PRIEST, settings));
    // The ordinary travel never leads there.
    assert!(separate_copy(340) && separate_copy(341));
    assert!(DUNGEON.holds(&DUNGEON.entrance()) && in_shadows(DUNGEON.entrance().position().region()));
    drop(peer);
}

/// The entry for the way in is in the menu of the priest, and only with the switch.
#[test]
fn the_priest_offers_the_way_in() {
    use silkroad_protocol::world::{NpcTalkRequest, TargetEntity, TargetEntityResponse, UnTargetEntity, GATE_MENU_BIT_TRAVEL};
    let entry = |on: bool| {
        let mut game = shadow_game();
        game.app.world_mut().resource_mut::<GameConfig>().systems.vicious_shadows = on;
        game.app
            .add_message::<PlayerInputEvent<TargetEntity>>()
            .add_message::<PlayerInputEvent<UnTargetEntity>>()
            .add_message::<PlayerInputEvent<NpcTalkRequest>>()
            .add_systems(Update, crate::game::target::player_update_target);
        let [(player, peer)] = join(&mut game);
        game.send(player, TargetEntity { unique_id: PRIEST_UID });
        game.app.update();
        let answers = sent::<TargetEntityResponse>(&peer);
        assert_eq!(answers.len(), 1);
        let shown = format!("{:?}", answers[0]);
        let mask = shown.split("option_mask: ").nth(1).unwrap().split(',').next().unwrap();
        mask.parse::<u64>().unwrap() & 1 << GATE_MENU_BIT_TRAVEL != 0
    };
    assert!(entry(true) && !entry(false));
}

/// Places, tickets, levels and bosses of the real game data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn packed_vicious_shadows_agree_with_the_client_data() {
    use crate::ext::NpcPositionList;
    use crate::world::WorldData;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), in_shadows);
    let navmesh = Navmesh::from(navmesh.unwrap());
    let npcs: NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    let arrival = shadows::entrance().position();
    let floor = navmesh.dungeon_floor(arrival).expect("the arrival has a floor");
    assert!((floor - arrival.0.y).abs() < 20., "{floor}");
    let ground = Ground::read(&npcs, &navmesh).unwrap();
    assert_eq!(ground.stands.len(), 7);
    let local = |place: silkroad_game_base::GlobalPosition| place.to_local().1;
    for stand in &ground.stands {
        println!("{} at {:?}, heading {}", stand.ref_id, local(stand.place), stand.heading);
    }
    for (index, place) in ground.bosses.iter().enumerate() {
        println!("{} at {:?}", STONES[index].1, local(*place));
    }
    let slave = ground.stands.iter().find(|stand| stand.ref_id == SLAVE).unwrap();
    assert!(navmesh.clear_segment(&Position::new(arrival, Heading(0.)), &Position::new(slave.place, Heading(0.)), |_| true));
    for ticket in TICKETS {
        let item = WorldData::items().find_id(ticket).unwrap();
        assert!(item.common.type_id == TICKET && item.common.service && item.max_stack_size == 50);
    }
    for (stone, boss) in STONES {
        let [stone, boss] = [stone, boss].map(|id| WorldData::characters().find_id(id).unwrap());
        println!("{} {}", stone.common.id, boss.common.id);
        assert!(boss.common.id.starts_with("MOB_BOSS_DUNGEON_") && crate::game::unique::has_timer(boss.rarity.kind()));
    }
    let gate = &WorldData::teleports()[&340];
    assert_eq!(gate.npc_id.map(|id| u32::from(id.get())), Some(PRIEST));
    let towns: Vec<_> = npcs.iter().filter(|spawn| spawn.npc_id == PRIEST).collect();
    assert_eq!(towns.len(), 7);
    assert!(towns.iter().all(|spawn| crate::world::monster_data::is_town(spawn.region.into())));
    let links: Vec<_> = WorldData::gate_links().iter().filter(|link| link.source_id == 340).collect();
    assert!(links.len() == 1 && links[0].target_id == 341);
    assert_eq!(links[0].levels().map(|(lowest, _)| lowest), Some(70));
    // The drops of the unique with the same name.
    let gold = silkroad_data::gold::load_gold_map(&media).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
    let tables = silkroad_loot::LootTables::load_and_compile(
        &dir, 1.0, WorldData::items(), WorldData::characters(), Box::leak(Box::new(gold)),
    ).unwrap();
    for ((_, boss), part) in STONES.into_iter().zip(["CH_TIGERWOMAN", "EU_KERBEROS", "AM_IVY", "OA_URUCHI", "KK_ISYUTARU"]) {
        let rarity = WorldData::characters().find_id(boss).unwrap().rarity;
        let material = format!("ITEM_ETC_ARCHEMY_MATERIAL_{part}");
        let found = (0..500).flat_map(|_| tables.generate(boss, rarity, &mut silkroad_loot::SystemRandom))
            .any(|item| item.reference.common.id.starts_with(&material));
        assert!(found, "{part}");
    }
}
