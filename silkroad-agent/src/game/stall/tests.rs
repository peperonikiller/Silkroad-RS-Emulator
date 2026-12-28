pub(in crate::game) mod database;
mod network;

use super::state::{Stall, PRICE_LIMIT, REOPEN_DELAY, VISITOR_LIMIT};
use super::{blocked_for_owner, settlement::Sale, world, Command, StallBanner, Stalls};
use crate::comp::{
    gold::GoldPouch, inventory::PlayerInventory, net::Client, player::Player, pos::Position, visibility::Visibility,
    EntityReference, GameEntity, Health,
};
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::exchange::{Exchanges, Participant};
use crate::input::PlayerInputEvent;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_data::common::{RefCommon, RefOrigin};
use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
use silkroad_definitions::{Region, TypeId};
use silkroad_game_base::{ChangeTracked, Heading, Inventory, Item, ItemTypeData, LocalPosition, MainInventorySlot};
use silkroad_protocol::stall::*;
use skrillax_packet::Packet;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

pub(crate) fn definition(code: &str, tradeable: bool) -> &'static RefItemData {
    Box::leak(Box::new(RefItemData {
        common: RefCommon {
            service: true,
            ref_id: 12,
            id: code.into(),
            type_id: TypeId(3, 3, 1, 1),
            country: RefOrigin::General,
            despawn_time: Duration::ZERO,
        },
        price: 100,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: RefItemRarity::General,
        can_drop: true,
        public_drop: false,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: tradeable,
        max_stack_size: 50,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [0; 4],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    }))
}

pub(crate) fn stack(reference: &'static RefItemData, amount: u16) -> Item {
    Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        type_data: ItemTypeData::Consumable { amount },
        variance: None,
    }
}

pub(in crate::game) fn slot(raw: u8) -> MainInventorySlot {
    MainInventorySlot::from_raw(raw).unwrap()
}

fn bag(slots: &[(u8, u16)]) -> Inventory {
    let potion = definition("ITEM_ETC_TEST", true);
    let mut bag = Inventory::new(20);
    for &(raw, amount) in slots {
        bag.set_item(slot(raw), stack(potion, amount)).unwrap();
    }
    bag.changes();
    bag
}

fn town(x: f32) -> Position {
    Position::new(
        LocalPosition(Region::from(25000), cgmath::Vector3::new(x, 0., 900.)).to_global(),
        Heading(0.),
    )
}

fn stall() -> Stall {
    Stall::new(1, "a".into(), String::new(), town(900.))
}

#[test]
fn web_stall_binds_inventory_and_can_detach_without_plus() {
    use super::web::{Catalog, Request, Line, Close, Detached};
    for offline in [false, true] {
        let mut f=Fixture::new();
        let (owner,_peer)=f.join(12,&[(17,9)],0);
        let mut catalog=Catalog::default();
        let rows=catalog.rows(f.app.world().get::<PlayerInventory>(owner).unwrap());
        let token=rows[0]["token"].as_str().unwrap().to_owned();
        let request=|token| Request{ title:"Elixirs".into(), offline, goods:vec![Line{slot:17,amount:5,price:70,token}] };
        assert!(catalog.order(request("invalid".into())).is_none());
        let order=catalog.order(request(token)).unwrap();
        assert!(order.draft(&bag(&[(17,8)]),Duration::ZERO,town(900.)).is_err());
        f.app.world_mut().entity_mut(owner).insert(order);
        f.app.update();
        assert!(f.busy(owner));
        assert_eq!(f.app.world().get::<Detached>(owner).is_some(),offline);
        assert_eq!(f.app.world().get::<Client>(owner).unwrap().is_disconnected(),offline);
        let view=f.app.world().resource::<Stalls>().web_status(owner).unwrap();
        assert_eq!(view["listings"][0]["price"],70);
        assert_eq!(view["open"],true);
        f.app.world_mut().entity_mut(owner).insert(Close);
        f.app.update();
        assert!(!f.busy(owner));
        assert_eq!(f.amount(owner,17),Some(9));
    }
}

#[test]
fn goods_and_prices_are_checked_against_the_bag() {
    let mut goods = bag(&[(17, 18)]);
    goods.set_item(slot(18), stack(definition("ITEM_ETC_TEST", false), 1)).unwrap();
    let mut stall = stall();
    for (place, from, amount, price, code) in [
        (0, 17, 5, 0, error::INVALID_PRICE),
        (0, 17, 5, PRICE_LIMIT + 1, error::INVALID_PRICE),
        (0, 17, 0, 5, error::NOTHING_TO_SELL),
        (0, 17, 19, 5, error::NOTHING_TO_SELL),
        (0, 19, 1, 5, error::NOTHING_TO_SELL),
        (0, 255, 1, 5, error::NOTHING_TO_SELL),
        (0, 0, 1, 5, error::ITEM_LOCKED),
        (0, 18, 1, 5, error::ITEM_LOCKED),
        (10, 17, 1, 5, error::NOTHING_TO_SELL),
        (255, 17, 1, 5, error::NOTHING_TO_SELL),
    ] {
        assert_eq!(stall.add(&goods, place, from, amount, price), Err(code), "{place} {from} {amount} {price}");
    }
    assert_eq!(stall.add(&goods, 9, 17, 5, 70), Ok(()));
    assert_eq!(stall.add(&goods, 8, 17, 1, 70), Err(error::ITEM_LOCKED), "one bag slot cannot be sold twice");
    assert_eq!(stall.change(&goods, 9, 6, 80), Ok(()));
    assert_eq!(stall.change(&goods, 9, 19, 80), Err(error::NOTHING_TO_SELL));
    let list = stall.goods();
    assert_eq!((list.0.len(), list.0[0].slot, list.0[0].bag_slot, list.0[0].amount, list.0[0].price), (1, 9, 17, 6, 80));
    assert_eq!(list.0[0].content.expendable_data.as_ref().unwrap().stack_size, 6);
    assert_eq!(stall.remove(9), Ok(()));
    assert_eq!(stall.remove(9), Err(error::NOTHING_TO_SELL));
}

/// A pet scroll with the given number in the variance column.
pub(in crate::game) fn scroll(pet: Option<u64>) -> Item {
    let mut reference = definition("ITEM_ETC_TEST", true).clone();
    reference.common.type_id = TypeId(3, 2, 1, 2);
    Item { variance: pet, ..stack(Box::leak(Box::new(reference)), 1) }
}

#[test]
fn a_used_pet_scroll_is_never_offered_or_sold() {
    let mut bags = [bag(&[(18, 1)]), bag(&[])];
    bags[0].set_item(slot(17), scroll(Some(9))).unwrap();
    let mut stall = stall();
    assert_eq!(stall.add(&bags[0], 0, 17, 1, 70), Err(error::ITEM_LOCKED));
    // Even a good that somehow got into the window is not sold.
    stall.add(&bags[0], 0, 18, 1, 70).unwrap();
    stall.set_open(true, Duration::ZERO).unwrap();
    let mut good = stall.for_sale(0, REOPEN_DELAY).unwrap();
    good.item = scroll(Some(9));
    assert_eq!(Sale::prepare(sides(&bags, [0, 100]), &good).err(), Some(error::ITEM_LOCKED));
}

#[test]
fn trade_goods_belong_into_a_transport_only() {
    let mut goods = definition("ITEM_ETC_TRADE_TEST", true).clone();
    goods.common.type_id = TypeId(3, 3, 8, 1);
    let goods: &'static RefItemData = Box::leak(Box::new(goods));
    assert!(crate::game::companions::is_trade_goods(goods));
    let mut bag = bag(&[]);
    bag.set_item(slot(17), stack(goods, 1)).unwrap();
    // Trades and consignment read an offer with the same function.
    assert!(crate::game::exchange::OfferedItem::from_bag(&bag, 17).is_err());
    assert_eq!(stall().add(&bag, 0, 17, 1, 70), Err(error::ITEM_LOCKED));
}

#[test]
fn a_job_outfit_opens_no_stall_and_hides_the_name_of_a_buyer() {
    let mut test = Fixture::new();
    let (owner, peer) = test.join(1, &[(17, 1)], 0);
    crate::game::jobs::dress_for_test(test.app.world_mut(), owner, 2);
    test.send(owner, Command::Create(StallCreate { title: "a".into(), greeting: String::new() }));
    let refused = std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.into_packet::<StallCreateResponse>().ok())
        .any(|answer| matches!(answer, StallCreateResponse::Failure { code: error::JOB_OUTFIT }));
    assert!(refused && test.app.world().get::<StallBanner>(owner).is_none());
    use bevy::ecs::system::RunSystemOnce;
    let shown = move |live: world::Live| live.shown_name(owner);
    assert_eq!(test.app.world_mut().run_system_once(shown).unwrap().as_deref(), Some("Al"));
    test.app.world_mut().entity_mut(owner).remove::<crate::game::jobs::Career>();
    assert_eq!(test.app.world_mut().run_system_once(shown).unwrap().as_deref(), Some("P1"));
}

#[test]
fn nothing_changes_under_a_buyer() {
    let goods = bag(&[(17, 18)]);
    let mut stall = stall();
    let now = Duration::from_secs(10);
    assert_eq!(stall.set_open(true, now), Err(error::NOTHING_TO_SELL));
    stall.add(&goods, 0, 17, 5, 70).unwrap();
    assert!(matches!(stall.for_sale(0, now), Err(error::INVALID_HOST_STATE)));
    stall.set_open(true, now).unwrap();
    assert!(matches!(stall.for_sale(0, now), Err(error::INVALID_HOST_STATE)), "the buyer has not seen it yet");
    let later = now + REOPEN_DELAY;
    assert!(stall.for_sale(0, later).is_ok());
    assert_eq!(stall.change(&goods, 0, 5, 71), Err(error::BUSY));
    assert_eq!(stall.remove(0), Err(error::BUSY));
    // Opening again without an edit does not delay anybody.
    stall.set_open(false, later).unwrap();
    stall.set_open(true, later).unwrap();
    assert!(stall.for_sale(0, later).is_ok());
    stall.selling_to = Some(Entity::PLACEHOLDER);
    assert_eq!(stall.set_open(false, later), Err(error::BUSY));
    assert!(matches!(stall.for_sale(0, later), Err(error::BUSY)));
}

fn sides<'a>(bags: &'a [Inventory; 2], gold: [u64; 2]) -> [Participant<'a>; 2] {
    let mut world = World::new();
    std::array::from_fn(|i| Participant {
        entity: world.spawn_empty().id(),
        account: [1, 2][i],
        character: [11, 22][i],
        gold: gold[i],
        inventory: &bags[i],
    })
}

#[test]
fn a_sale_moves_only_what_was_offered() {
    let mut bags = [bag(&[(17, 18), (18, 2)]), bag(&[(17, 1)])];
    let mut stall = stall();
    stall.add(&bags[0], 0, 17, 5, 70).unwrap();
    stall.set_open(true, Duration::ZERO).unwrap();
    let good = stall.for_sale(0, REOPEN_DELAY).unwrap();
    let code = |gold| Sale::prepare(sides(&bags, gold), &good).err();
    assert_eq!(code([0, 69]), Some(error::NOT_ENOUGH_GOLD));
    assert_eq!(code([i64::MAX as u64, 70]), Some(error::INVALID_PRICE));
    let sale = Sale::prepare(sides(&bags, [30, 100]), &good).unwrap();
    assert_eq!(sale.target(), slot(18), "first free slot, no merging");
    let [seller, buyer] = sale.outcome();
    assert_eq!((seller.gold, buyer.gold), (100, 30));
    let amount = |bag: &Inventory, raw| bag.get_item_at(slot(raw)).map(Item::stack_size);
    assert_eq!((amount(&seller.inventory, 17), amount(&seller.inventory, 18)), (Some(13), Some(2)));
    assert_eq!((amount(&buyer.inventory, 17), amount(&buyer.inventory, 18)), (Some(1), Some(5)));
    // The live bags stay as they were until the commit.
    assert_eq!((amount(&bags[0], 17), amount(&bags[1], 18)), (Some(18), None));

    bags[1] = bag(&[(17, 1), (18, 1), (19, 1)]);
    assert_eq!(Sale::prepare(sides(&bags, [30, 100]), &good).err(), Some(error::INVENTORY_FULL));
    bags = [bag(&[(17, 17)]), bag(&[])];
    assert_eq!(Sale::prepare(sides(&bags, [30, 100]), &good).err(), Some(error::ITEM_LOCKED));
}

struct Fixture {
    app: App,
    // Dropped last, because tasks may still run.
    _runtime: Arc<Runtime>,
}

impl Fixture {
    /// The pool points at a closed port, so every real transaction fails
    /// before it starts.
    fn new() -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let _guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(100))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        let mut config = crate::config::GameConfig::default();
        config.systems.stall_network = true;
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource(config)
            .insert_resource::<DbPool>(pool.into())
            .init_resource::<Time<Real>>()
            .init_resource::<Stalls>()
            .init_resource::<world::Pending>()
            .init_resource::<Exchanges>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<Command>>()
            .add_systems(Update, (world::reconcile, world::serve).chain());
        #[cfg(feature = "riding-horses")]
        app.init_resource::<crate::game::mounts::Rides>();
        drop(_guard);
        Self { app, _runtime: runtime }
    }

    /// UID, account and character share the given ID.
    fn join(&mut self, id: u32, slots: &[(u8, u16)], gold: u64) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("P{id}"));
        player.user.id = id as i32;
        player.character.id = id;
        player.character.state = silkroad_game_base::SpawningState::Finished;
        let mut inventory = PlayerInventory::for_test(20);
        inventory.apply_quest_inventory(bag(slots));
        let entity = self
            .app
            .world_mut()
            .spawn((
                Client(connection),
                player,
                GameEntity { unique_id: id, ref_id: 1907 },
                Health::new(100),
                town(900.),
                Visibility::with_radius(500.),
                GoldPouch::new(gold),
                inventory,
            ))
            .id();
        let mut all = self.app.world_mut().query::<(Entity, &GameEntity, &mut Visibility)>();
        let known: Vec<_> =
            all.iter(self.app.world()).map(|(entity, object, _)| EntityReference(entity, *object)).collect();
        for (me, _, mut visibility) in all.iter_mut(self.app.world_mut()) {
            visibility.entities_in_radius = known.iter().copied().filter(|other| other.0 != me).collect();
        }
        (entity, peer)
    }

    fn send(&mut self, player: Entity, command: Command) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, command));
        self.app.update();
    }

    /// Opens a stall with five of the potions in slot 17 for 70 gold.
    fn open(&mut self, owner: Entity) {
        self.send(owner, Command::Create(StallCreate { title: "Potions".into(), greeting: "Hi".into() }));
        self.send(owner, Command::Update(StallUpdate::Add { slot: 0, bag_slot: 17, amount: 5, price: 70, category: 0 }));
        self.send(owner, Command::Update(StallUpdate::Open { open: 1 }));
        self.wait();
    }

    fn wait(&mut self) {
        let later = Instant::now() + REOPEN_DELAY;
        self.app.world_mut().resource_mut::<Time<Real>>().update_with_instant(later);
        self.app.world_mut().resource_mut::<Time<Real>>().update_with_instant(later + REOPEN_DELAY);
    }

    fn busy(&self, player: Entity) -> bool {
        self.app.world().get::<PlayerInventory>(player).unwrap().busy()
    }

    fn gold(&self, player: Entity) -> u64 {
        self.app.world().get::<GoldPouch>(player).unwrap().amount()
    }

    fn amount(&self, player: Entity, raw: u8) -> Option<u16> {
        self.app.world().get::<PlayerInventory>(player)?.get_item_at(slot(raw)).map(Item::stack_size)
    }

    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.app.world().resource::<world::Pending>().is_empty() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            self.app.update();
        }
    }
}

fn opcodes(peer: &DetachedPeer) -> Vec<u16> {
    std::iter::from_fn(|| peer.sent()).map(|packet| packet.opcode()).collect()
}

fn received<T: 'static>(peer: &DetachedPeer) -> Vec<T> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet::<T>().ok()).collect()
}

fn code_of<T: 'static>(peer: &DetachedPeer, code: impl Fn(&T) -> Option<u16>) -> Option<u16> {
    received::<T>(peer).iter().find_map(code)
}

#[test]
fn a_stall_is_announced_locks_the_bag_and_releases_it_on_close() {
    let mut test = Fixture::new();
    let (owner, owner_peer) = test.join(1, &[(17, 18)], 10);
    let (_, watcher) = test.join(2, &[], 0);
    test.send(owner, Command::Create(StallCreate { title: "Potions".into(), greeting: String::new() }));
    assert_eq!(opcodes(&owner_peer), [StallCreateResponse::ID, StallCreated::ID]);
    assert_eq!(received::<StallCreated>(&watcher)[0].sign.title, "Potions");
    assert!(test.busy(owner));
    assert_eq!(test.app.world().get::<StallBanner>(owner).unwrap().0.title, "Potions");
    test.send(owner, Command::Update(StallUpdate::Title { text: "Herbs".into() }));
    assert_eq!(opcodes(&owner_peer), [StallUpdateResponse::ID, StallTitle::ID]);
    assert_eq!(received::<StallTitle>(&watcher)[0].title, "Herbs");
    assert_eq!(test.app.world().get::<StallBanner>(owner).unwrap().0.title, "Herbs");

    test.send(owner, Command::Close);
    assert_eq!(opcodes(&owner_peer), [StallCloseResponse::ID, StallClosed::ID]);
    assert_eq!(opcodes(&watcher), [StallClosed::ID]);
    assert!(!test.busy(owner));
    assert!(test.app.world().get::<StallBanner>(owner).is_none());
}

#[test]
fn a_stall_needs_a_free_player_in_town_and_a_clean_title() {
    let mut test = Fixture::new();
    let (owner, peer) = test.join(1, &[], 0);
    let refused = |test: &mut Fixture, title: &str| {
        test.send(owner, Command::Create(StallCreate { title: title.into(), greeting: String::new() }));
        assert!(!test.app.world().resource::<Stalls>().owners.contains_key(&owner));
        code_of(&peer, |reply| match reply {
            StallCreateResponse::Failure { code } => Some(*code),
            _ => None,
        })
    };
    assert_eq!(refused(&mut test, "  "), Some(error::NAME_NOT_ALLOWED));
    assert_eq!(refused(&mut test, &"a".repeat(65)), Some(error::NAME_NOT_ALLOWED));
    test.app.world_mut().get_mut::<PlayerInventory>(owner).unwrap().quest_pending = true;
    assert_eq!(refused(&mut test, "a"), Some(error::BUSY));
    test.app.world_mut().get_mut::<PlayerInventory>(owner).unwrap().quest_pending = false;
    let outside = Position::new(
        LocalPosition(Region::from(24000), cgmath::Vector3::new(1., 0., 1.)).to_global(),
        Heading(0.),
    );
    test.app.world_mut().entity_mut(owner).insert(outside);
    assert_eq!(refused(&mut test, "a"), Some(error::BUSY));
}

#[test]
fn visitors_see_the_goods_and_each_other() {
    let mut test = Fixture::new();
    let (owner, owner_peer) = test.join(1, &[(17, 18)], 10);
    test.send(owner, Command::Create(StallCreate { title: "a".into(), greeting: "Hi".into() }));
    let (first, first_peer) = test.join(2, &[], 0);
    test.send(first, Command::Enter(StallEnter { owner: 1 }));
    let refusal = |reply: &StallEnterResponse| match reply {
        StallEnterResponse::Failure { code } => Some(*code),
        _ => None,
    };
    assert_eq!(code_of(&first_peer, refusal), Some(error::INVALID_HOST_STATE));
    test.send(owner, Command::Update(StallUpdate::Add { slot: 0, bag_slot: 17, amount: 5, price: 70, category: 0 }));
    test.send(owner, Command::Update(StallUpdate::Open { open: 1 }));
    test.send(first, Command::Enter(StallEnter { owner: 1 }));
    assert!(matches!(&received::<StallEnterResponse>(&first_peer)[..],
        [StallEnterResponse::Success { owner: 1, goods, visitors, .. }] if goods.0.len() == 1 && visitors.is_empty()));
    opcodes(&owner_peer);
    let mut peers = Vec::new();
    for id in 3..=VISITOR_LIMIT as u32 + 2 {
        let (visitor, peer) = test.join(id, &[], 0);
        test.send(visitor, Command::Enter(StallEnter { owner: 1 }));
        peers.push((visitor, peer));
    }
    let (_, last) = peers.pop().unwrap();
    assert_eq!(code_of(&last, refusal), Some(error::MARKET_FULL));
    assert_eq!(received::<StallEvent>(&owner_peer).len(), VISITOR_LIMIT - 1);
    assert_eq!(received::<StallEvent>(&first_peer).len(), VISITOR_LIMIT - 1);
    let inside = test.app.world().resource::<Stalls>().others_inside(first).unwrap();
    assert_eq!(inside.len(), VISITOR_LIMIT);

    test.send(first, Command::Leave);
    assert_eq!(opcodes(&first_peer), [StallLeaveResponse::ID]);
    assert!(matches!(received::<StallEvent>(&owner_peer)[..], [StallEvent::Left { visitor: 2 }]));
    // Somebody who walks away is sent out.
    let (stray, stray_peer) = &peers[0];
    opcodes(stray_peer);
    test.app.world_mut().entity_mut(*stray).insert(town(1200.));
    test.app.update();
    assert_eq!(opcodes(stray_peer), [StallLeaveResponse::ID]);
}

#[test]
fn a_moved_dead_or_departed_owner_closes_the_stall() {
    for case in 0..3 {
        let mut test = Fixture::new();
        let (owner, _owner_peer) = test.join(1, &[(17, 18)], 10);
        test.open(owner);
        let (visitor, peer) = test.join(2, &[], 100);
        test.send(visitor, Command::Enter(StallEnter { owner: 1 }));
        opcodes(&peer);
        match case {
            0 => drop(test.app.world_mut().entity_mut(owner).insert(town(910.))),
            1 => test.app.world_mut().get_mut::<Health>(owner).unwrap().current_health = 0,
            _ => drop(test.app.world_mut().despawn(owner)),
        }
        test.app.update();
        assert!(opcodes(&peer).contains(&StallClosed::ID), "case {case}");
        assert!(test.app.world().resource::<Stalls>().owners.is_empty());
        assert!(test.app.world().resource::<Stalls>().visits.is_empty());
        assert!(case == 2 || !test.busy(owner));
        test.send(visitor, Command::Buy(StallBuy { slot: 0 }));
        assert_eq!(buy_error(&peer), Some(error::MARKET_CLOSED));
    }
}

fn buy_error(peer: &DetachedPeer) -> Option<u16> {
    code_of(peer, |reply| match reply {
        StallBuyResponse::Failure { code } => Some(*code),
        _ => None,
    })
}

#[test]
fn a_failed_transaction_changes_nothing_and_unlocks_the_buyer() {
    let mut test = Fixture::new();
    let (owner, _owner_peer) = test.join(1, &[(17, 18)], 10);
    test.open(owner);
    let (buyer, peer) = test.join(2, &[], 100);
    test.send(buyer, Command::Buy(StallBuy { slot: 0 }));
    assert_eq!(buy_error(&peer), Some(error::MARKET_CLOSED), "outside the stall");
    test.send(buyer, Command::Enter(StallEnter { owner: 1 }));
    test.send(buyer, Command::Buy(StallBuy { slot: 1 }));
    assert_eq!(buy_error(&peer), Some(error::NOTHING_TO_SELL));
    test.send(buyer, Command::Buy(StallBuy { slot: 0 }));
    assert!(test.busy(buyer) && test.busy(owner));
    // A second click and a close wait for the first purchase.
    test.send(buyer, Command::Buy(StallBuy { slot: 0 }));
    test.settle();
    assert_eq!(received::<StallBuyResponse>(&peer).len(), 2);
    assert!(!test.busy(buyer) && test.busy(owner));
    assert_eq!((test.gold(owner), test.gold(buyer)), (10, 100));
    assert_eq!((test.amount(owner, 17), test.amount(buyer, 17)), (Some(18), None));
}

/// Replaces only the database. The outcome comes from the real plan.
fn sell(test: &mut Fixture, owner: Entity, buyer: Entity, unknown: bool) {
    world::stage_sale(test.app.world_mut(), owner, buyer, false, unknown);
}

#[test]
fn a_stored_sale_reaches_both_sides_and_a_waiting_close_follows() {
    let mut test = Fixture::new();
    let (owner, owner_peer) = test.join(1, &[(17, 18)], 10);
    test.open(owner);
    let (buyer, peer) = test.join(2, &[], 100);
    test.send(buyer, Command::Enter(StallEnter { owner: 1 }));
    sell(&mut test, owner, buyer, false);
    opcodes(&owner_peer);
    opcodes(&peer);
    test.send(owner, Command::Close);
    test.settle();
    test.app.update();
    assert_eq!(opcodes(&peer), [StallBuyResponse::ID, StallEvent::ID, StallClosed::ID]);
    assert_eq!(opcodes(&owner_peer), [StallEvent::ID, StallCloseResponse::ID, StallClosed::ID]);
    assert_eq!((test.gold(owner), test.gold(buyer)), (80, 30));
    assert_eq!((test.amount(owner, 17), test.amount(buyer, 17)), (Some(13), Some(5)));
    assert!(!test.busy(owner) && !test.busy(buyer));
}

#[test]
fn an_unknown_commit_reloads_both_players() {
    let mut test = Fixture::new();
    let (owner, _owner_peer) = test.join(1, &[(17, 18)], 10);
    test.open(owner);
    let (buyer, _peer) = test.join(2, &[], 100);
    test.send(buyer, Command::Enter(StallEnter { owner: 1 }));
    sell(&mut test, owner, buyer, true);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !test.app.world().resource::<Stalls>().owners.is_empty() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
        test.app.update();
    }
    assert!(test.busy(owner) && test.busy(buyer), "locked until the reload");
    assert_eq!((test.gold(owner), test.gold(buyer)), (10, 100));
    assert!(!test.app.world().resource::<world::Pending>().is_empty());
    test.app.world_mut().despawn(owner);
    test.app.world_mut().despawn(buyer);
    test.app.update();
    assert!(test.app.world().resource::<world::Pending>().is_empty());
}

#[test]
fn an_owner_cannot_walk_fight_or_open_other_windows() {
    use silkroad_protocol::{chat::ChatMessage, combat::PerformAction, movement::PlayerMovementRequest};
    assert!(blocked_for_owner(PlayerMovementRequest::ID) && blocked_for_owner(PerformAction::ID));
    for allowed in [StallClose::ID, StallUpdate::ID, ChatMessage::ID] {
        assert!(!blocked_for_owner(allowed));
    }
}

/// Everybody nearby, and whoever arrives later, reads the item from the sign.
#[test]
fn a_decorated_stall_names_its_item_and_a_plain_one_names_none() {
    for (decoration, shown) in [(None, 0), (Some(0), 0), (Some(3847), 3847)] {
        let mut test = Fixture::new();
        let (owner, owner_peer) = test.join(1, &[(17, 18)], 10);
        let (_, watcher) = test.join(2, &[], 0);
        if let Some(item) = decoration {
            test.app.world_mut().entity_mut(owner).insert(super::Decoration(item));
        }
        test.send(owner, Command::Create(StallCreate { title: "Potions".into(), greeting: String::new() }));
        for peer in [&owner_peer, &watcher] {
            assert_eq!(received::<StallCreated>(peer)[0].sign.decoration, shown);
        }
        let banner = |test: &Fixture| test.app.world().get::<StallBanner>(owner).unwrap().0.decoration;
        assert_eq!(banner(&test), shown);
        test.send(owner, Command::Update(StallUpdate::Title { text: "Herbs".into() }));
        assert_eq!(banner(&test), shown, "a new title keeps the decoration");
    }
}
