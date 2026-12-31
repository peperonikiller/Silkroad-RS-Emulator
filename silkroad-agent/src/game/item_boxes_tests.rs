use super::*;
use crate::ext::DbPool;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use silkroad_game_base::{ChangeTracked, Inventory, InventoryChange, ItemTypeData, SpawningState};
use skrillax_server::{Connection, DetachedPeer};

const RECIPES: u32 = 1;
const MOON: u32 = 2;
const BROKEN: u32 = 3;
const SCROLL_A: u32 = 4;
const SCROLL_B: u32 = 5;
const SWORD: u32 = 6;
const HAT: u32 = 7;
const POTION: u32 = 8;
const PET: u32 = 9;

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
    static ITEMS: OnceLock<DataMap<RefItemData>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        DataMap::new(vec![
            def(RECIPES, "BOX_RECIPES", TypeId(3, 3, 14, 11), 1),
            def(MOON, "BOX_MOON", TypeId(3, 3, 14, 12), 1),
            def(BROKEN, "BOX_BROKEN", TypeId(3, 3, 14, 5), 1),
            def(SCROLL_A, "SCROLL_A", TypeId(3, 3, 11, 11), 50),
            def(SCROLL_B, "SCROLL_B", TypeId(3, 3, 11, 11), 50),
            def(SWORD, "SWORD", TypeId(3, 1, 6, 2), 1),
            def(HAT, "HAT", TypeId(3, 1, 13, 1), 1),
            def(POTION, "POTION", TypeId(3, 3, 1, 1), 50),
            def(PET, "PET", TypeId(3, 2, 1, 1), 1),
        ])
    })
}

const TABLE: &str = "1\t1\t4\t3\r\n1\t1\t4\t3\r\n1\t1\t4\t3\r\n1\t1\t5\t3\r\n1\t1\t6\t0\r\n0\t1\t6\t3\r\n\
    1\t2\t7\t3\r\n1\t2\t8\t3\r\n1\t3\t6\t3\r\n1\t3\t9\t3\r\n1\t4\t6\t3\r\n1\t99\t6\t3";

fn config() -> BoxConfig {
    BoxConfig {
        open: ["BOX_RECIPES", "BOX_MOON", "BOX_BROKEN"].map(String::from).into(),
        moonlight_avatar_percent: Some(25.0),
    }
}

fn put(bag: &mut Inventory, raw: u8, id: u32, amount: u16) {
    let slot = bag.slot_from_raw(raw).unwrap();
    let mut item = crate::game::alchemy::processing::output(items(), items().find_id(id).unwrap().code()).unwrap();
    item.type_data = ItemTypeData::Consumable { amount };
    bag.set_item(slot, item).unwrap();
}

fn held(bag: &Inventory, raw: u8) -> Option<(u32, u16)> {
    bag.get_item_at(bag.slot_from_raw(raw).unwrap()).map(|item| (item.reference.common.ref_id, item.stack_size()))
}

fn stocked(size: usize) -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(size);
    for (raw, id, amount) in [(17, RECIPES, 1), (18, MOON, 1), (19, POTION, 5), (20, BROKEN, 1)] {
        put(&mut bag, raw, id, amount);
    }
    bag.changes();
    bag
}

fn ask(kind: u8, slot: u8) -> OpenBoxRequest {
    OpenBoxRequest { kind, slot, target: None }
}

fn tried(bag: &PlayerInventory, config: &BoxConfig, request: OpenBoxRequest) -> Result<(Draft, Reply), u16> {
    let mut draft = Draft::new(bag, GoldPouch::new(0));
    let reply = unpack(&mut draft, &parse(TABLE, items()), items(), config, &request, &mut rand::rng())?;
    Ok((draft, reply))
}

#[test]
fn supported_boxes_reload_as_consumables_without_changing_their_subtype() {
    use silkroad_definitions::type_id::ObjectType;

    for subtype in 0..=u8::MAX {
        let Some(expected) = kind_of(subtype) else { continue };
        let row = def(1, "BOX", TypeId(3, 3, 14, subtype), 1);
        assert_eq!(PlayerInventory::uses_equipment_data(&row), Some(false), "box subtype {subtype}");
        let stored = ObjectType::from_type_id(&row.common.type_id).unwrap();
        assert!(stored.type_id() == row.common.type_id);
        assert_eq!(kind(&row), Some(expected));
    }
    // Unrecognized rows still fail the inventory check.
    let unknown = def(1, "UNKNOWN", TypeId(3, 3, 14, 255), 1);
    assert_eq!(PlayerInventory::uses_equipment_data(&unknown), None);
}

#[test]
fn a_box_with_an_unusable_row_is_left_out() {
    let catalog = parse(TABLE, items());
    assert_eq!(catalog[&RECIPES], ["SCROLL_A", "SCROLL_A", "SCROLL_A", "SCROLL_B"], "only list 3 in use");
    assert_eq!(catalog[&MOON], ["HAT", "POTION"]);
    assert_eq!(catalog.len(), 2, "a pet cannot be placed, and a scroll is no box");
}

/// The bag is full. The box leaves its slot to the item.
#[test]
fn a_box_brings_one_row_and_is_gone() {
    let bag = stocked(21);
    let mut first = 0;
    for _ in 0..4_000 {
        let (mut draft, reply) = tried(&bag, &config(), ask(7, 17)).unwrap();
        assert_eq!(held(&draft.inventory, 17), Some((reply.item, 1)));
        assert_eq!(draft.debits.len(), 2, "the box disappears before the item appears");
        let changes = draft.inventory.changes();
        assert!(matches!(changes[0], InventoryChange::RemoveItem { .. }));
        assert!(matches!(changes[1], InventoryChange::AddItem { .. }) && changes.len() == 2);
        first += u32::from(reply.item == SCROLL_A);
    }
    assert!((2_800..3_200).contains(&first), "{first} of 4000 at three of four rows");
    assert_eq!(held(&bag, 17), Some((RECIPES, 1)), "the live bag waits for the commit");
}

#[test]
fn opening_a_recipe_box_never_spends_the_box_seventeen_slots_later() {
    let mut bag = stocked(40);
    put(&mut bag, 18, RECIPES, 1);
    put(&mut bag, 35, RECIPES, 1);
    let (draft, reply) = tried(&bag, &config(), ask(7, 18)).unwrap();
    assert_eq!(held(&draft.inventory, 18), Some((reply.item, 1)));
    assert_eq!(held(&draft.inventory, 35), Some((RECIPES, 1)));
    assert_eq!(held(&bag, 18), Some((RECIPES, 1)));

    let (draft, reply) = tried(&bag, &config(), ask(7, 35)).unwrap();
    assert_eq!(held(&draft.inventory, 35), None);
    assert_eq!(held(&draft.inventory, 21), Some((reply.item, 1)));
    assert_eq!(held(&draft.inventory, 18), Some((RECIPES, 1)));
}

#[test]
fn a_moonlight_box_brings_a_part_or_ten_potions() {
    let bag = stocked(40);
    let mut parts = 0;
    for _ in 0..4_000 {
        let (draft, reply) = tried(&bag, &config(), ask(8, 18)).unwrap();
        match reply.item {
            HAT => {
                parts += 1;
                assert_eq!(held(&draft.inventory, 18), Some((HAT, 1)));
            },
            _ => assert_eq!((held(&draft.inventory, 18), held(&draft.inventory, 19)), (None, Some((POTION, 15)))),
        }
    }
    assert!((850..1_150).contains(&parts), "{parts} of 4000 at 25 percent");
    for percent in [None, Some(-1.0), Some(101.0), Some(f64::NAN)] {
        let config = BoxConfig { moonlight_avatar_percent: percent, ..config() };
        assert_eq!(tried(&bag, &config, ask(8, 18)).err(), Some(UNUSABLE));
    }
}

#[test]
fn wrong_requests_and_closed_boxes_cost_nothing() {
    let bag = stocked(40);
    assert_eq!(tried(&bag, &BoxConfig::default(), ask(7, 17)).err(), Some(UNUSABLE), "not in the list");
    for (why, request) in [
        ("the kind of another box", ask(8, 17)),
        ("a bag index instead of an inventory slot", ask(7, 0)),
        ("no box", ask(7, 19)),
        ("empty", ask(7, 26)),
        ("no such slot", ask(7, 255)),
        ("worn", ask(1, 6)),
        ("contents that cannot be placed", ask(1, 20)),
        ("the ticket", ask(5, 0)),
        ("no such kind", ask(0, 17)),
    ] {
        assert_eq!(tried(&bag, &config(), request).err(), Some(UNUSABLE), "{why}");
    }
}

fn app() -> (App, Entity, DetachedPeer) {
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
        .insert_resource(GameConfig { boxes: config(), ..default() })
        .insert_resource(Boxes(Box::leak(Box::new(parse(TABLE, items()))), items()))
        .add_message::<PlayerInputEvent<OpenBoxRequest>>()
        .add_systems(Update, open);
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("opener");
    player.character.state = SpawningState::Finished;
    let entity = app
        .world_mut()
        .spawn((Client(connection), player, stocked(40), GoldPouch::new(0), Health::new(100)))
        .id();
    (app, entity, peer)
}

fn refused(app: &mut App, player: Entity, peer: &DetachedPeer) -> Option<u16> {
    app.world_mut().write_message(PlayerInputEvent::new(player, ask(7, 17)));
    app.update();
    let mut replies = std::iter::from_fn(|| peer.sent()).filter_map(|p| p.as_packet::<OpenBoxReply>().map(|r| *r));
    let first = replies.next();
    assert!(replies.next().is_none(), "one reply at most");
    first.map(|reply| match reply {
        OpenBoxReply::Failure { kind: 7, error } => error,
        reply => panic!("{reply:?} before the commit"),
    })
}

#[test]
fn a_repeated_request_waits_for_the_first_and_a_dead_or_trading_player_opens_nothing() {
    let (mut world, player, peer) = app();
    assert_eq!(refused(&mut world, player, &peer), None, "no reply before the commit");
    assert_eq!(held(world.world().get::<PlayerInventory>(player).unwrap(), 17), Some((RECIPES, 1)));
    assert_eq!(refused(&mut world, player, &peer), Some(BUSY));
    let (mut world, player, peer) = app();
    world.world_mut().entity_mut(player).insert(Health::new(0));
    assert_eq!(refused(&mut world, player, &peer), Some(UNUSABLE));
    let (mut world, player, peer) = app();
    world.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = true;
    assert_eq!(refused(&mut world, player, &peer), Some(BUSY));
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn every_box_of_the_client_data_can_be_filled() {
    let path = std::env::var("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, crate::world::BLOWFISH_KEY).unwrap();
    let items = crate::world::packed_test_items();
    let catalog = parse(&table(&media, "refsilkroadbox_smcdata.txt").unwrap(), items);
    for &id in catalog.keys() {
        let row = items.find_id(id).unwrap();
        assert_eq!(PlayerInventory::uses_equipment_data(row), Some(false), "box {id}");
    }
    let mut sizes: Vec<_> = catalog.iter().map(|(&id, contents)| (id, contents.len())).collect();
    sizes.sort();
    assert_eq!(
        sizes,
        [
            (43844, 884),
            (43846, 16),
            (43847, 326),
            (43881, 884),
            (44093, 883),
            (44143, 14),
            (44145, 873),
            (44146, 587),
            (44149, 873),
            (44150, 587),
            (44314, 52)
        ]
    );
    for code in catalog.values().flatten() {
        let mut bag = PlayerInventory::for_test(40);
        assert!(place(&mut bag, items, code, 1, &mut Vec::new()).is_ok(), "{code}");
    }
}

/// The owner opened this one and no other. An empty list closes it too.
#[test]
fn only_the_recipe_box_is_open_without_a_section() {
    let read = |text: &str| -> BoxConfig {
        let source = config::File::from_str(text, config::FileFormat::Toml);
        config::Config::builder().add_source(source).build().unwrap().try_deserialize().unwrap()
    };
    let plain = read("");
    assert_eq!(plain.open, HashSet::from(["ITEM_ETC_RECIPE_BOX".to_owned()]));
    assert_eq!(plain.moonlight_avatar_percent, None);
    assert!(read("open = []").open.is_empty());
}
