//! Two groups in the same map never meet. Attacks are in `free_pvp_tests`.
use crate::agent::state::{PickingUp, PickupParameter};
use crate::comp::drop::Drop;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::{Copied, Position};
use crate::comp::visibility::Visibility;
use crate::comp::{gold::GoldPouch, GameEntity, Health};
use crate::game::party::Parties;
use crate::game::player_activity::{update_player_activity, PlayerActivity};
use crate::game::quest::QuestPickup;
use crate::game::stall::tests::{definition, stack};
use crate::persistence::{ProgressionWrites, VitalSnapshot, VitalWrites};
use bevy::prelude::*;
use silkroad_game_base::{GlobalPosition, Heading, LocalPosition};
use skrillax_server::Connection;
use std::num::NonZeroU32;
use std::sync::Arc;

fn town() -> Position {
    let place = LocalPosition(silkroad_definitions::Region::new(25000), cgmath::Vector3::new(500., 0., 500.));
    Position::new(place.to_global(), Heading(0.))
}

fn field() -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 5., 10_000.)), Heading(0.))
}

fn copy(number: u32) -> Position {
    field().inside(Copied::new(NonZeroU32::new(number).unwrap(), town().position()))
}

#[test]
fn a_position_knows_its_copy_and_the_way_out() {
    let [one, two] = [1, 2].map(copy);
    // Every range check of skills, heals, trades, NPCs, chests and guilds uses one of these.
    for (a, b, near) in [(one, one, true), (one, two, false), (one, field(), false), (field(), field(), true)] {
        assert_eq!((a.distance_to(&b) == 0., a.gap_to(&b) == 0.), (near, near));
        assert_eq!((a.distance_to(&b).is_infinite(), a.gap_to(&b).is_infinite()), (!near, !near));
    }
    // Moving keeps the copy, and so does everything that appears next to somebody.
    let mut walker = one;
    walker.move_to(GlobalPosition(cgmath::Vector3::new(10_050., 5., 10_000.)));
    walker.step(walker.position(), Heading(90.));
    assert_eq!(walker.copy_number(), 1);
    assert_eq!(walker.beside(field().position(), Heading(0.)).copy_number(), 1);
    // Logout, crash and shutdown all store this snapshot.
    let saved = |position: &Position| {
        let snapshot = VitalSnapshot::new(position, &Health::new(100), &crate::comp::Mana::with_max(100), &GoldPouch::new(0));
        snapshot.place_for_test().region().id()
    };
    assert_eq!((saved(&walker), saved(&field())), (25000, field().position().region().id()));
}

#[test]
fn each_group_sees_only_its_own_copy() {
    let mut app = App::new();
    app.init_resource::<PlayerActivity>()
        .add_systems(Update, (update_player_activity, crate::game::visibility::visibility_update).chain());
    let place = |world: &mut World, uid, position| {
        let id = GameEntity { unique_id: uid, ref_id: 1 };
        world.spawn((id, position, Visibility::with_radius(500.))).id()
    };
    let world = app.world_mut();
    let players = [(1, copy(1)), (2, copy(1)), (3, copy(2)), (4, field())].map(|(uid, position)| {
        let player = place(world, uid, position);
        world.entity_mut(player).insert(Player::for_test("player"));
        player
    });
    // A monster in the first copy and a drop in the second.
    place(world, 5, copy(1));
    place(world, 6, copy(2));
    app.update();
    // Same region, but never the same group to look through.
    let region = copy(1).position().region();
    let buckets = [copy(1), copy(2), field()].map(|place| crate::game::visibility::bucket(&place, region));
    assert!(buckets[0] != buckets[1] && buckets[0] != buckets[2] && buckets[1] != buckets[2]);
    let seen = players.map(|player| {
        let view = app.world().get::<Visibility>(player).unwrap();
        let mut uids: Vec<_> = view.entities_in_radius.iter().map(|other| other.1.unique_id).collect();
        uids.sort();
        uids
    });
    assert_eq!(seen, [vec![2, 5], vec![1, 5], vec![6], vec![]]);
}

/// The pickup system with a database that nobody reaches.
fn ground(runtime: &Arc<tokio::runtime::Runtime>) -> App {
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Parties>()
        .init_resource::<crate::config::GameConfig>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .insert_resource(crate::tasks::TaskCreator::from(runtime.clone()))
        .insert_resource::<crate::ext::DbPool>(pool.into())
        .add_message::<QuestPickup>()
        .add_systems(Update, crate::agent::system::pickup);
    app
}

fn drop_item(app: &mut App, shared_party: Option<u32>) -> Entity {
    let item = stack(definition("ITEM", true), 3);
    let drop =
        Drop { owner: None, owner_character: None, shared_party, quest_id: None, trader: None, claimed: false, item };
    app.world_mut().spawn((drop, copy(1), GameEntity { unique_id: 9, ref_id: 1 })).id()
}

fn collector(app: &mut App, uid: u32, place: Position) -> Entity {
    let mut player = Player::for_test("player");
    player.character.state = silkroad_game_base::SpawningState::Finished;
    app.world_mut().spawn((
        (Client(Connection::detached().0), player, place, Health::new(100)),
        (PlayerInventory::for_test(20), GoldPouch::new(0), GameEntity { unique_id: uid, ref_id: 1907 }),
    )).id()
}

#[test]
fn the_others_read_who_got_a_shared_item() {
    use crate::chat::fixture::received;
    use silkroad_protocol::party::{LootAmount, PartyLoot};
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = ground(&runtime);
    let members = [1, 2, 3, 4].map(|uid| collector(&mut app, uid, copy(1)));
    let peers = members.map(|member| {
        let (connection, peer) = Connection::detached();
        app.world_mut().entity_mut(member).insert(Client(connection));
        peer
    });
    // The third one is loading and the fourth one is in no party.
    app.world_mut().get_mut::<Player>(members[2]).unwrap().character.state = silkroad_game_base::SpawningState::Loading;
    app.insert_resource(Parties::for_test(&members[..3], 2));
    let party = app.world().resource::<Parties>().loot_party(members[0]);
    let heard = || peers.each_ref().map(received::<PartyLoot>);
    // Whoever picks it up, the others hear who got it.
    for turn in [1, 2] {
        let drop = drop_item(&mut app, party);
        let item = app.world().get::<Drop>(drop).unwrap().item;
        let amount = if item.reference.common.type_id.1 == 3 { LootAmount::Stack(3) } else { LootAmount::Single };
        pick_up(&mut app, members[0], drop);
        let loot = PartyLoot { member: turn, item: item.reference.common.ref_id, amount };
        let mut expected = [vec![], vec![], vec![], vec![]];
        expected[2 - turn as usize] = vec![loot];
        assert_eq!(heard(), expected);
        app.world_mut().entity_mut(members[0]).remove::<PickingUp>();
    }
    // An item of the killer alone is nobody else's business.
    let drop = drop_item(&mut app, None);
    pick_up(&mut app, members[0], drop);
    assert!(heard().iter().all(Vec::is_empty));
}

#[test]
fn a_sharing_party_divides_the_gold_of_a_monster() {
    use crate::chat::fixture::received;
    use silkroad_game_base::{Item, ItemTypeData, SpawningState};
    use silkroad_protocol::party::{LootAmount, PartyLoot};
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    // Settings, amount, whether it fell from a monster, and what each of the six has afterwards.
    let nobody = [0, 0, 0, 0, 0];
    for (settings, amount, owned, one, others) in [
        (2, 1_000, true, 334, [333, 333, 0, 0, 0]),
        (3, 1_000, true, 334, [333, 333, 0, 0, 0]),
        (2, 2, true, 2, nobody),
        // Without item share, and for gold that a player put down.
        (1, 1_000, true, 1_000, nobody),
        (2, 1_000, false, 1_000, nobody),
    ] {
        let mut app = ground(&runtime);
        // The fourth is in another copy, the fifth is dead and the sixth is loading.
        let places = [copy(1), copy(1), copy(1), copy(2), copy(1), copy(1)];
        let members: Vec<_> = (1..).zip(places).map(|(uid, place)| collector(&mut app, uid, place)).collect();
        let peers: Vec<_> = members.iter().map(|&member| {
            let (connection, peer) = Connection::detached();
            app.world_mut().entity_mut(member).insert(Client(connection));
            peer
        }).collect();
        app.world_mut().get_mut::<Health>(members[4]).unwrap().current_health = 0;
        app.world_mut().get_mut::<Player>(members[5]).unwrap().character.state = SpawningState::Loading;
        app.insert_resource(Parties::for_test(&members, settings));
        let killer = crate::comp::EntityReference(members[0], GameEntity { unique_id: 1, ref_id: 1907 });
        let drop = drop_item(&mut app, None);
        let mut ground = app.world_mut().get_mut::<Drop>(drop).unwrap();
        ground.owner = owned.then_some(killer);
        ground.item = Item { type_data: ItemTypeData::Gold { amount }, ..ground.item };
        let item = ground.item.reference.common.ref_id;
        pick_up(&mut app, members[0], drop);
        assert!(app.world().get_entity(drop).is_err());
        let gold: Vec<_> = members.iter().map(|&member| app.world().get::<GoldPouch>(member).unwrap().amount()).collect();
        assert_eq!(gold, [&[one][..], &others].concat(), "settings {settings}, {amount} gold");
        assert_eq!(gold.iter().sum::<u64>(), u64::from(amount));
        // Everybody reads what the others got.
        let line = |member, amount| PartyLoot { member, item, amount: LootAmount::Gold(amount) };
        let shared = others[0] > 0;
        for (index, peer) in peers.iter().enumerate().take(5) {
            let mut expected = vec![line(2, 333), line(3, 333), line(1, 334)];
            expected.retain(|loot| shared && loot.member != index as u32 + 1);
            assert_eq!(received::<PartyLoot>(peer), expected, "member {}", index + 1);
        }
    }
}

fn pick_up(app: &mut App, player: Entity, target: Entity) {
    app.world_mut().entity_mut(player).insert(PickingUp::new(PickupParameter { target }));
    app.update();
}

fn carried(app: &App, player: Entity) -> usize {
    app.world().get::<PlayerInventory>(player).unwrap().items().count()
}

#[test]
fn a_drop_stays_in_its_copy() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = ground(&runtime);
    for (number, taken) in [(2, false), (1, true)] {
        let drop = drop_item(&mut app, None);
        let player = collector(&mut app, 1, copy(number));
        pick_up(&mut app, player, drop);
        assert_eq!(app.world().get_entity(drop).is_err(), taken);
        assert_eq!(carried(&app, player), usize::from(taken));
    }
}

#[test]
fn shared_loot_goes_only_to_members_in_the_same_copy() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = ground(&runtime);
    // Each stands at the same coordinates.
    let places = [copy(1), copy(2), field(), copy(1)];
    let members: Vec<_> = (1..).zip(places).map(|(uid, place)| collector(&mut app, uid, place)).collect();
    app.insert_resource(Parties::for_test(&members, 3));
    let party = app.world().resource::<Parties>().loot_party(members[0]);
    assert!(party.is_some());
    // The turn passes over everybody who is somewhere else.
    for expected in [[1, 0, 0, 0], [1, 0, 0, 1]] {
        let drop = drop_item(&mut app, party);
        pick_up(&mut app, members[0], drop);
        assert!(app.world().get_entity(drop).is_err());
        assert_eq!(members.iter().map(|&member| carried(&app, member)).collect::<Vec<_>>(), expected);
    }
    // A member in another copy cannot take it from there either.
    let drop = drop_item(&mut app, party);
    pick_up(&mut app, members[1], drop);
    assert!(app.world().get_entity(drop).is_ok());
}
