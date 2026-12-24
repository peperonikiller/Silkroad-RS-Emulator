use super::*;
use crate::chat::fixture::{join, received};
use crate::comp::inventory::PlayerInventory;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::exchange::OfferedItem;
use crate::game::inventory::check_public_drop;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use silkroad_data::itemdata::RefItemData;
use silkroad_game_base::ChangeTracked;
use skrillax_server::DetachedPeer;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::sync::Arc;
use tokio::runtime::Runtime;

const LOCK: u8 = 17;
const KEY: u8 = 18;
const SWORD: u8 = 20;
const LOCKED: u8 = 21;
const POTION: u8 = 22;

fn reference(id: u32, kind: [u8; 4], param: u8) -> &'static RefItemData {
    let mut row = vec!["0".to_owned(); 160];
    for (column, value) in [(0, 1), (1, id), (57, 50), (58, 2), (118, param.into())] {
        row[column] = value.to_string();
    }
    for (column, value) in (9..13).zip(kind) {
        row[column] = value.to_string();
    }
    row[2] = format!("ITEM_CH_{id}");
    let mut item: RefItemData = row.join("\t").parse().unwrap();
    (item.public_drop, item.can_store, item.standard_exchange_flags) = (true, true, true);
    item.max_stack_size = if kind[1] == 3 { 50 } else { 1 };
    Box::leak(Box::new(item))
}

fn stack(id: u32, kind: [u8; 4], param: u8, amount: u16) -> Item {
    let type_data = ItemTypeData::Consumable { amount };
    Item {
        reference: reference(id, kind, param),
        type_data,
        variance: None,
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        locked: false,
    }
}

fn sword(locked: bool) -> Item {
    let type_data = ItemTypeData::Equipment { upgrade_level: 3, durability: None };
    Item { type_data, locked, variance: Some(5), ..stack(100, [3, 1, 6, 2], 0, 1) }
}

fn bag() -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(40);
    for (raw, item) in [
        (LOCK, stack(38258, [3, 3, 13, 24], 1, 2)),
        (KEY, stack(38259, [3, 3, 13, 24], 0, 1)),
        (6, sword(false)),
        (SWORD, sword(false)),
        (LOCKED, sword(true)),
        (POTION, stack(4, [3, 3, 1, 1], 0, 9)),
    ] {
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.set_item(slot, item).unwrap();
    }
    bag
}

fn at(bag: &Inventory, raw: u8) -> Option<Item> {
    bag.get_item_at(bag.slot_from_raw(raw).unwrap()).copied()
}

#[test]
fn a_tool_turns_the_lock_and_is_used_up() {
    let bag = bag();
    let ask = |tool, target| plan(&bag, GoldPouch::new(0), tool, target);
    let (draft, reply) = ask(LOCK, SWORD).ok().unwrap();
    assert_eq!(reply, Reply { tool: LOCK, remaining: 1, target: SWORD });
    let item = at(&draft.inventory, SWORD).unwrap();
    assert!(item.locked && item.upgrade_level() == 3 && item.variance == Some(5));
    assert_eq!(draft.debits.len(), 1);
    let (draft, reply) = ask(KEY, LOCKED).ok().unwrap();
    assert_eq!(reply, Reply { tool: KEY, remaining: 0, target: LOCKED });
    assert!(!at(&draft.inventory, LOCKED).unwrap().locked && at(&draft.inventory, KEY).is_none());
}

#[test]
fn a_tool_refuses_what_it_cannot_turn() {
    let bag = bag();
    let ask = |tool, target| plan(&bag, GoldPouch::new(0), tool, target).err();
    for target in [LOCKED, POTION, LOCK, 6, 30, 40, 255] {
        assert_eq!(ask(LOCK, target), Some(codes::CANNOT_BE_LOCKED), "{target}");
    }
    assert_eq!(ask(KEY, SWORD), Some(codes::NOT_LOCKED));
    for tool in [SWORD, POTION, 6, 30, 255] {
        assert_eq!(ask(tool, SWORD), Some(codes::BUSY), "{tool}");
    }
}

#[test]
fn a_locked_item_cannot_leave_the_bag_but_moves_inside_it() {
    let mut bag = bag();
    let slot = bag.slot_from_raw(LOCKED).unwrap();
    let locked = at(&bag, LOCKED).unwrap();
    assert!(matches!(check(&locked), Err(InventoryOperationError::ItemLocked)));
    assert!(matches!(check_public_drop(&locked), Err(InventoryOperationError::ItemLocked)));
    assert!(check_public_drop(&sword(false)).is_ok());
    // Exchange, stall and consignment all start here.
    assert!(OfferedItem::from_bag(&bag, LOCKED).is_err());
    assert!(OfferedItem::from_bag(&bag, SWORD).is_ok());
    // The second guard, for a path that forgets the rule.
    assert!(bag.take_from_slot(slot, 1).is_err());
    assert!(bag.remove_from_slot(slot).is_none());
    assert_eq!(bag.remove_item(Item { variance: Some(77), ..locked }).unwrap(), 0);
    assert!(bag.changes().is_empty());
    let [empty, taken] = [30, SWORD].map(|raw| bag.slot_from_raw(raw).unwrap());
    bag.move_item(slot, empty, 1).unwrap();
    bag.move_item(empty, taken, 1).unwrap();
    assert!(at(&bag, SWORD).unwrap().locked && !at(&bag, 30).unwrap().locked);
}

struct Fixture {
    app: App,
    player: Entity,
    peer: DetachedPeer,
    _runtime: Arc<Runtime>,
}

impl Fixture {
    /// The pool points at a closed port, so every real query fails.
    fn new(rule: Codes) -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let _guard = runtime.enter();
        let pool = PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(200))
            .connect_lazy_with(PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.insert_resource(GameConfig::default())
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(rule)
            .init_resource::<Time>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<checkout::Pending>()
            .add_message::<ClientDisconnectedEvent>()
            .add_systems(Update, checkout::finish);
        install(&mut app);
        let (player, peer) = join(&mut app, 1, "Owner");
        app.world_mut().entity_mut(player).insert((bag(), GoldPouch::new(0), Health::new(100)));
        drop(_guard);
        Self { app, player, peer, _runtime: runtime }
    }

    fn ask<T: Send + Sync + 'static>(&mut self, input: T) {
        self.app.world_mut().write_message(PlayerInputEvent::new(self.player, input));
        self.app.update();
    }

    fn turn(&mut self, tool: u8, target: u8, code: &str) -> Vec<LockReply> {
        self.ask(LockRequest { tool, target, code: code.into() });
        received(&self.peer)
    }

    fn start(&mut self, tool: u8) {
        self.ask(LockToolRequest { slot: tool });
        self.ask(LockCodeRequest);
        assert_eq!(received::<LockCodeReply>(&self.peer), [LockCodeReply::Success]);
    }

    fn busy(&self) -> bool {
        self.app.world().get::<PlayerInventory>(self.player).unwrap().busy()
    }
}

#[test]
fn without_a_decision_about_codes_the_window_opens_and_nothing_is_locked() {
    let mut game = Fixture::new(Codes::default());
    game.ask(LockToolRequest { slot: LOCK });
    assert_eq!(received::<LockToolReply>(&game.peer), [LockToolReply::Success { slot: LOCK }]);
    game.ask(LockCodeRequest);
    let refused = LockCodeReply::Failure { error: codes::CODE_NOT_SENT };
    assert_eq!(received::<LockCodeReply>(&game.peer), [refused]);
    assert_eq!(game.turn(LOCK, SWORD, ""), [LockReply::Failure { error: codes::TIME_OVER }]);
    assert!(!game.busy());
    game.ask(LockToolRequest { slot: SWORD });
    assert_eq!(received::<LockToolReply>(&game.peer), [LockToolReply::Failure { error: codes::BUSY }]);
}

#[test]
fn only_the_right_code_in_time_and_for_the_same_tool_turns_the_lock() {
    let mut game = Fixture::new(Codes::Fixed("77"));
    let time_over = [LockReply::Failure { error: codes::TIME_OVER }];
    assert_eq!(game.turn(LOCK, SWORD, "77"), time_over, "no window is open");
    game.ask(LockToolRequest { slot: LOCK });
    assert_eq!(game.turn(LOCK, SWORD, "77"), time_over, "no code was sent");
    game.start(LOCK);
    assert_eq!(game.turn(KEY, LOCKED, "77"), time_over, "another tool");
    game.start(LOCK);
    game.ask(LockCancel);
    assert_eq!(game.turn(LOCK, SWORD, "77"), time_over, "cancelled");
    game.start(LOCK);
    game.app.world_mut().resource_mut::<Time>().advance_by(TIME_LIMIT);
    assert_eq!(game.turn(LOCK, SWORD, "77"), time_over, "too late");
    game.start(LOCK);
    for _ in 1..WRONG_CODES {
        assert_eq!(game.turn(LOCK, SWORD, "78"), [LockReply::Failure { error: codes::WRONG_CODE }]);
    }
    assert_eq!(game.turn(LOCK, SWORD, "78"), time_over, "too many wrong codes");
    assert_eq!(game.turn(LOCK, SWORD, "77"), time_over);
    assert!(!game.busy());
}

#[test]
fn the_bag_waits_for_the_database_and_a_failure_changes_nothing() {
    let mut game = Fixture::new(Codes::Fixed("77"));
    game.start(LOCK);
    assert_eq!(game.turn(LOCK, SWORD, "77"), [], "there is no reply before the commit");
    assert!(game.busy());
    let started = std::time::Instant::now();
    while game.busy() {
        assert!(started.elapsed() < Duration::from_secs(20), "never settled");
        std::thread::sleep(Duration::from_millis(5));
        game.app.update();
    }
    assert_eq!(received::<LockReply>(&game.peer), [LockReply::Failure { error: codes::BUSY }]);
    let bag = game.app.world().get::<PlayerInventory>(game.player).unwrap();
    assert!(!at(bag, SWORD).unwrap().locked);
    assert_eq!(at(bag, LOCK).unwrap().stack_size(), 2);
}

#[test]
fn a_closed_switch_ignores_every_request() {
    let mut game = Fixture::new(Codes::Fixed("77"));
    game.app.world_mut().resource_mut::<GameConfig>().systems.item_lock = false;
    game.ask(LockToolRequest { slot: LOCK });
    game.ask(LockCodeRequest);
    game.ask(LockRequest { tool: LOCK, target: SWORD, code: "77".into() });
    assert!(game.peer.sent().is_none());
}
