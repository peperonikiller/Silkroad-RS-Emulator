use super::*;
use crate::game::status::tests::dummy_skill;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::skilldata::{LearnedSkill, SkillType};
use silkroad_game_base::{Inventory, ItemTypeData};
use std::num::{NonZeroU16, NonZeroU8};

fn skill(ref_id: u32, group: u32, level: u8, sp: u32, mastery_level: u8) -> RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![]);
    (skill.ref_id, skill.group, skill.level, skill.sp) = (ref_id, group, level, sp);
    skill.mastery = NonZeroU16::new(257);
    skill.mastery_level = NonZeroU8::new(mastery_level);
    skill
}

/// Group 10 has three ranks. 104 is a later stage of the third. Group 20 needs rank 2 of it.
fn skills() -> Vec<RefSkillData> {
    let mut follower = skill(201, 20, 1, 7, 9);
    follower.required_skills = vec![LearnedSkill { group: 10, level: 2 }];
    vec![skill(101, 10, 1, 1, 1), skill(102, 10, 2, 20, 5), skill(103, 10, 3, 300, 8), skill(104, 10, 3, 300, 8), follower]
}

fn plan(book: &[(u32, u8)], id: u32, keep: u8, running: &[u32]) -> Plan {
    let data = skills();
    plan_skill(&SkillBook::new(book), 1000, id, keep, running, |id| id == 104, || data.iter())
}

#[test]
fn a_skill_gives_back_the_points_of_every_removed_rank() {
    let (progress, reply, potions) = plan(&[(10, 3)], 103, 1, &[]).unwrap();
    assert_eq!(progress, Progress::Skill { group: 10, from: 3, to: 1, refund: 320, sp: 1320 });
    // The remaining rank is named.
    assert_eq!((reply, potions), (Reply::Skill { skill: 101 }, 2));
    let (progress, reply, potions) = plan(&[(10, 3)], 103, 0, &[]).unwrap();
    assert_eq!(progress, Progress::Skill { group: 10, from: 3, to: 0, refund: 321, sp: 1321 });
    // The rank that was known means that nothing remains.
    assert_eq!((reply, potions), (Reply::Skill { skill: 103 }, 3));
}

#[test]
fn a_skill_withdrawal_is_refused_when_it_is_not_the_current_rank_or_is_needed() {
    assert_eq!(plan(&[(10, 2)], 103, 0, &[]), Err(codes::NOT_LEARNED));
    assert_eq!(plan(&[(10, 3)], 102, 0, &[]), Err(codes::NOT_LEARNED));
    assert_eq!(plan(&[], 101, 0, &[]), Err(codes::NOT_LEARNED));
    assert_eq!(plan(&[(10, 3)], 999, 0, &[]), Err(codes::NOT_LEARNED));
    assert_eq!(plan(&[(10, 3)], 103, 3, &[]), Err(codes::INVALID_LEVEL));
    assert_eq!(plan(&[(10, 3)], 103, 255, &[]), Err(codes::INVALID_LEVEL));
    assert_eq!(plan(&[(10, 3), (20, 1)], 103, 1, &[]), Err(codes::REQUIRED_BY_ANOTHER_SKILL));
    assert!(plan(&[(10, 3), (20, 1)], 103, 2, &[]).is_ok());
    assert_eq!(plan(&[(10, 3)], 103, 2, &[102]), Err(codes::UNKNOWN), "its effect is running");
}

#[test]
fn a_mastery_gives_back_what_its_levels_cost_and_keeps_what_skills_need() {
    let data = skills();
    let price = |level: u8| (level > 0).then_some(u32::from(level) * 10);
    let ask = |book: &[(u32, u8)], known: u8, keep: u8| {
        let masteries = MasteryKnowledge::new(&[(257, known)]);
        plan_mastery(&SkillBook::new(book), &masteries, 5, 257, keep, price, || data.iter())
    };
    // Level 0 to 1 is free, 1 to 2 costs 10, 2 to 3 costs 20.
    let (progress, reply, potions) = ask(&[], 3, 0).unwrap();
    assert_eq!(progress, Progress::Mastery { mastery: 257, to: 0, refund: 30, sp: 35 });
    assert_eq!((reply, potions), (Reply::Mastery { mastery: 257, level: 0 }, 3));
    assert_eq!(ask(&[(10, 2)], 9, 4), Err(codes::REQUIRED_BY_ANOTHER_SKILL));
    assert_eq!(ask(&[(10, 2)], 9, 5).unwrap().2, 4);
    assert_eq!(ask(&[], 3, 3), Err(codes::INVALID_LEVEL));
    assert_eq!(ask(&[], 0, 0), Err(codes::NOT_LEARNED));
}

#[test]
fn a_refund_that_does_not_fit_is_refused() {
    let data = skills();
    let result = plan_skill(&SkillBook::new(&[(10, 3)]), i32::MAX as u32, 103, 2, &[], |_| false, || data.iter());
    assert_eq!(result, Err(codes::UNKNOWN));
}

pub(in crate::game) fn potion(id: u32, kind: u8) -> &'static RefItemData {
    let mut row = vec!["0".to_owned(); 160];
    for (column, value) in [(0, 1), (1, id), (9, 3), (10, 3), (11, 13), (12, kind.into()), (57, 50), (58, 2)] {
        row[column] = value.to_string();
    }
    row[2] = "ITEM_TEST".into();
    Box::leak(Box::new(row.join("\t").parse().unwrap()))
}

pub(in crate::game) fn put(bag: &mut Inventory, raw: u8, reference: &'static RefItemData, amount: u16) {
    let slot = bag.slot_from_raw(raw).unwrap();
    let type_data = ItemTypeData::Consumable { amount };
    bag.set_item(slot, Item { reference, type_data, variance: None, magic: [0; 11], advanced: 0, sockets: [-1; 3] })
        .unwrap();
}

#[test]
fn a_full_reset_gives_back_every_rank_and_level_at_once() {
    let mut data = skills();
    // Not learned from a mastery: it stays.
    let mut gift = skill(301, 30, 1, 50, 1);
    gift.mastery = None;
    data.push(gift);
    let price = |level: u8| (level > 0).then_some(u32::from(level) * 10);
    let ask = |book: &[(u32, u8)], known: &[(u32, u8)], sp, running: &[u32]| {
        plan_reset(&SkillBook::new(book), &MasteryKnowledge::new(known), sp, running, |id| id == 104, price, data.iter())
    };
    let all = [(10, 3), (20, 1), (30, 1)];
    assert_eq!(
        ask(&all, &[(258, 0), (257, 3)], 5, &[]),
        Ok(Progress::Reset { skills: vec![(10, 3), (20, 1)], masteries: vec![257], refund: 321 + 7 + 30, sp: 363 }),
    );
    assert_eq!(
        ask(&[], &[(257, 1)], 5, &[]),
        Ok(Progress::Reset { skills: vec![], masteries: vec![257], refund: 0, sp: 5 }),
        "the first level is free",
    );
    assert_eq!(ask(&[(30, 1)], &[(257, 0)], 5, &[]), Err(recall_codes::NOTHING_TO_RESET));
    assert_eq!(ask(&all, &[], 5, &[103]), Err(recall_codes::UNAVAILABLE), "its effect is running");
    assert_eq!(ask(&all, &[], i32::MAX as u32, &[]), Err(recall_codes::UNAVAILABLE));
    data.remove(1);
    assert_eq!(
        plan_reset(&SkillBook::new(&all), &MasteryKnowledge::new(&[]), 5, &[], |id| id == 104, price, data.iter()),
        Err(recall_codes::UNAVAILABLE),
        "a rank without a price",
    );
}

#[test]
fn a_reset_loads_the_character_again_in_place_without_its_skill_shortcuts() {
    use crate::game::companions::tests::place;
    use silkroad_protocol::world::WorldReset;
    let mut app = App::new();
    app.init_resource::<Time<Real>>().init_resource::<GameConfig>().add_systems(Update, load_again);
    let (connection, peer) = skrillax_server::Connection::detached();
    let mut player = Player::for_test("Reset");
    player.character.state = SpawningState::Finished;
    let here = place(900.);
    let entity = app.world_mut().spawn((
        Client(connection), player, Health::new(0), here, Visibility::with_radius(500.),
        GoalTracker::default(), AgentStateQueue::default(), SkillsReset,
        Hotbar::from_list(&[(0, b'I', 101), (1, 0x46, 22), (9, b'I', 201)]),
    )).id();
    app.update();
    assert!(peer.sent().is_none() && app.world().entity(entity).contains::<SkillsReset>(), "not while dead");
    app.world_mut().entity_mut(entity).insert(Health::new(50));
    app.update();
    let resets = std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.as_packet::<WorldReset>().map(|reset| reset.region)).collect::<Vec<_>>();
    assert_eq!(resets, [here.position().region().id()]);
    let player = app.world().entity(entity);
    assert!(player.contains::<Recovery>() && !player.contains::<SkillsReset>());
    assert_eq!(player.get::<Hotbar>().unwrap().as_list(), [(1, 0x46, 22)]);
    app.update();
    assert!(peer.sent().is_none(), "once");
}

#[test]
fn full_recall_checks_the_slot_level_and_state_without_spending_the_scroll() {
    let mut app = crate::game::companions::tests::Game::bare().app;
    app.init_resource::<checkout::Pending>().add_message::<PlayerInputEvent<RecallRequest>>().add_systems(Update, recall);
    let (connection, peer) = skrillax_server::Connection::detached();
    let mut player = Player::for_test("Recall");
    player.character.state = SpawningState::Finished;
    let mut bag = PlayerInventory::for_test(40);
    let mut scroll = potion(42275, 13).clone();
    scroll.params[0] = 5;
    scroll.required_level = NonZeroU8::new(1);
    scroll.equip_requirements.up_to = NonZeroU8::new(100);
    put(&mut bag, 17, Box::leak(Box::new(scroll)), 1);
    put(&mut bag, 18, potion(9253, 13), 1);
    let entity = app.world_mut().spawn((
        Client(connection), player, bag, Health::new(100), Leveled::new(100, 100),
        MasteryKnowledge::new(&[(257, 0)]), SkillBook::new(&[]), GoldPouch::new(0), SP::new(0),
    )).id();
    let ask = |app: &mut App, slot, error| {
        app.world_mut().write_message(PlayerInputEvent::new(entity, RecallRequest { slot }));
        app.update();
        assert_eq!(peer.sent().unwrap().as_packet::<RecallReply>().unwrap(), &RecallReply::Failure { error });
        assert!(peer.sent().is_none());
    };
    for raw in [0, 16, 18, 19, 145, 255] {
        ask(&mut app, raw, recall_codes::UNAVAILABLE);
    }
    ask(&mut app, 17, recall_codes::NOTHING_TO_RESET);
    app.world_mut().entity_mut(entity).insert(Leveled::new(101, 101));
    ask(&mut app, 17, recall_codes::UNAVAILABLE);
    app.world_mut().entity_mut(entity).insert((Leveled::new(100, 100), SkillBook::new(&[(10, 3)])));
    app.world_mut().get_mut::<PlayerInventory>(entity).unwrap().exchange_held = true;
    ask(&mut app, 17, recall_codes::BUSY);
    assert!(app.world().get::<SkillBook>(entity).unwrap().knows_rank(10, 3));
    assert!(recall_scroll(app.world().get::<PlayerInventory>(entity).unwrap(), 17, 100));
}

#[test]
fn potions_come_from_the_first_stacks_and_only_from_the_named_item() {
    let mut bag = PlayerInventory::for_test(40);
    put(&mut bag, 17, potion(35257, 0), 1);
    put(&mut bag, 20, potion(3828, 0), 2);
    put(&mut bag, 18, potion(3828, 0), 1);
    put(&mut bag, 19, potion(24440, 0), 50);
    let amount = |draft: &Draft, raw| {
        draft.inventory.get_item_at(draft.inventory.slot_from_raw(raw).unwrap()).map(Item::stack_size)
    };
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    take_potions(&mut draft, 3828, 2).unwrap();
    assert_eq!([18, 19, 20].map(|raw| amount(&draft, raw)), [None, Some(50), Some(1)]);
    assert_eq!(amount(&draft, 17), Some(1));
    let mut premium = Draft::new(&bag, GoldPouch::new(0));
    take_potions(&mut premium, 35257, 1).unwrap();
    assert_eq!([17, 18].map(|raw| amount(&premium, raw)), [None, Some(1)]);
    // The rest of a stack is an amount. As a gained item the chat of the
    // client reads "-1 pieces gained".
    assert_eq!(draft.debits.len(), 1);
    assert_eq!(draft.amounts, [silkroad_protocol::companions::BagItemUpdate::amount(20, 1)]);
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    assert_eq!(take_potions(&mut draft, 3828, 4), Err(codes::NOT_ENOUGH_POTIONS));
    // The client may name anything. Another item never counts as a potion.
    put(&mut bag, 21, potion(77, 0), 9);
    put(&mut bag, 22, potion(41619, 1), 9);
    for id in [77, 41619] {
        let mut draft = Draft::new(&bag, GoldPouch::new(0));
        assert_eq!(take_potions(&mut draft, id, 1), Err(codes::NOT_ENOUGH_POTIONS));
    }
}

#[test]
fn the_quest_potion_costs_a_fifth_of_the_points_and_gold_for_each_rank() {
    // Level 80 has 305 in the first gold column of levelgold.txt.
    // 305 / 0.8 * 80 * (m / 10 + 1): 30500 * 1.8 and 30500 * 1.5.
    assert_eq!(fee(305, &[8]), 54_900);
    assert_eq!(fee(305, &[5, 8]), 54_900 + 45_750);
    assert_eq!(fee(305, &[]), 0);
    let data = skills();
    let (mut progress, _, count) = plan(&[(10, 3)], 103, 1, &[]).unwrap();
    // The later stage 104 is no rank of its own.
    assert_eq!(removed_levels(&progress, count, data.iter()), [5, 8]);
    keep_a_fifth(&mut progress);
    assert_eq!(progress, Progress::Skill { group: 10, from: 3, to: 1, refund: 256, sp: 1256 });
    let mut mastery = Progress::Mastery { mastery: 257, to: 7, refund: 9, sp: 100 };
    assert_eq!(removed_levels(&mastery, 3, data.iter()), [7, 8, 9]);
    keep_a_fifth(&mut mastery);
    // 1.8 points are lost. The part after the point is dropped.
    assert_eq!(mastery, Progress::Mastery { mastery: 257, to: 7, refund: 8, sp: 99 });
}

fn quest_potion(kind: u8) -> &'static RefItemData {
    let mut row = vec!["0".to_owned(); 160];
    for (column, value) in [(0, 1), (1, QUEST_POTION), (9, 3), (10, 3), (11, kind.into()), (57, 5), (58, 2)] {
        row[column] = value.to_string();
    }
    row[2] = "ITEM_TEST".into();
    Box::leak(Box::new(row.join("\t").parse().unwrap()))
}

/// Each 7046 gets one B046. Only a successful reply is followed by 3204.
fn click(app: &mut App, player: Entity, peer: &skrillax_server::DetachedPeer) -> bool {
    app.world_mut().entity_mut(player).insert(WindowWanted);
    app.update();
    let packet = peer.sent().expect("every click gets an answer");
    let opened = match packet.as_packet::<NpcTalkResponse>().expect("B046 must come first") {
        NpcTalkResponse::Success { option } => {
            assert_eq!(*option, silkroad_protocol::world::NPC_OPTION_TALK_START);
            assert!(peer.sent().unwrap().as_packet::<OpenWithdrawal>().is_some());
            true
        },
        NpcTalkResponse::Failure { .. } => false,
    };
    assert!(peer.sent().is_none(), "unexpected extra NPC response");
    opened
}

fn window_app() -> App {
    let mut app = App::new();
    app.add_systems(Update, (note_potions, open_window).chain());
    app
}

fn change(app: &mut App, player: Entity, change: fn(&mut Commands, Entity)) {
    change(&mut app.world_mut().commands(), player);
    app.world_mut().flush();
}

#[test]
fn merchant_withdrawal_acknowledges_dialogue_and_reopens_only_after_close() {
    use crate::chat::fixture::join;
    let mut app = window_app();
    let (player, peer) = join(&mut app, 1, "Buyer");
    app.world_mut().entity_mut(player).insert(PlayerInventory::for_test(40));
    assert!(!click(&mut app, player, &peer), "no quest potion");
    let mut bag = PlayerInventory::for_test(40);
    put(&mut bag, 20, quest_potion(9), 1);
    app.world_mut().entity_mut(player).insert(bag);
    change(&mut app, player, ClientWindows::dialogue_shown);
    assert!(click(&mut app, player, &peer));
    assert!(!click(&mut app, player, &peer), "the window is open");
    // Its own closing sends 704B. The answer finds no dialogue and destroys the window.
    change(&mut app, player, ClientWindows::closed);
    assert!(click(&mut app, player, &peer));
    // With a new dialogue over the window, the first B04B closes only the dialogue.
    change(&mut app, player, ClientWindows::dialogue_shown);
    assert!(!click(&mut app, player, &peer));
    change(&mut app, player, ClientWindows::closed);
    assert!(!click(&mut app, player, &peer));
    // A shop or the storage closes before both.
    change(&mut app, player, ClientWindows::trade_shown);
    change(&mut app, player, ClientWindows::closed);
    assert!(!click(&mut app, player, &peer));
    change(&mut app, player, ClientWindows::closed);
    assert!(click(&mut app, player, &peer));
}

#[test]
fn a_player_who_had_a_restoration_potion_gets_no_window_from_the_merchant() {
    use crate::chat::fixture::join;
    let mut app = window_app();
    let (player, peer) = join(&mut app, 1, "Buyer");
    let bag = || {
        let mut bag = PlayerInventory::for_test(40);
        put(&mut bag, 20, quest_potion(9), 1);
        bag
    };
    let mut both = bag();
    put(&mut both, 21, potion(3828, 0), 1);
    app.world_mut().entity_mut(player).insert(both);
    assert!(!click(&mut app, player, &peer), "the potion may have opened the window");
    app.world_mut().entity_mut(player).insert(bag());
    change(&mut app, player, ClientWindows::closed);
    assert!(!click(&mut app, player, &peer), "the window may still be open");
}

#[test]
fn the_second_required_level_counts_when_the_first_is_zero() {
    let mut data = vec![skill(101, 10, 1, 1, 0), skill(102, 10, 2, 20, 5), skill(103, 10, 3, 300, 0)];
    data[0].second_mastery_level = NonZeroU8::new(4);
    data[1].second_mastery_level = NonZeroU8::new(9);
    let progress = Progress::Skill { group: 10, from: 3, to: 0, refund: 0, sp: 0 };
    assert_eq!(removed_levels(&progress, 3, data.iter()), [4, 5], "without any level a rank is free");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_player_skills_can_be_taken_back_completely() {
    let data = crate::world::packed_test_skills();
    let later = crate::agent::chain::follow_ups(data.iter());
    let mut highest = std::collections::HashMap::<u32, &RefSkillData>::new();
    for skill in data.iter().filter(|s| learnable(s) && s.sp > 0 && matches!(s.mastery.unwrap().get(), 257..=259 | 276 | 277 | 513..=518)) {
        let best = highest.entry(skill.group).or_insert(skill);
        if skill.level > best.level {
            *best = skill;
        }
    }
    assert!(highest.len() > 100);
    let refused: Vec<_> = highest
        .values()
        .filter(|top| {
            let book = SkillBook::new(&[(top.group, top.level)]);
            plan_skill(&book, 0, top.ref_id, 0, &[], |id| later.contains(&id), || data.iter()).is_err()
        })
        .map(|top| (top.ref_id, top.id.as_str(), top.level))
        .collect();
    assert_eq!(refused, [], "{} of {}", refused.len(), highest.len());
    let book = SkillBook::new(&highest.values().map(|top| (top.group, top.level)).collect::<Vec<_>>());
    let all = plan_reset(&book, &MasteryKnowledge::new(&[]), 0, &[], |id| later.contains(&id), |_| None, data.iter());
    assert!(matches!(all, Ok(Progress::Reset { skills, .. }) if skills.len() == highest.len()));
}
