use super::store::{change, own, pages, search, Change, Done, Failure, Filter, Listing, Party};
use super::world::{self, category_filter, offers, Kind, Pending};
use super::*;
use crate::comp::{gold::GoldPouch, inventory::PlayerInventory, net::Client, npc::NPC, npc::NpcMenu, player::Player};
use crate::comp::{exp::Leveled, pos::Position, GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, Navmesh};
use crate::game::exchange::{CommitError, Exchanges, Outcome, Participant};
use crate::game::stall::tests::database::{bags, gold, on_test_schema, stored_bag};
use crate::game::stall::tests::{definition, scroll, slot, stack};
use crate::persistence::{HeldForReload, ProgressionWrites, VitalWrites};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use silkroad_definitions::{Region, TypeId};
use silkroad_game_base::{ChangeTracked, Heading, Inventory, LocalPosition, SpawningState};
use silkroad_protocol::inventory::{ConsignmentList, ConsignmentResponse, ConsignmentResult};
use silkroad_protocol::world::{
    CharacterPointsUpdate, NpcTalkRequest, NpcTalkResponse, TargetEntity, TargetEntityResponse, TargetEntityResult, UnTargetEntity,
};
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

fn offer(bag_slot: u8, amount: u32, price: u64) -> ConsignmentOffer {
    ConsignmentOffer { bag_slot, amount, reference: 12, category: 1, price }
}

fn potions() -> Inventory {
    let mut bag = Inventory::new(20);
    bag.set_item(slot(17), stack(definition("ITEM_ETC_TEST", true), 18)).unwrap();
    bag.set_item(slot(18), stack(definition("ITEM_ETC_TEST", false), 1)).unwrap();
    bag.changes();
    bag
}

#[test]
fn offers_must_match_the_bag_and_use_the_servers_category() {
    catalog::load_for_test();
    let bag = potions();
    let code = |offers: Vec<ConsignmentOffer>| super::world::offers(&bag, &ConsignmentRegister { offers }).err();
    assert_eq!(code(vec![]), Some(error::NOT_FOR_SALE));
    for wrong in [offer(17, 17, 100), offer(18, 1, 100), offer(19, 1, 100), offer(6, 1, 100), offer(255, 1, 100)] {
        assert_eq!(code(vec![wrong]), Some(error::NOT_FOR_SALE), "{wrong:?}");
    }
    assert_eq!(code(vec![ConsignmentOffer { reference: 13, ..offer(17, 18, 100) }]), Some(error::NOT_FOR_SALE));
    assert_eq!(code(vec![offer(17, 18, 100); 2]), Some(error::NOT_FOR_SALE), "one slot twice");
    assert_eq!(code(vec![offer(17, 18, 100); 11]), Some(error::NOT_FOR_SALE));
    for price in [0, PRICE_LIMIT + 1, u64::MAX] {
        assert_eq!(code(vec![offer(17, 18, price)]), Some(error::PRICE_OUT_OF_RANGE));
    }
    let valid = offers(&bag, &ConsignmentRegister { offers: vec![offer(17, 18, 1000)] }).unwrap();
    assert_eq!((valid[0].category, valid[0].degree, valid[0].deposit, valid[0].fee), (42, 0, 10, 30));
}

#[test]
fn a_missing_category_table_does_not_stop_the_server() {
    let media = pk2_sync::sync::Pk2::create_new_in_memory("test").unwrap();
    assert!(catalog::read(&media).is_err());
    catalog::load(&media);
}

#[test]
fn a_used_pet_scroll_is_never_listed_or_sold() {
    catalog::load_for_test();
    let mut bag = Inventory::new(20);
    bag.set_item(slot(17), scroll(Some(9))).unwrap();
    let request = ConsignmentRegister { offers: vec![offer(17, 1, 100)] };
    assert_eq!(offers(&bag, &request).err(), Some(error::NOT_FOR_SALE));
    // The check on the stored item reads the same number.
    let stored = Listing { variance: Some(9), amount: 1, ..listing() };
    assert!(!store::sellable(&stored.item_as(scroll(None).reference).unwrap()));
    assert!(store::sellable(&stored.item_as(definition("ITEM_ETC_TEST", true)).unwrap()));
}

#[test]
fn a_stored_listing_keeps_every_property_of_equipment() {
    let mut reference = definition("ITEM_CH_TEST", true).clone();
    reference.common.type_id = TypeId(3, 1, 6, 2);
    let item = Listing {
        amount: 1,
        upgrade_level: 7,
        variance: Some(u64::MAX as i64),
        durability: Some(42),
        magic: vec![5, -6],
        advanced: 2,
        sockets: vec![1, -1, 3],
        ..listing()
    }
    .item_as(Box::leak(Box::new(reference)))
    .unwrap();
    assert_eq!((item.type_data.upgrade_level(), item.type_data.durability()), (Some(7), Some(42)));
    assert_eq!((item.variance, item.advanced, item.sockets), (Some(u64::MAX), 2, [1, -1, 3]));
    assert_eq!(item.magic_options(), [5, -6i64 as u64]);
}

#[test]
fn the_category_table_skips_disabled_and_broken_rows() {
    let map = catalog::parse("\u{feff}1\t33\t3\t3\t10\t1\r\n0\t9\t3\t1\t1\t1\r\n1\tx\t3\t1\t1\t1\r\n1\t2\t3\r\n");
    assert_eq!(map.len(), 1);
    assert_eq!(map[&TypeId(3, 3, 10, 1)], 33);
}

#[test]
fn searches_are_bounded() {
    let search = |category, degree| {
        category_filter(&ConsignmentSearch { mode: 1, page: 0, category, degree, text: String::new() })
    };
    assert_eq!(search(0, 0), Err(error::INVALID_SEARCH));
    assert_eq!(search(65, 0), Err(error::INVALID_SEARCH));
    assert_eq!(search(1, 18), Err(error::INVALID_SEARCH));
    assert_eq!(search(1, 21), Ok(None));
    assert_eq!(search(64, 17), Ok(Some(Filter::Category { category: 64, degree: 17 })));
    assert_eq!([-1, 0, 1, 10, 11, 1_000_000].map(pages), [0, 0, 1, 1, 2, 255]);
}

fn listing() -> Listing {
    Listing {
        id: 7,
        sold: false,
        ends_at: 100,
        price: 1000,
        deposit: 10,
        fee: 30,
        item_obj_id: 12,
        upgrade_level: 0,
        variance: None,
        amount: 18,
        durability: None,
        magic: vec![],
        advanced: 0,
        sockets: vec![-1; 3],
    }
}

#[test]
fn a_stored_listing_has_one_state_and_rejects_broken_items() {
    let mut row = listing();
    assert_eq!((row.state(99), row.state(100)), (state::SELLING, state::EXPIRED));
    row.sold = true;
    assert_eq!((row.state(99), row.state(100)), (state::SOLD, state::SOLD));
    assert_eq!(row.proceeds(), 980);
    let item = definition("ITEM_ETC_TEST", true);
    assert_eq!(row.item_as(item).unwrap().stack_size(), 18);
    row.sockets.pop();
    assert!(row.item_as(item).is_none());
    row = Listing { magic: vec![1; 12], ..listing() };
    assert!(row.item_as(item).is_none());
}

struct Fixture {
    app: App,
    player: Entity,
    peer: DetachedPeer,
    _runtime: Arc<Runtime>,
}

fn market(x: f32) -> Position {
    Position::new(LocalPosition(Region::from(25000), cgmath::Vector3::new(x, 0., 900.)).to_global(), Heading(0.))
}

impl Fixture {
    /// The pool points at a closed port, so every real query fails.
    fn new() -> Self {
        catalog::load_for_test();
        let runtime = Arc::new(Runtime::new().unwrap());
        let guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(100))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        drop(guard);
        let mut app = App::new();
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(ServerId(5))
            .init_resource::<Pending>()
            .init_resource::<Exchanges>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<Command>>()
            .add_message::<PlayerInputEvent<ConsignmentList>>()
            .add_systems(Update, (world::finish_reads, world::reconcile, world::serve).chain());
        app.world_mut().spawn((
            NPC { raw_heading: 0, menu: NpcMenu::Special, option_mask: 0, travel: None },
            GameEntity { unique_id: 900, ref_id: world::MARKET_NPC },
            market(900.),
        ));
        let (connection, peer) = Connection::detached();
        let mut inventory = PlayerInventory::for_test(20);
        inventory.apply_quest_inventory(potions());
        let player = app
            .world_mut()
            .spawn((
                Client(connection),
                Player::for_test("Seller"),
                Health::new(100),
                market(950.),
                GoldPouch::new(1000),
                inventory,
            ))
            .id();
        Self { app, player, peer, _runtime: runtime }
    }

    fn send(&mut self, command: Command) {
        self.app.world_mut().write_message(PlayerInputEvent::new(self.player, command));
        self.app.update();
    }

    fn register(&mut self) {
        self.send(Command::Register(ConsignmentRegister { offers: vec![offer(17, 18, 1000)] }));
    }

    fn bag(&self) -> &PlayerInventory {
        self.app.world().get::<PlayerInventory>(self.player).unwrap()
    }

    fn next<T: 'static>(&mut self) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            while let Some(packet) = self.peer.sent() {
                if let Ok(packet) = packet.into_packet::<T>() {
                    return packet;
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            self.app.update();
        }
    }

    /// A stored result in place of the database.
    fn stage(&mut self, kind: Kind, result: Result<(Outcome, Done), Failure>) {
        let world = self.app.world_mut();
        let mut writes = world.remove_resource::<ProgressionWrites>().unwrap();
        let mut vitals = world.remove_resource::<VitalWrites>().unwrap();
        let write = writes
            .enqueue_wallet(&mut vitals, world.resource::<TaskCreator>(), 1, 1, async { result })
            .unwrap();
        world.insert_resource(writes);
        world.insert_resource(vitals);
        world.get_mut::<PlayerInventory>(self.player).unwrap().market_held = true;
        world.resource_mut::<Pending>().writes.push((self.player, kind, write));
    }
}

#[test]
fn a_change_needs_the_market_npc_and_a_free_bag() {
    let mut test = Fixture::new();
    let refused = |test: &mut Fixture| {
        test.register();
        assert!(!test.bag().market_held);
        matches!(test.next(), ConsignmentRegisterResponse::Failure { code: error::NOT_FOR_SALE })
    };
    test.app.world_mut().entity_mut(test.player).insert(market(1900.));
    assert!(refused(&mut test));
    test.app.world_mut().entity_mut(test.player).insert(market(950.));
    test.app.world_mut().get_mut::<PlayerInventory>(test.player).unwrap().quest_pending = true;
    assert!(refused(&mut test));
    test.app.world_mut().get_mut::<PlayerInventory>(test.player).unwrap().quest_pending = false;
    test.app.world_mut().get_mut::<Health>(test.player).unwrap().current_health = 0;
    assert!(refused(&mut test));
    test.app.world_mut().get_mut::<Health>(test.player).unwrap().current_health = 100;
    crate::game::jobs::dress_for_test(test.app.world_mut(), test.player, 3);
    assert!(refused(&mut test), "a job outfit");
    assert!(test.app.world().resource::<Pending>().writes.is_empty());
    for listings in [vec![], vec![1, 1], (0..11).collect()] {
        test.send(Command::Settle(ConsignmentSettle { listings }));
        assert!(matches!(test.next(), ConsignmentSettleResponse::Failure { .. }));
    }
}

const JUEL: u32 = 900;
const SMITH: u32 = 901;

/// The market fixture together with NPC selection and NPC menus.
fn at_the_counter(on: bool) -> Fixture {
    use crate::game::target::{open_npc_shop, player_update_target};
    let mut test = Fixture::new();
    let mut config = GameConfig::default();
    config.systems.consignment = on;
    test.app
        .insert_resource(config)
        .init_resource::<Time<Real>>()
        .init_resource::<EntityLookup>()
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<PlayerInputEvent<TargetEntity>>()
        .add_message::<PlayerInputEvent<UnTargetEntity>>()
        .add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_systems(PreUpdate, advertise.run_if(enabled))
        .add_systems(Update, (player_update_target, open_npc_shop).chain());
    let world = test.app.world_mut();
    let old: Vec<_> = world.query_filtered::<Entity, With<NPC>>().iter(world).collect();
    old.into_iter().for_each(|npc| assert!(world.despawn(npc)));
    for (unique_id, ref_id) in [(JUEL, world::MARKET_NPC), (SMITH, 1000)] {
        let npc = NPC { raw_heading: 0, menu: NpcMenu::Standard, option_mask: 5, travel: None };
        let npc = world.spawn((npc, GameEntity { unique_id, ref_id }, market(900.))).id();
        world.resource_mut::<EntityLookup>().add_entity(unique_id, npc);
    }
    world.entity_mut(test.player).insert(Leveled::new(50, 50));
    test
}

impl Fixture {
    fn menu_of(&mut self, unique_id: u32) -> u64 {
        self.app.world_mut().write_message(PlayerInputEvent::new(self.player, TargetEntity { unique_id }));
        self.app.update();
        let TargetEntityResult::Success(target) = self.next::<TargetEntityResponse>().result else { panic!() };
        target.standard_npc_menu().unwrap().option_mask
    }

    fn opens_the_market(&mut self, unique_id: u32) -> bool {
        let request = NpcTalkRequest { unique_id, option: NPC_MENU_BIT_MARKET };
        self.app.world_mut().write_message(PlayerInputEvent::new(self.player, request));
        self.app.update();
        match self.next() {
            NpcTalkResponse::Success { option } => {
                assert_eq!(option, NPC_MENU_BIT_MARKET);
                true
            },
            NpcTalkResponse::Failure { .. } => false,
        }
    }
}

#[test]
fn only_the_market_npc_opens_the_market_and_the_open_menu_does_not_block_it() {
    let mut test = at_the_counter(true);
    assert_eq!(test.menu_of(SMITH), 5);
    assert!(!test.opens_the_market(SMITH));
    assert!(!test.opens_the_market(JUEL), "not the selected NPC");
    assert_eq!(test.menu_of(JUEL), 0x2_0000_0005);
    assert!(test.opens_the_market(JUEL));
    test.register();
    assert!(test.bag().market_held, "accepted with the NPC still selected");
    assert!(matches!(test.next(), ConsignmentRegisterResponse::Failure { .. }), "no database");
    test.app.world_mut().entity_mut(test.player).insert(market(1900.));
    assert!(!test.opens_the_market(JUEL), "too far away");
}

#[test]
fn a_switched_off_market_has_no_menu_entry() {
    let mut test = at_the_counter(false);
    assert_eq!(test.menu_of(JUEL), 5);
    assert!(!test.opens_the_market(JUEL));
}

#[test]
fn the_own_list_waits_for_the_end_of_the_loading_screen() {
    let mut test = Fixture::new();
    let state = |test: &mut Fixture, state| {
        test.app.world_mut().get_mut::<Player>(test.player).unwrap().character.state = state;
    };
    state(&mut test, SpawningState::Loading);
    test.app.world_mut().write_message(PlayerInputEvent::new(test.player, ConsignmentList));
    for _ in 0..3 {
        test.app.update();
        assert!(test.peer.sent().is_none());
    }
    state(&mut test, SpawningState::Finished);
    let rates: ConsignmentRates = test.next();
    assert_eq!((rates.deposit, rates.fee), ([1; 6], [3; 6]), "the rates that `offers` takes");
    let _: ConsignmentResponse = test.next();
    std::thread::sleep(Duration::from_millis(150));
    test.app.update();
    assert!(test.peer.sent().is_none(), "one answer");
}

#[test]
fn without_a_database_every_request_fails_and_nothing_moves() {
    let mut test = Fixture::new();
    test.register();
    assert!(test.bag().market_held, "locked while the transaction runs");
    // A second request during the first is refused at once.
    test.send(Command::Cancel(ConsignmentCancel::All));
    assert!(matches!(test.next(), ConsignmentCancelResponse::Failure { code: error::CANNOT_CANCEL }));
    assert!(matches!(test.next(), ConsignmentRegisterResponse::Failure { .. }));
    assert!(!test.bag().busy());
    assert_eq!(test.bag().get_item_at(slot(17)).unwrap().stack_size(), 18);
    assert_eq!(test.app.world().get::<GoldPouch>(test.player).unwrap().amount(), 1000);

    test.app.world_mut().write_message(PlayerInputEvent::new(test.player, ConsignmentList));
    let _: ConsignmentRates = test.next();
    let reply: ConsignmentResponse = test.next();
    assert!(matches!(reply.result, ConsignmentResult::Failure { .. }));
    test.send(Command::Search(ConsignmentSearch { mode: 1, page: 0, category: 1, degree: 0, text: String::new() }));
    assert!(matches!(test.next(), ConsignmentSearchResponse::Failure { code: error::INVALID_SEARCH }));
    // A page turn without a search has nothing to show.
    test.send(Command::SearchNames(ConsignmentNameSearch { mode: 2, page: 1, terms: None }));
    assert!(matches!(test.next(), ConsignmentNameSearchResponse::Success { page } if page.rows().is_empty()));
    test.send(Command::Close);
    assert_eq!(test.next::<ConsignmentCloseResponse>(), ConsignmentCloseResponse::Success);
}

#[test]
fn a_stored_change_replaces_bag_and_gold_and_tells_the_seller() {
    let mut test = Fixture::new();
    let (connection, seller) = Connection::detached();
    let mut player = Player::for_test("Other");
    player.character.id = 77;
    test.app.world_mut().spawn((Client(connection), player, PlayerInventory::for_test(20), GoldPouch::new(0)));
    let item = store::info(&stack(definition("ITEM_ETC_TEST", true), 3));
    let done = Done::Bought { listing: 7, bag_slot: 19, item, seller: 77, ends_at: 5 };
    test.stage(Kind::Buy, Ok((Outcome { gold: 400, inventory: Inventory::new(18) }, done)));
    assert!(matches!(test.next(), CharacterPointsUpdate::Gold { amount: 400, .. }), "ahead of the answer");
    assert!(matches!(test.next(), ConsignmentBuyResponse::Success { listing: 7, bag_slot: 19, .. }));
    assert!(!test.bag().busy());
    assert_eq!(test.bag().size(), 18);
    assert_eq!(test.app.world().get::<GoldPouch>(test.player).unwrap().amount(), 400);
    let notice = seller.sent().unwrap().into_packet::<ConsignmentNotices>().ok().unwrap();
    assert_eq!(notice.rows, [ConsignmentNotice { listing: 7, reference: 12, state: state::SOLD, ends_at: 5 }]);
}

#[test]
fn a_refusal_unlocks_and_an_unknown_commit_reloads() {
    let mut test = Fixture::new();
    test.stage(Kind::Buy, Err(Failure::Refused(error::NOT_ENOUGH_GOLD)));
    assert!(matches!(test.next(), ConsignmentBuyResponse::Failure { code: error::NOT_ENOUGH_GOLD }));
    assert!(!test.bag().busy());
    test.stage(Kind::Settle, Err(CommitError::Uncertain(sqlx::Error::PoolClosed).into()));
    let deadline = Instant::now() + Duration::from_secs(5);
    while test.app.world().get::<HeldForReload>(test.player).is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
        test.app.update();
    }
    assert!(test.bag().busy(), "locked until the reload");
    assert_eq!(test.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
}

fn party(character: i32, gold: u64, bag: &Inventory) -> Party {
    let account = 100 + character / 11;
    let entity = Entity::PLACEHOLDER;
    let snapshot = Participant { entity, account, character, gold, inventory: bag }.snapshot().unwrap();
    Party { snapshot, live: Outcome { gold, inventory: bag.preview() }, account, character, server: 5 }
}

fn refused(result: Result<(Outcome, Done), Failure>, code: u16) -> bool {
    matches!(result, Err(Failure::Refused(actual)) if actual == code)
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and a migrated disposable loopback SILKROAD_TEST_DATABASE_URL"]
fn listings_are_registered_sold_once_settled_and_returned() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841");
    crate::world::WorldData::load_data_from(&media.unwrap()).unwrap();
    on_test_schema("consignment", |pool| async move {
        let empty = Inventory::new(20);
        let register = |bag: &Inventory, amount| {
            let offers = vec![ConsignmentOffer { bag_slot: 17, amount, reference: 4, category: 0, price: 500 }];
            Change::Register { offers: offers_of(bag, offers), ends_at: 100 }
        };
        let bag = stored_bag(17);
        let (after, done) = change(&pool, party(11, 1000, &bag), register(&bag, 17), 1).await.unwrap();
        let Done::Registered(rows) = done else { panic!() };
        let listing = rows[0].listing;
        assert_eq!((after.gold, after.inventory.items().count()), (995, 0));
        assert_eq!(gold(&pool).await, [995, 1000, 1000]);
        assert!(bags(&pool).await.is_empty());
        let filter = Filter::Items(vec![4]);
        assert_eq!(search(&pool, 5, &filter, 0, 1).await.unwrap().rows().len(), 1);
        assert_eq!(search(&pool, 5, &filter, 0, 100).await.unwrap().rows().len(), 0, "expired");
        assert_eq!(search(&pool, 6, &filter, 0, 1).await.unwrap().rows().len(), 0, "another shard");

        let buy = |reference| Change::Buy { listing, reference };
        assert!(refused(change(&pool, party(11, 995, &empty), buy(4), 1).await, error::NO_LONGER_FOR_SALE));
        assert!(refused(change(&pool, party(22, 1000, &empty), buy(5), 1).await, error::NO_LONGER_FOR_SALE));
        assert!(refused(change(&pool, party(22, 1000, &empty), buy(4), 100).await, error::NO_LONGER_FOR_SALE));
        assert!(refused(change(&pool, party(11, 995, &empty), Change::Settle(vec![listing]), 1).await,
            error::ALREADY_SETTLED));

        let race = tokio::join!(
            change(&pool, party(22, 1000, &empty), buy(4), 1),
            change(&pool, party(33, 1000, &empty), buy(4), 1),
        );
        let wins = [race.0.is_ok(), race.1.is_ok()];
        assert_eq!(wins.iter().filter(|&&won| won).count(), 1);
        let winner = if wins[0] { 22 } else { 33 };
        let loser = if wins[0] { race.1 } else { race.0 };
        assert!(refused(loser, error::NO_LONGER_FOR_SALE));
        assert_eq!(bags(&pool).await, [(winner, 17, 17)]);
        assert_eq!(gold(&pool).await.iter().sum::<i64>(), 2495);

        assert_eq!(own(&pool, 5, 11, 1).await.unwrap().len(), 1);
        assert!(refused(change(&pool, party(11, 995, &empty), Change::Cancel(None), 1).await, error::CANNOT_CANCEL));
        let settled = change(&pool, party(11, 995, &empty), Change::Settle(vec![listing]), 1).await.unwrap();
        assert_eq!(settled.0.gold, 995 + 500 + 5 - 15);
        let again = change(&pool, party(11, 1485, &empty), Change::Settle(vec![listing]), 1).await;
        assert!(refused(again, error::ALREADY_SETTLED));

        // The winner lists the potions, lets them expire and takes them back.
        let bag = stored_bag(17);
        change(&pool, party(winner, 500, &bag), register(&bag, 17), 1).await.unwrap();
        let back = change(&pool, party(winner, 495, &empty), Change::Cancel(None), 200).await.unwrap();
        assert_eq!(back.0.gold, 495, "the deposit is not returned");
        assert_eq!(bags(&pool).await, [(winner, 17, 17)]);
    });
}

fn offers_of(bag: &Inventory, requested: Vec<ConsignmentOffer>) -> Vec<store::Offer> {
    offers(bag, &ConsignmentRegister { offers: requested }).unwrap()
}
