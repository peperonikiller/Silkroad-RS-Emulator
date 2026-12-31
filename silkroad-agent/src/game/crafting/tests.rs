use super::catalog::Catalog;
use super::*;
use bevy::ecs::system::RunSystemOnce;
use silkroad_game_base::{GlobalPosition, Heading};
use silkroad_game_base::{ChangeTracked, ItemTypeData};
use skrillax_server::{Connection, DetachedPeer};

const EARTH_1: u32 = 1;
const EARTH_2: u32 = 2;
const FIRE_1: u32 = 3;
const POWDER: u32 = 4;
const STONE: u32 = 5;
const SWORD: u32 = 6;
const SCROLL: u32 = 7;
const FLAG_SCROLL: u32 = 8;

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

/// An element of this degree.
fn element(id: u32, code: &str, degree: u8) -> RefItemData {
    let mut item = def(id, code, 5, 5000);
    item.combat.item_class = degree;
    item
}

fn scroll(id: u32, recipe: &str) -> RefItemData {
    let mut item = def(id, "ITEM_SCROLL", 11, 1);
    item.linked_skill = Some(recipe.into());
    item
}

fn sword() -> RefItemData {
    let mut item = def(SWORD, "ITEM_SWORD", 2, 1);
    item.common.type_id = TypeId(3, 1, 6, 2);
    item
}

fn items() -> &'static DataMap<RefItemData> {
    Box::leak(Box::new(DataMap::new(vec![
        element(EARTH_1, "ITEM_ELEMENT_EARTH_01", 1),
        element(EARTH_2, "ITEM_ELEMENT_EARTH_02", 2),
        element(FIRE_1, "ITEM_ELEMENT_FIRE_01", 1),
        def(POWDER, "ITEM_POWDER", 12, 5000),
        def(STONE, "ITEM_STONE", 8, 1),
        sword(),
        scroll(SCROLL, "MK_RC_SWORD"),
        scroll(FLAG_SCROLL, "MK_RC_FLAG"),
    ])))
}

const MATERIALS: &str = "1\tG1\tITEM_ELEMENT_EARTH_01\t20\n1\tG1\tITEM_ELEMENT_EARTH_02\t10\n\
    1\tG1\tITEM_ELEMENT_FIRE_01\t20\n1\tG2\tITEM_POWDER\t3\n1\tBAD\tITEM_POWDER\t3\n1\tBAD\tITEM_NONE\t3\n\
    1\tG4\tITEM_POWDER\t3\n1\tG4\tITEM_ELEMENT_EARTH_02\t10\n1\tG4\tITEM_ELEMENT_FIRE_01\t7";
const RESULTS: &str = "1\tR1\tITEM_STONE\t1\t1.0\n1\tR1\tITEM_STONE\t1\t0.25\n1\tR3\tITEM_POWDER\t2\t0.2\n\
    1\tR4\tITEM_SWORD\t1\t1.0\n1\tR5\tITEM_SWORD\t2\t1.0";
const SHOP: &str = "NPC_A\t5\tMK_5\t1\t1\t80000\tSN\tX\nNPC_B\t6\tMK_6\t1\t1\t0\tSN\tX\nNPC_B\t7\tMK_7\t1\t1\t0\tSN\tX\n\
    NPC_C\t8\tMK_8\t1\t1\t0\tSN\tX\nNPC_B\t9\tMK_9\t1\t1\t0\tSN\tX";

fn row(id: u32, learned: &str, first: &str, results: &str, kind: &str) -> String {
    format!(
        "1\t{id}\tMK_{id}\tN\tS\tS\tI\t1\t1\t24\t2\t2\t{learned}\t0\t3\t{first}\t2\tG2\t1\txxx\t-1\t{results}\t{kind}\txxx"
    )
}

fn trade(id: u32, code: &str, category: &str) -> String {
    format!("1\t{id}\t{code}\tN\tS\tS\tI\t{category}\t1\t1\t1\t1\t3\t0\t3\tG4\t1\txxx\t-1\txxx\t-1\tR3\t2\txxx")
}

fn parsed() -> Catalog {
    let recipes = [
        row(5, "1", "G1", "R1", "1"),
        row(6, "1", "BAD", "R1", "1"),
        row(7, "3", "G1", "R1", "1"),
        row(8, "1", "G1", "R3", "2"),
        row(9, "1", "G1", "NONE", "1"),
        row(10, "1", "G1", "R1", "1"),
        // The job recipes: shared, an unexplained better variant, hunter and thief.
        trade(13, "MK_TRADE_STONE", "2"),
        trade(14, "MK_TRADE_STONE_2", "2"),
        trade(15, "MK_TRADE_HUNTER_WEAPON_A", "3"),
        trade(16, "MK_TRADE_THIEF_WEAPON_A", "6"),
        // Only a scroll teaches these two. The second one has a cooldown.
        "1\t11\tMK_RC_SWORD\tN\tS\tS\tI\t10\t1\t1\t1\t1\t1\t0\t3\tG4\t1\txxx\t-1\txxx\t-1\tR4\t3\txxx".into(),
        "1\t12\tMK_RC_FLAG\tN\tS\tS\tI\t9\t1\t1\t1\t1\t5\t3600\t10\tG4\t1\txxx\t-1\txxx\t-1\tR4\t1\txxx".into(),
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
fn only_complete_recipes_that_somebody_can_know_are_loaded() {
    let catalog = parsed();
    let mut ids: Vec<_> = catalog.recipes.keys().copied().collect();
    ids.sort();
    assert_eq!(ids, [5, 8, 11, 12, 13, 15, 16]);
    assert_eq!(catalog.scrolls, [(SCROLL, 11), (FLAG_SCROLL, 12)].into());
    assert_eq!(catalog.sellers.len(), 2);
    assert!(catalog.teaches("NPC_A") && !catalog.teaches("NPC_B"));
    let recipe = &catalog.recipes[&5];
    assert_eq!((recipe.level, recipe.duration), (24, Duration::from_secs(3)));
    assert_eq!(catalog.recipes[&12].cooldown, Duration::from_secs(3600));
    assert!(catalog.recipes[&8].one_of && !recipe.one_of);
    let learned = |id: u32| catalog.recipes[&id].learned;
    assert_eq!([5, 12, 13, 15, 16].map(learned), [
        Learned::Taught,
        Learned::Taught,
        Learned::AnyJob,
        Learned::Job(1),
        Learned::Job(2),
    ]);
    // Kind 2 has one slot for each degree, kind 1 one for each item (00EE3700).
    assert_eq!(recipe.slots, [vec![(EARTH_1, 20), (FIRE_1, 20)], vec![(EARTH_2, 10)], vec![(POWDER, 3)]]);
    assert_eq!(catalog.recipes[&11].slots, [[(POWDER, 3)], [(EARTH_2, 10)], [(FIRE_1, 7)]]);
}

#[test]
fn a_lesson_checks_seller_level_gold_and_repetition() {
    let catalog = parsed();
    let ask = |npc: &str, code: &str, known: &[u32], level, gold| {
        let request = LearnRecipeRequest { npc: 1, recipe: 5, code: code.into() };
        let known = KnownRecipes { ids: known.iter().copied().collect(), announced: true, ..default() };
        plan_lesson(&catalog, npc, &request, &known, level, gold)
    };
    assert_eq!(ask("NPC_A", "MK_5", &[], 24, 80_000), Ok(80_000));
    assert_eq!(ask("NPC_A", "MK_6", &[], 24, 80_000), Err(codes::NO_SUCH_RECIPE));
    assert_eq!(ask("NPC_B", "MK_5", &[], 24, 80_000), Err(codes::NO_SUCH_RECIPE));
    assert_eq!(ask("NPC_A", "MK_5", &[5], 24, 80_000), Err(codes::ALREADY_LEARNED));
    assert_eq!(ask("NPC_A", "MK_5", &[], 23, 80_000), Err(codes::LEVEL_TOO_LOW));
    assert_eq!(ask("NPC_A", "MK_5", &[], 24, 79_999), Err(codes::NOT_ENOUGH_GOLD));
}

/// The recipe window hides the dialogue, and the client then sends 704B. So a
/// player who learns has no target any more.
#[test]
fn a_lesson_needs_a_teacher_nearby_and_no_target() {
    use crate::comp::npc::NpcMenu;
    let place = |x: f32| Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 2000.0)), Heading(0.0));
    let mut app = App::new();
    app.init_resource::<EntityLookup>();
    let recipes = 1 << NPC_MENU_BIT_RECIPES;
    for (id, x, option_mask) in [(1, 2000.0, recipes), (2, 9000.0, recipes), (3, 2000.0, 1)] {
        let npc = NPC { raw_heading: 0, menu: NpcMenu::Special, option_mask, travel: None };
        let npc = app.world_mut().spawn((GameEntity { unique_id: id, ref_id: 70 + id }, place(x), npc)).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(id, npc);
    }
    let found = |id: u32| {
        let find = move |lookup: Res<EntityLookup>, npcs: Npcs| {
            teacher(id, &place(2000.0), &lookup, &npcs).map(|npc| npc.ref_id)
        };
        app.world_mut().run_system_once(find).unwrap()
    };
    // Far away, without lessons, unknown.
    assert_eq!([1, 2, 3, 4, 1].map(found), [Some(71), None, None, None, Some(71)]);
}

#[test]
fn materials_must_fill_every_slot_of_the_recipe_once() {
    let recipe = recipe(&[("ITEM_STONE", 1, 1.0)]);
    let mut bag = stocked(40);
    let ask = |bag: &PlayerInventory, slots: &[u8]| materials(bag, recipe, slots).map(|costs| costs.len());
    assert_eq!(ask(&bag, &[17, 20, 19]), Ok(3));
    assert_eq!(ask(&bag, &[19, 20, 18]), Ok(3), "any element of the degree, in any order");
    let refused: [&[u8]; 9] = [
        &[],
        &[17, 20],
        &[17, 18, 19, 20],
        &[17, 17, 19],
        &[17, 18, 19], // the same degree twice
        &[17, 18, 20], // no powder
        &[17, 20, 30], // empty slot
        &[17, 20, 6],  // equipment slot
        &[17, 20, 255],
    ];
    for slots in refused {
        assert_eq!(ask(&bag, slots), Err(codes::CONDITION_NOT_MET), "{slots:?}");
    }
    put(&mut bag, 19, POWDER, 2);
    assert_eq!(ask(&bag, &[17, 20, 19]), Err(codes::CONDITION_NOT_MET), "too few");
}

#[test]
fn one_craft_takes_materials_and_places_every_rolled_result() {
    let bag = stocked(40);
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let recipe = recipe(&[("ITEM_STONE", 1, 1.0), ("ITEM_STONE", 1, 1.0)]);
    let reply = craft(&mut draft, recipe, &[18, 20, 19], items(), &mut rand::rng()).unwrap();
    let bag = &draft.inventory;
    // The used up fire element left slot 18 to the first stone.
    assert_eq!([20, 18, 19, 21].map(|raw| held(bag, raw)), [
        Some((EARTH_2, 40)),
        Some((STONE, 1)),
        Some((POWDER, 2)),
        Some((STONE, 1)),
    ]);
    let spent = vec![SlotAmount { slot: 20, amount: 40 }, SlotAmount { slot: 19, amount: 2 }];
    assert_eq!(reply, Reply::Crafted { success: true, spent });
    // Slot 18 is emptied before the stone appears in it, slot 21 was free.
    assert_eq!(draft.debits.len(), 3);
    let written: Vec<_> = draft.inventory.changes().into_iter().filter_map(|change| match change {
        silkroad_game_base::InventoryChange::AddItem { slot, item } => Some((slot.as_raw(), item.reference.common.ref_id)),
        _ => None,
    }).collect();
    assert_eq!(written, [(18, STONE), (21, STONE)]);
}

#[test]
fn a_failed_roll_still_uses_the_materials() {
    let bag = stocked(40);
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let recipe = recipe(&[("ITEM_STONE", 1, 0.0)]);
    let reply = craft(&mut draft, recipe, &[18, 20, 19], items(), &mut rand::rng()).unwrap();
    let spent = [(18, 0), (20, 40), (19, 2)].map(|(slot, amount)| SlotAmount { slot, amount }).to_vec();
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
    let result = craft(&mut draft, recipe, &[18, 20, 19], items(), &mut rand::rng());
    assert_eq!(result, Err(codes::BAG_FULL));
}

#[test]
fn a_crafted_weapon_is_one_new_piece_of_equipment() {
    let mut bag = stocked(40);
    bag.changes();
    let recipe = Box::leak(Box::new(parsed().recipes.remove(&11).unwrap()));
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let reply = craft(&mut draft, recipe, &[18, 19, 20], items(), &mut rand::rng()).unwrap();
    assert!(matches!(reply, Reply::Crafted { success: true, .. }));
    let sword = *draft.inventory.get_item_at(draft.inventory.slot_from_raw(21).unwrap()).unwrap();
    assert_eq!((sword.reference.common.ref_id, sword.variance), (SWORD, Some(0)));
    assert!(matches!(sword.type_data, ItemTypeData::Equipment { upgrade_level: 0, durability: None }));
    // All four slots are taken and no stack is used up.
    let mut full = PlayerInventory::for_test(20);
    for (raw, id) in [(17, POWDER), (18, FIRE_1), (19, EARTH_2)] {
        put(&mut full, raw, id, 50);
    }
    let mut draft = Draft::new(&full, GoldPouch::new(0));
    assert_eq!(craft(&mut draft, recipe, &[17, 18, 19], items(), &mut rand::rng()), Err(codes::BAG_FULL));
}

/// With the flags that the client leaves in the low four bits.
fn study(raw: u8) -> ItemUseRequest {
    let mut type_id = catalog::RECIPE_SCROLL.to_packed_le_bytes();
    type_id[0] |= 0x0c;
    ItemUseRequest { slot: raw, type_id, extra: Vec::new() }
}

#[test]
fn a_scroll_teaches_its_recipe_once_and_is_used_up() {
    let mut catalog = parsed();
    catalog.scrolls.remove(&FLAG_SCROLL);
    let mut bag = stocked(40);
    put(&mut bag, 21, SCROLL, 1);
    put(&mut bag, 22, FLAG_SCROLL, 1);
    let ask = |bag: &PlayerInventory, request: &ItemUseRequest, known: &[u32], level| {
        let known = KnownRecipes { ids: known.iter().copied().collect(), announced: true, ..default() };
        let mut draft = Draft::new(bag, GoldPouch::new(0));
        scroll::plan(&catalog, &mut draft, request, &known, level).map(|reply| (draft, reply))
    };
    let refused = |request: &ItemUseRequest, known: &[u32], level| ask(&bag, request, known, level).err();
    let (draft, reply) = ask(&bag, &study(21), &[5], 1).ok().unwrap();
    assert_eq!(reply, Reply::Studied { slot: 21, type_id: study(21).type_id, recipe: 11, code: "MK_RC_SWORD".into() });
    assert_eq!(draft.progress, Some(Progress::Recipe { recipe: 11 }));
    assert_eq!((held(&draft.inventory, 21), held(&bag, 21)), (None, Some((SCROLL, 1))));
    assert_eq!(refused(&study(21), &[11], 1), Some(0x187b));
    assert_eq!(refused(&study(21), &[], 0), Some(0x186c));
    assert_eq!(refused(&study(22), &[], 100), Some(0x1803), "its recipe is not supported");
    assert_eq!(refused(&study(19), &[], 100), Some(0x1803), "not a scroll");
    assert_eq!(refused(&study(30), &[], 100), Some(0x1803), "empty");
    let extra = ItemUseRequest { extra: vec![1], ..study(21) };
    let kind = ItemUseRequest { type_id: [0; 4], ..study(21) };
    assert_eq!([extra, kind].map(|request| refused(&request, &[], 100)), [Some(0x1803); 2]);
    assert!(claims_item_use(&bag, &study(21)) && !claims_item_use(&bag, &study(19)));
}

#[test]
fn a_learned_scroll_first_empties_its_slot_and_then_names_the_recipe() {
    let (connection, peer) = Connection::detached();
    let reply = Reply::Studied { slot: 21, type_id: study(21).type_id, recipe: 148, code: "MK_RC_X".into() };
    reply.send(&Client(connection));
    let used = peer.sent().unwrap();
    let ItemUseResponse::Success { slot, remaining_amount, type_id } = *used.as_packet::<ItemUseResponse>().unwrap()
    else {
        panic!("refused")
    };
    assert_eq!((slot, remaining_amount, type_id), (21, 0, study(21).type_id));
    let learned = peer.sent().unwrap();
    let learned = learned.as_packet::<LearnRecipeReply>().unwrap();
    assert_eq!(*learned, LearnRecipeReply::Success { recipe: 148, code: "MK_RC_X".into() });
}

#[test]
fn a_held_bag_a_dead_player_or_an_unknown_list_refuses_a_scroll() {
    for case in 0..5 {
        let (mut app, player, peer) = app();
        app.add_message::<PlayerInputEvent<ItemUseRequest>>().add_systems(Update, scroll::study);
        let mut entity = app.world_mut().entity_mut(player);
        entity.remove::<Crafting>().insert(Leveled::new(1, 1));
        let mut bag = stocked(40);
        put(&mut bag, 21, SCROLL, 1);
        (bag.quest_pending, bag.exchange_held, bag.market_held) = (case == 0, case == 1, case == 2);
        entity.insert(bag);
        match case {
            3 => drop(entity.insert(Health::new(0))),
            4 => drop(entity.remove::<KnownRecipes>()),
            _ => {},
        }
        app.world_mut().write_message(PlayerInputEvent::new(player, study(21)));
        step(&mut app, 10);
        let reply = peer.sent().unwrap();
        let reply = reply.as_packet::<ItemUseResponse>().unwrap();
        assert!(matches!(*reply, ItemUseResponse::Failure { error_code: 0x181e }), "case {case}");
        assert_eq!(held(app.world().get::<PlayerInventory>(player).unwrap(), 21), Some((SCROLL, 1)));
    }
}

fn app() -> (App, Entity, DetachedPeer) {
    app_with_catalog(Some(parsed()))
}

fn app_with_catalog(catalog: Option<Catalog>) -> (App, Entity, DetachedPeer) {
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
        .add_systems(
            PostUpdate,
            move |loaded: MessageReader<PlayerInputEvent<FinishLoading>>,
                  talks: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
                  players: Query<(&Client, &Player, &mut KnownRecipes)>| {
                announce_from(catalog.as_ref(), loaded, talks, players);
            },
        );
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("crafter");
    player.character.state = SpawningState::Finished;
    let crafting = Crafting {
        recipe: recipe(&[("ITEM_STONE", 1, 1.0)]),
        items: items(),
        slots: vec![18, 20, 19],
        left: 2,
        next_at: Duration::from_secs(3),
    };
    let known = KnownRecipes { ids: [5].into(), announced: true, ..default() };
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
fn a_series_stops_on_request_death_exchange_and_stall_without_any_cost() {
    let cancelled = [CraftReply::Accepted(CraftResult::Cancelled)];
    for case in 0..4 {
        let (mut app, player, peer) = app();
        match case {
            0 => {
                app.world_mut().write_message(PlayerInputEvent::new(player, CraftRequest::Cancel));
            },
            1 => *app.world_mut().get_mut::<Health>(player).unwrap() = Health::new(0),
            2 => app.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = true,
            _ => app.world_mut().get_mut::<PlayerInventory>(player).unwrap().market_held = true,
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
fn saved_recipes_cannot_bypass_the_catalog_or_the_current_job() {
    let (mut app, player, peer) = app();
    // A lesson, a scroll, a disabled variant, an old job and an unknown ID.
    let saved = BTreeSet::from([5, 11, 14, 15, 172]);
    let mut known = app.world_mut().get_mut::<KnownRecipes>(player).unwrap();
    known.ids = saved.clone();
    known.announced = false;
    for (job, expected) in [(2, vec![5, 11, 13, 16]), (0, vec![5, 11]), (1, vec![5, 11, 13, 15])] {
        app.world_mut().get_mut::<Player>(player).unwrap().user.job = job;
        step(&mut app, 10);
        let packet = peer.sent().unwrap();
        let list = packet.as_packet::<RecipeList>().unwrap();
        assert_eq!(list.recipes.iter().map(|r| r.recipe).collect::<Vec<_>>(), expected);
    }
    assert_eq!(app.world().get::<KnownRecipes>(player).unwrap().ids, saved);
}

#[test]
fn missing_catalog_leaves_the_recipe_list_pending() {
    let (mut app, player, peer) = app_with_catalog(None);
    app.world_mut().get_mut::<KnownRecipes>(player).unwrap().announced = false;
    step(&mut app, 10);
    assert!(peer.sent().is_none());
    let known = app.world().get::<KnownRecipes>(player).unwrap();
    assert!(!known.announced);
    assert!(known.ids.contains(&5));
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
fn packed_media_teaches_26_recipes_at_npcs_and_24_with_scrolls() {
    let archive =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
            .unwrap();
    let items = crate::world::packed_test_items();
    super::catalog::load(&archive, items);
    let catalog = catalog().unwrap();
    // The two ruin elements have both an NPC and a scroll.
    assert_eq!((catalog.recipes.len(), catalog.sellers.len(), catalog.scrolls.len()), (48 + 104 + 4 + 3, 78, 28));
    let shape = |id: u32| {
        let slots = &catalog.recipes[&id].slots;
        slots.iter().map(|choice| (choice.len(), choice[0].1)).collect::<Vec<_>>()
    };
    // The same slots and amounts as in refalchemy_mk_tooltip.txt.
    assert_eq!(shape(5), [(4, 5), (4, 10), (4, 20), (1, 2)]);
    assert_eq!(shape(8), [(4, 200), (1, 20)]);
    let mut weapon = shape(catalog.scrolls[&44099]);
    weapon.sort();
    assert_eq!((catalog.scrolls[&44099], weapon), (148, vec![(1, 1), (1, 1), (1, 5), (1, 13)]));
    for npc in ["NPC_CH_ACCESSORY", "NPC_EU_ACCESSORY", "NPC_KT_ACCESSORY"] {
        assert!(catalog.teaches(npc));
    }
    for recipe in catalog.recipes.values() {
        assert_eq!(recipe.one_of, !matches!(recipe.learned, Learned::Taught), "{}", recipe.code);
        for (code, ..) in &recipe.results {
            let mut bag = PlayerInventory::for_test(40);
            assert!(place(&mut bag, items, code, 1, &mut Vec::new()).is_ok(), "{code}");
        }
    }
}

#[test]
fn a_weighted_recipe_brings_exactly_one_result_and_needs_room_for_each() {
    let results = [("ITEM_STONE".to_owned(), 1, 0.0), ("ITEM_POWDER".to_owned(), 1, 0.3), ("ITEM_SWORD".to_owned(), 1, 0.1)];
    let mut seen = std::collections::HashMap::<&str, u32>::new();
    for _ in 0..4000 {
        *seen.entry(pick(&results, &mut rand::rng()).unwrap().0.as_str()).or_default() += 1;
    }
    assert!(!seen.contains_key("ITEM_STONE"));
    assert!((2800..3200).contains(&seen["ITEM_POWDER"]), "{seen:?}");
    assert!(pick(&[], &mut rand::rng()).is_none());

    let mut recipe = parsed().recipes.remove(&5).unwrap();
    recipe.one_of = true;
    recipe.results = vec![("ITEM_POWDER".into(), 1, 1.0), ("ITEM_SWORD".into(), 1, 1e-12)];
    let recipe = Box::leak(Box::new(recipe));
    let mut draft = Draft::new(&stocked(40), GoldPouch::new(0));
    let reply = craft(&mut draft, recipe, &[17, 20, 19], items(), &mut rand::rng()).unwrap();
    assert!(matches!(reply, Reply::Crafted { success: true, .. }));
    // 5 less the 3 that were used, and one new.
    assert_eq!(held(&draft.inventory, 19), Some((POWDER, 3)));
    // The powder would fit on its stack, but the sword would not.
    let mut draft = Draft::new(&stocked(21), GoldPouch::new(0));
    assert_eq!(craft(&mut draft, recipe, &[17, 20, 19], items(), &mut rand::rng()), Err(codes::BAG_FULL));
}

#[test]
fn a_recipe_with_a_cooldown_rests_after_one_craft_and_the_client_is_told() {
    let resting: &'static Recipe = Box::leak(Box::new(parsed().recipes.remove(&12).unwrap()));
    let mut draft = Draft::new(&stocked(40), GoldPouch::new(0));
    craft(&mut draft, resting, &[18, 19, 20], items(), &mut rand::rng()).unwrap();
    let Some(Progress::RecipeUsed { recipe: 12, ready_at }) = draft.progress else { panic!("no rest") };
    assert!((3590..=3600).contains(&(ready_at - unix_now())));

    let (mut app, player, peer) = app();
    let mut known = app.world_mut().get_mut::<KnownRecipes>(player).unwrap();
    known.ids.insert(12);
    known.rest(12, ready_at);
    assert_eq!((known.seconds_left(12, ready_at), known.seconds_left(12, ready_at - 5)), (0, 5));
    assert_eq!(known.seconds_left(5, 0), 0);
    step(&mut app, 10);
    let list = peer.sent().unwrap();
    let list = list.as_packet::<RecipeList>().unwrap();
    assert_eq!((list.recipes[0].recipe, list.recipes[0].cooldown), (5, 0));
    assert!(list.recipes[1].recipe == 12 && (3580..=3600).contains(&list.recipes[1].cooldown));
}

#[test]
fn job_recipes_belong_to_the_own_job() {
    let catalog = parsed();
    let known = KnownRecipes::default();
    let ids = |job: i16| {
        let mut ids: Vec<_> = catalog.recipes.values().filter(|r| known.knows(r, job)).map(|r| r.id).collect();
        ids.sort();
        ids
    };
    assert_eq!([0, 1, 2, 3].map(ids), [vec![], vec![13, 15], vec![13, 16], vec![]]);
}
