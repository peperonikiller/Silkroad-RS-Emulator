use super::catalog::{Catalog, Group};
use super::*;
use silkroad_game_base::{ChangeTracked, ItemTypeData};
use skrillax_server::{Connection, DetachedPeer};

const EARTH_1: u32 = 1;
const EARTH_2: u32 = 2;
const FIRE_1: u32 = 3;
const POWDER: u32 = 4;
const STONE: u32 = 5;

fn def(id: u32, code: &str, kind: u8, max: u16) -> RefItemData {
    let mut row = vec!["0".to_owned(); 160];
    for (column, value) in
        [(0, 1), (1, id), (9, 3), (10, 3), (11, 11), (12, kind.into()), (57, max.into()), (58, 2)]
    {
        row[column] = value.to_string();
    }
    row[2] = code.into();
    row.join("\t").parse().unwrap()
}

fn items() -> &'static DataMap<RefItemData> {
    Box::leak(Box::new(DataMap::new(vec![
        def(EARTH_1, "ITEM_ELEMENT_EARTH_01", 5, 5000),
        def(EARTH_2, "ITEM_ELEMENT_EARTH_02", 5, 5000),
        def(FIRE_1, "ITEM_ELEMENT_FIRE_01", 5, 5000),
        def(POWDER, "ITEM_POWDER", 12, 5000),
        def(STONE, "ITEM_STONE", 8, 1),
    ])))
}

const MATERIALS: &str = "1\tG1\tITEM_ELEMENT_EARTH_01\t20\n1\tG1\tITEM_ELEMENT_EARTH_02\t10\n\
    1\tG1\tITEM_ELEMENT_FIRE_01\t20\n1\tG2\tITEM_POWDER\t3\n1\tBAD\tITEM_POWDER\t3\n1\tBAD\tITEM_NONE\t3";
const RESULTS: &str = "1\tR1\tITEM_STONE\t1\t1.0\n1\tR1\tITEM_STONE\t1\t0.25\n1\tR3\tITEM_POWDER\t2\t0.2";
const SHOP: &str = "NPC_A\t5\tMK_5\t1\t1\t80000\tSN\tX\nNPC_B\t6\tMK_6\t1\t1\t0\tSN\tX\nNPC_B\t7\tMK_7\t1\t1\t0\tSN\tX\n\
    NPC_B\t8\tMK_8\t1\t1\t0\tSN\tX\nNPC_B\t9\tMK_9\t1\t1\t0\tSN\tX";

fn row(id: u32, learned: &str, first: &str, results: &str, kind: &str) -> String {
    format!(
        "1\t{id}\tMK_{id}\tN\tS\tS\tI\t1\t1\t24\t2\t2\t{learned}\t0\t3\t{first}\t2\tG2\t1\txxx\t-1\t{results}\t{kind}\txxx"
    )
}

fn parsed() -> Catalog {
    let recipes = [
        row(5, "1", "G1", "R1", "1"),
        row(6, "1", "BAD", "R1", "1"),
        row(7, "3", "G1", "R1", "1"),
        row(8, "1", "G1", "R3", "2"),
        row(9, "1", "G1", "NONE", "1"),
        row(10, "1", "G1", "R1", "1"),
    ];
    Catalog::parse(&recipes.join("\n"), MATERIALS, RESULTS, SHOP, items())
}

fn recipe(results: &[(&str, u16, f64)]) -> &'static Recipe {
    let mut recipe = parsed().recipes.remove(&5).unwrap();
    recipe.results = results.iter().map(|&(code, amount, chance)| (code.to_owned(), amount, chance)).collect();
    Box::leak(Box::new(recipe))
}

fn put(bag: &mut Inventory, raw: u8, id: u32, amount: u16) {
    let slot = bag.slot_from_raw(raw).unwrap();
    let reference = items().find_id(id).unwrap();
    let type_data = ItemTypeData::Consumable { amount };
    bag.set_item(slot, Item { reference, type_data, variance: None, magic: [0; 11], advanced: 0, sockets: [-1; 3] })
        .unwrap();
}

fn held(bag: &Inventory, raw: u8) -> Option<(u32, u16)> {
    bag.get_item_at(bag.slot_from_raw(raw).unwrap()).map(|item| (item.reference.common.ref_id, item.stack_size()))
}

fn stocked(size: usize) -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(size);
    put(&mut bag, 17, EARTH_1, 50);
    put(&mut bag, 18, FIRE_1, 20);
    put(&mut bag, 19, POWDER, 5);
    put(&mut bag, 20, EARTH_2, 50);
    bag.changes();
    bag
}

#[test]
fn only_complete_recipes_that_an_npc_teaches_are_loaded() {
    let catalog = parsed();
    assert_eq!(catalog.recipes.keys().collect::<Vec<_>>(), [&5]);
    assert_eq!(catalog.sellers.len(), 1);
    assert!(catalog.teaches("NPC_A") && !catalog.teaches("NPC_B"));
    let recipe = &catalog.recipes[&5];
    assert_eq!((recipe.level, recipe.duration, recipe.slots()), (24, Duration::from_secs(3), 3));
    assert_eq!(recipe.groups[0].items, [(EARTH_1, 20), (EARTH_2, 10), (FIRE_1, 20)]);
    assert_eq!(recipe.groups[1], Group { items: vec![(POWDER, 3)], needed: 1 });
}

#[test]
fn a_lesson_checks_seller_level_gold_and_repetition() {
    let catalog = parsed();
    let ask = |npc: &str, code: &str, known: &[u32], level, gold| {
        let request = LearnRecipeRequest { npc: 1, recipe: 5, code: code.into() };
        let known = KnownRecipes { ids: known.iter().copied().collect(), announced: true };
        plan_lesson(&catalog, npc, &request, &known, level, gold)
    };
    assert_eq!(ask("NPC_A", "MK_5", &[], 24, 80_000), Ok(80_000));
    assert_eq!(ask("NPC_A", "MK_6", &[], 24, 80_000), Err(codes::NO_SUCH_RECIPE));
    assert_eq!(ask("NPC_B", "MK_5", &[], 24, 80_000), Err(codes::NO_SUCH_RECIPE));
    assert_eq!(ask("NPC_A", "MK_5", &[5], 24, 80_000), Err(codes::ALREADY_LEARNED));
    assert_eq!(ask("NPC_A", "MK_5", &[], 23, 80_000), Err(codes::LEVEL_TOO_LOW));
    assert_eq!(ask("NPC_A", "MK_5", &[], 24, 79_999), Err(codes::NOT_ENOUGH_GOLD));
}

#[test]
fn materials_must_fill_every_group_once_with_different_elements() {
    let recipe = recipe(&[("ITEM_STONE", 1, 1.0)]);
    let mut bag = stocked(40);
    let ask = |bag: &PlayerInventory, slots: &[u8]| materials(bag, recipe, slots).map(|costs| costs.len());
    assert_eq!(ask(&bag, &[17, 18, 19]), Ok(3));
    assert_eq!(ask(&bag, &[19, 20, 18]), Ok(3), "the order does not matter");
    let refused: [&[u8]; 9] = [
        &[],
        &[17, 18],
        &[17, 18, 19, 20],
        &[17, 17, 19],
        &[17, 20, 19], // two kinds of earth
        &[17, 18, 20], // no powder
        &[17, 18, 30], // empty slot
        &[17, 18, 6],  // equipment slot
        &[17, 18, 255],
    ];
    for slots in refused {
        assert_eq!(ask(&bag, slots), Err(codes::CONDITION_NOT_MET), "{slots:?}");
    }
    put(&mut bag, 19, POWDER, 2);
    assert_eq!(ask(&bag, &[17, 18, 19]), Err(codes::CONDITION_NOT_MET), "too few");
}

#[test]
fn one_craft_takes_materials_and_places_every_rolled_result() {
    let bag = stocked(40);
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let recipe = recipe(&[("ITEM_STONE", 1, 1.0), ("ITEM_STONE", 1, 1.0)]);
    let reply = craft(&mut draft, recipe, &[17, 18, 19], items(), &mut rand::rng()).unwrap();
    let bag = &draft.inventory;
    // The used up fire element left slot 18 to the first stone.
    assert_eq!([17, 18, 19, 21].map(|raw| held(bag, raw)), [
        Some((EARTH_1, 30)),
        Some((STONE, 1)),
        Some((POWDER, 2)),
        Some((STONE, 1)),
    ]);
    let spent = vec![SlotAmount { slot: 17, amount: 30 }, SlotAmount { slot: 19, amount: 2 }];
    assert_eq!(reply, Reply::Crafted { success: true, spent });
    // Slot 18 is emptied before the stone appears in it, slot 21 was free.
    assert_eq!(draft.debits.len(), 3);
}

#[test]
fn a_failed_roll_still_uses_the_materials() {
    let bag = stocked(40);
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let recipe = recipe(&[("ITEM_STONE", 1, 0.0)]);
    let reply = craft(&mut draft, recipe, &[17, 18, 19], items(), &mut rand::rng()).unwrap();
    let spent = [(17, 30), (18, 0), (19, 2)].map(|(slot, amount)| SlotAmount { slot, amount }).to_vec();
    assert_eq!(reply, Reply::Crafted { success: false, spent });
    assert!(draft.debits.is_empty());
}

#[test]
fn a_bag_without_room_for_the_best_result_stops_before_the_roll() {
    // Slots 17 to 20 are full, and no material stack is used up.
    let mut bag = stocked(21);
    put(&mut bag, 18, FIRE_1, 21);
    let recipe = recipe(&[("ITEM_STONE", 1, 0.0)]);
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let result = craft(&mut draft, recipe, &[17, 18, 19], items(), &mut rand::rng());
    assert_eq!(result, Err(codes::BAG_FULL));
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
        .init_resource::<crate::persistence::VitalWrites>()
        .insert_resource(TaskCreator::from(runtime))
        .insert_resource(DbPool::from(pool))
        .add_message::<PlayerInputEvent<CraftRequest>>()
        .add_message::<PlayerInputEvent<FinishLoading>>()
        .add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_systems(Update, (craft_requests, advance).chain())
        .add_systems(PostUpdate, announce);
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("crafter");
    player.character.state = SpawningState::Finished;
    let crafting = Crafting {
        recipe: recipe(&[("ITEM_STONE", 1, 1.0)]),
        items: items(),
        slots: vec![17, 18, 19],
        left: 2,
        next_at: Duration::from_secs(3),
    };
    let known = KnownRecipes { ids: [5].into(), announced: true };
    let entity = app
        .world_mut()
        .spawn((Client(connection), player, stocked(40), GoldPouch::new(0), Health::new(100), known, crafting))
        .id();
    (app, entity, peer)
}

fn step(app: &mut App, ms: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
    app.update();
}

fn replies(peer: &DetachedPeer) -> Vec<CraftReply> {
    std::iter::from_fn(|| peer.sent()).filter_map(|p| p.as_packet::<CraftReply>().map(|r| (*r).clone())).collect()
}

#[test]
fn a_craft_waits_for_its_time_and_locks_the_bag_until_it_is_stored() {
    let (mut app, player, peer) = app();
    step(&mut app, 2_999);
    assert!(!app.world().get::<PlayerInventory>(player).unwrap().busy());
    step(&mut app, 1);
    assert!(app.world().get::<PlayerInventory>(player).unwrap().busy());
    assert_eq!(app.world().get::<Crafting>(player).unwrap().left, 1);
    // The second one is due, but the first is not confirmed.
    step(&mut app, 60_000);
    assert_eq!(app.world().get::<Crafting>(player).unwrap().left, 1);
    assert_eq!(held(app.world().get::<PlayerInventory>(player).unwrap(), 18), Some((FIRE_1, 20)));
    assert_eq!(replies(&peer), [], "nothing is shown before the commit");
}

#[test]
fn a_series_stops_on_request_death_and_exchange_without_any_cost() {
    let cancelled = [CraftReply::Accepted(CraftResult::Cancelled)];
    for case in 0..3 {
        let (mut app, player, peer) = app();
        match case {
            0 => {
                app.world_mut().write_message(PlayerInputEvent::new(player, CraftRequest::Cancel));
            },
            1 => *app.world_mut().get_mut::<Health>(player).unwrap() = Health::new(0),
            _ => app.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = true,
        }
        step(&mut app, 10);
        step(&mut app, 5_000);
        assert!(app.world().get::<Crafting>(player).is_none(), "case {case}");
        assert!(!app.world().get::<PlayerInventory>(player).unwrap().quest_pending);
        assert_eq!(replies(&peer), cancelled, "case {case}");
    }
}

#[test]
fn materials_that_left_the_bag_stop_the_series() {
    let (mut app, player, peer) = app();
    {
        let mut bag = app.world_mut().get_mut::<PlayerInventory>(player).unwrap();
        let slot = bag.slot_from_raw(19).unwrap();
        bag.remove_from_slot(slot);
    }
    step(&mut app, 3_000);
    assert!(app.world().get::<Crafting>(player).is_none());
    assert_eq!(replies(&peer), [CraftReply::Failure { error: codes::CONDITION_NOT_MET }]);
}

#[test]
fn a_second_series_is_ignored_and_an_unknown_recipe_is_refused() {
    let (mut app, player, peer) = app();
    let make = || CraftRequest::Make { recipe: 99, code: "MK".into(), slots: vec![17, 18, 19], count: 1 };
    app.world_mut().write_message(PlayerInputEvent::new(player, make()));
    step(&mut app, 10);
    assert_eq!(replies(&peer), []);
    app.world_mut().entity_mut(player).remove::<Crafting>();
    app.world_mut().write_message(PlayerInputEvent::new(player, make()));
    step(&mut app, 10);
    assert_eq!(replies(&peer), [CraftReply::Failure { error: codes::NO_SUCH_RECIPE }]);
}

#[test]
fn the_recipe_list_is_sent_again_when_the_window_opens() {
    let (mut app, player, peer) = app();
    let lists = |peer: &DetachedPeer| {
        std::iter::from_fn(|| peer.sent()).filter_map(|p| p.as_packet::<RecipeList>().map(|l| (*l).clone())).count()
    };
    step(&mut app, 10);
    assert_eq!(lists(&peer), 0);
    let talk = NpcTalkRequest { unique_id: 1, option: NPC_MENU_BIT_RECIPES };
    app.world_mut().write_message(PlayerInputEvent::new(player, talk));
    step(&mut app, 10);
    assert_eq!(lists(&peer), 1);
    step(&mut app, 10);
    assert_eq!(lists(&peer), 0);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_media_teaches_the_26_npc_recipes() {
    let archive =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
            .unwrap();
    let items = crate::world::packed_test_items();
    super::catalog::load(&archive, items).unwrap();
    let catalog = catalog().unwrap();
    assert_eq!((catalog.recipes.len(), catalog.sellers.len()), (26, 78));
    for npc in ["NPC_CH_ACCESSORY", "NPC_EU_ACCESSORY", "NPC_KT_ACCESSORY"] {
        assert!(catalog.teaches(npc));
    }
    for recipe in catalog.recipes.values() {
        for (code, ..) in &recipe.results {
            assert!(output(items, code).is_ok(), "{code}");
        }
    }
}
