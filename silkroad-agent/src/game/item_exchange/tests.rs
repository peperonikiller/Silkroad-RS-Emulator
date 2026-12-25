use super::catalog::{parse, Coupon};
use super::*;
use crate::ext::DbPool;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use silkroad_game_base::{ChangeTracked, GlobalPosition, Heading, SpawningState};
use skrillax_server::{Connection, DetachedPeer};
use std::collections::BTreeSet;

const DRAWN: u32 = 1;
const CHOSEN: u32 = 2;
const ELIXIR_A: u32 = 3;
const ELIXIR_B: u32 = 4;
const BOW: u32 = 5;
const WING: u32 = 6;
const PLAIN: u32 = 7;

fn def(id: u32, code: &str, type_id: TypeId, max: u16) -> RefItemData {
    let mut row = vec!["0".to_owned(); 160];
    let TypeId(a, b, c, d) = type_id;
    let kind = [a, b, c, d].map(u32::from);
    for (column, value) in
        [(0, 1), (1, id), (9, kind[0]), (10, kind[1]), (11, kind[2]), (12, kind[3]), (57, max.into()), (58, 2)]
    {
        row[column] = value.to_string();
    }
    row[2] = code.into();
    row.join("\t").parse().unwrap()
}

fn items() -> &'static DataMap<RefItemData> {
    static ITEMS: std::sync::OnceLock<DataMap<RefItemData>> = std::sync::OnceLock::new();
    let coupon = TypeId(3, 3, 3, 16);
    ITEMS.get_or_init(|| {
        DataMap::new(vec![
            def(DRAWN, "ITEM_COUPON_DRAWN", coupon, 50),
            def(CHOSEN, "ITEM_COUPON_CHOSEN", coupon, 50),
            def(ELIXIR_A, "ITEM_ELIXIR_A", TypeId(3, 3, 10, 9), 50),
            def(ELIXIR_B, "ITEM_ELIXIR_B", TypeId(3, 3, 10, 9), 50),
            def(BOW, "ITEM_BOW", TypeId(3, 1, 6, 6), 1),
            def(WING, "ITEM_WING", TypeId(3, 1, 13, 2), 1),
            def(PLAIN, "ITEM_PLAIN", TypeId(3, 3, 1, 1), 50),
        ])
    })
}

const COUPONS: &str = "1\t10\t1\t2\r\n1\t20\t2\t3\r\n";
const GIFTS: &str = "10\t3\t1\t0\t75.0\t0\txxx\txxx\r\n10\t4\t1\t0\t25.0\t0\txxx\txxx\r\n\
    20\t5\t1\t1\t100.0\t2\t[BIIV]<O:7>\txxx\r\n20\t6\t1\t1\t100.0\t0\txxx\txxx\r\n";

fn tables() -> Catalog {
    parse(COUPONS, GIFTS, items())
}

fn put(bag: &mut Inventory, raw: u8, id: u32, amount: u16) {
    let slot = bag.slot_from_raw(raw).unwrap();
    let reference = items().find_id(id).unwrap();
    let mut item = output(items(), reference.code()).unwrap();
    item.type_data = ItemTypeData::Consumable { amount };
    bag.set_item(slot, item).unwrap();
}

fn held(bag: &Inventory, raw: u8) -> Option<(u32, u16)> {
    bag.get_item_at(bag.slot_from_raw(raw).unwrap()).map(|item| (item.reference.common.ref_id, item.stack_size()))
}

/// Coupons for a draw in 17, one for a choice in 18, something else in 19.
fn stocked(size: usize) -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(size);
    put(&mut bag, 17, DRAWN, 2);
    put(&mut bag, 18, CHOSEN, 1);
    put(&mut bag, 19, PLAIN, 5);
    bag.changes();
    bag
}

fn ask(group: u32, slot: u8, wanted: Option<u32>) -> ItemExchangeRequest {
    ItemExchangeRequest { group, slot, wanted }
}

fn tried(bag: &PlayerInventory, request: ItemExchangeRequest) -> Result<(Draft, ItemExchangeReply), u16> {
    let mut draft = Draft::new(bag, GoldPouch::new(0));
    let reply = redeem(&mut draft, &tables(), &request, items(), &mut rand::rng()).map_err(code)?;
    Ok((draft, reply))
}

#[test]
fn a_group_with_one_unknown_row_is_left_out() {
    let catalog = tables();
    let bow = Gift { item: BOW, weight: 100.0, upgrade: 7 };
    let wing = Gift { item: WING, weight: 100.0, upgrade: 0 };
    assert_eq!(catalog[&CHOSEN], Coupon { group: 20, choice: true, gifts: vec![bow, wing] });
    assert!(!catalog[&DRAWN].choice);
    let bad = [
        ("kind 1 is unknown", "10\t3\t1\t0\t50.0\t1\txxx\txxx"),
        ("more than one", "10\t3\t2\t0\t50.0\t0\txxx\txxx"),
        ("never drawn", "10\t3\t1\t0\t0\t0\txxx\txxx"),
        ("no number", "10\t3\t1\t0\tNaN\t0\txxx\txxx"),
        ("no such item", "10\t99\t1\t0\t50.0\t0\txxx\txxx"),
        ("twice", "10\t4\t1\t0\t50.0\t0\txxx\txxx"),
        ("an elixir with a plus", "10\t3\t1\t0\t50.0\t2\t[BIIV]<O:7>\txxx"),
        ("too high", "10\t5\t1\t0\t50.0\t2\t[BIIV]<O:13>\txxx"),
        ("magic options", "10\t5\t1\t0\t50.0\t2\t[BIIV]<M:strv,1,9><O:0>\txxx"),
    ];
    for (why, row) in bad {
        let gifts = format!("10\t4\t1\t0\t50.0\t0\txxx\txxx\n{row}");
        assert!(parse(COUPONS, &gifts, items()).is_empty(), "{why}");
    }
    for (why, row) in [("not in use", "0\t10\t1\t2"), ("mode 1", "1\t10\t1\t1"), ("no coupon", "1\t10\t7\t2")] {
        assert!(parse(row, GIFTS, items()).is_empty(), "{why}");
    }
}

#[test]
fn checkout_tracks_the_gift_and_the_coupon_together() {
    use silkroad_game_base::InventoryChange;

    for (request, stack) in [(ask(20, 18, Some(BOW)), false), (ask(10, 17, None), false), (ask(10, 17, None), true)] {
        let mut bag = stocked(40);
        if stack {
            // Either draw must increase an existing stack.
            put(&mut bag, 20, ELIXIR_A, 3);
            put(&mut bag, 21, ELIXIR_B, 3);
        }
        let (mut draft, _) = tried(&bag, request).unwrap();
        let changes = draft.inventory.changes();
        assert_eq!(changes.len(), 2, "checkout needs both the reward and the debit");
        let mut gift = false;
        let mut debit = false;
        for change in changes {
            match change {
                InventoryChange::AddItem { slot, item } => {
                    let id = item.reference.common.ref_id;
                    if request.wanted.is_some() {
                        assert_eq!(id, BOW);
                        assert!(matches!(item.type_data, ItemTypeData::Equipment { upgrade_level: 7, .. }));
                    } else {
                        assert!(matches!(id, ELIXIR_A | ELIXIR_B));
                    }
                    let count = if stack { 4 } else { 1 };
                    assert_eq!(item.stack_size(), count);
                    assert_eq!(held(&draft.inventory, slot.as_raw()), Some((id, count)));
                    gift = true;
                },
                InventoryChange::RemoveItem { slot } if request.wanted.is_some() => debit = slot.as_raw() == 18,
                InventoryChange::ChangeTypeData { slot, new_item: ItemTypeData::Consumable { amount: 1 }, .. }
                    if request.wanted.is_none() => debit = slot.as_raw() == 17,
                _ => panic!("unexpected coupon change"),
            }
        }
        assert!(gift && debit);
    }
}

#[test]
fn a_choice_brings_the_named_item_and_uses_one_coupon() {
    let bag = stocked(40);
    let (draft, reply) = tried(&bag, ask(20, 18, Some(BOW))).unwrap();
    assert_eq!(reply, ItemExchangeReply::Success { slot: 18, remaining: 0 });
    // The client empties slot 18 last, so the bow must not be there.
    assert_eq!((held(&draft.inventory, 18), held(&draft.inventory, 20)), (None, Some((BOW, 1))));
    let bow = draft.inventory.get_item_at(draft.inventory.slot_from_raw(20).unwrap()).unwrap();
    assert!(matches!(bow.type_data, ItemTypeData::Equipment { upgrade_level: 7, .. }));
    assert_eq!((bow.variance, draft.debits.len(), draft.gold.amount()), (Some(0), 1, 0));
    assert_eq!(held(&bag, 18), Some((CHOSEN, 1)), "the live bag waits for the commit");
}

#[test]
fn a_draw_follows_the_weights_and_fills_a_stack() {
    let mut bag = stocked(40);
    put(&mut bag, 20, ELIXIR_A, 3);
    let mut first = 0;
    for _ in 0..4_000 {
        let (draft, reply) = tried(&bag, ask(10, 17, None)).unwrap();
        assert_eq!(reply, ItemExchangeReply::Success { slot: 17, remaining: 1 });
        match (held(&draft.inventory, 20), held(&draft.inventory, 21)) {
            (Some((ELIXIR_A, 4)), None) => first += 1,
            (Some((ELIXIR_A, 3)), Some((ELIXIR_B, 1))) => {},
            other => panic!("{other:?}"),
        }
    }
    assert!((2_800..3_200).contains(&first), "{first} of 4000 at 75 percent");
}

#[test]
fn wrong_requests_cost_nothing() {
    let bag = stocked(40);
    let refused = [
        ("the group of another coupon", ask(20, 17, None)),
        ("no choice here", ask(10, 17, Some(ELIXIR_A))),
        ("no item named", ask(20, 18, None)),
        ("an item of another group", ask(20, 18, Some(ELIXIR_A))),
        ("not a coupon", ask(20, 19, Some(BOW))),
        ("empty", ask(10, 30, None)),
        ("worn", ask(10, 6, None)),
        ("no such slot", ask(10, 255, None)),
    ];
    for (why, request) in refused {
        assert_eq!(tried(&bag, request).err(), Some(0x183e), "{why}");
    }
}

#[test]
fn a_full_bag_stops_before_the_draw() {
    // Bag slots 17 to 20 only. The last coupon makes no room for its gift.
    let mut bag = PlayerInventory::for_test(21);
    for (raw, id, amount) in [(17, DRAWN, 2), (18, CHOSEN, 1), (19, PLAIN, 5), (20, ELIXIR_A, 3)] {
        put(&mut bag, raw, id, amount);
    }
    assert!(bag.empty_slot().is_none());
    assert_eq!(tried(&bag, ask(20, 18, Some(WING))).err(), Some(0x1807));
    for _ in 0..50 {
        assert_eq!(tried(&bag, ask(10, 17, None)).err(), Some(0x1807), "elixir B would not fit");
    }
}

fn place(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 1000.0)), Heading::from(0u16))
}

fn app(npc_at: f32, bit: u8) -> (App, Entity, DetachedPeer) {
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let pool = {
        let _inside = runtime.enter();
        sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1))
    };
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<checkout::Pending>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .insert_resource(TaskCreator::from(runtime))
        .insert_resource(DbPool::from(pool))
        .insert_resource(Coupons(Box::leak(Box::new(tables())), items()))
        .add_message::<PlayerInputEvent<ItemExchangeRequest>>()
        .add_systems(Update, exchange);
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("collector");
    player.character.state = SpawningState::Finished;
    let npc = NPC { raw_heading: 0, menu: crate::comp::npc::NpcMenu::Special, option_mask: 1 << bit, travel: None };
    app.world_mut().spawn((npc, place(npc_at)));
    let parts = (Client(connection), player, stocked(40), GoldPouch::new(0), Health::new(100), place(1000.0));
    let entity = app.world_mut().spawn(parts).id();
    (app, entity, peer)
}

fn refused(app: &mut App, player: Entity, peer: &DetachedPeer) -> Option<u16> {
    app.world_mut().write_message(PlayerInputEvent::new(player, ask(20, 18, Some(BOW))));
    app.update();
    let mut replies = std::iter::from_fn(|| peer.sent()).filter_map(|p| p.as_packet::<ItemExchangeReply>().map(|r| *r));
    let first = replies.next();
    assert!(replies.next().is_none(), "one reply at most");
    match first {
        Some(ItemExchangeReply::Failure { error }) => Some(error),
        Some(reply) => panic!("{reply:?} before the commit"),
        None => None,
    }
}

#[test]
fn the_exchange_needs_the_npc_and_a_free_player() {
    let bit = NPC_MENU_BIT_ITEM_EXCHANGE;
    let (mut world, player, peer) = app(1900.0, bit);
    assert_eq!(refused(&mut world, player, &peer), Some(0x183e), "too far away");
    let (mut world, player, peer) = app(1010.0, bit + 1);
    assert_eq!(refused(&mut world, player, &peer), Some(0x183e), "an NPC without this service");
    let (mut world, player, peer) = app(1010.0, bit);
    world.world_mut().entity_mut(player).insert(Health::new(0));
    assert_eq!(refused(&mut world, player, &peer), Some(0x183e), "dead");
    let (mut world, player, peer) = app(1010.0, bit);
    world.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = true;
    assert_eq!(refused(&mut world, player, &peer), Some(0x181e), "the bag is part of a trade");
}

#[test]
fn a_second_request_waits_for_the_commit_of_the_first() {
    let (mut world, player, peer) = app(1010.0, NPC_MENU_BIT_ITEM_EXCHANGE);
    assert_eq!(refused(&mut world, player, &peer), None, "no reply before the commit");
    let bag = world.world().get::<PlayerInventory>(player).unwrap();
    assert!(bag.busy());
    assert_eq!((held(bag, 18), held(bag, 20)), (Some((CHOSEN, 1)), None));
    assert_eq!(refused(&mut world, player, &peer), Some(0x181e));
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn coupons_of_the_client_data() {
    let path = std::env::var("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, crate::world::BLOWFISH_KEY).unwrap();
    let read = |name| crate::game::alchemy::stones::catalog::table(&media, name).unwrap();
    let items = crate::world::packed_test_items();
    let catalog = parse(&read("refgift_exchangecoupon.txt"), &read("refgift_exchangeitem.txt"), items);
    let groups: BTreeSet<u32> = catalog.values().map(|coupon| coupon.group).collect();
    println!("{} coupons, groups {groups:?}", catalog.len());
    // Kind 1 and magic options stay out.
    for group in [19, 20, 21, 22, 25, 26, 27, 28, 39, 40] {
        assert!(!groups.contains(&group), "{group}");
    }
    for group in [1, 9, 23, 24, 37] {
        assert!(groups.contains(&group), "{group}");
    }
    for coupon in catalog.values().filter(|coupon| !coupon.choice) {
        let sum: f64 = coupon.gifts.iter().map(|gift| gift.weight).sum();
        assert!((sum - 100.0).abs() < 1.0, "group {} sums to {sum}", coupon.group);
    }
    let weapons = catalog.values().find(|coupon| coupon.group == 37).unwrap();
    assert!(weapons.choice && weapons.gifts.iter().all(|gift| gift.upgrade == 7));
}
