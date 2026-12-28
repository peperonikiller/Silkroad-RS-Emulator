//! The quests for the berserk level, played with the harness of the other quests. The Test Arena
//! itself is in instance/trial_tests.rs.
use super::*;
use crate::comp::monster::SpawnedBy;
use crate::comp::pos::Copied;
use crate::event::SpawnMonster;
use crate::game::gathering::{self, Gathered, Gathering, Pace};
use crate::game::ground::{Plant, Sprung};
use crate::game::hwan::BerserkLevel;
use crate::game::instance::{EnterTrial, FoeFell, TrialSurvived};
use silkroad_data::skilldata::RefSkillData;
use silkroad_definitions::Region;
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::quest::{CancelGathering, GatheringStarted, GatheringStopped};

#[path = "gathering_tests.rs"]
mod bar;

pub(super) fn register(app: &mut App) {
    app.init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<crate::event::DamageReceiveEvent>()
        .add_message::<SpawnMonster>()
        .add_message::<Plant>()
        .add_message::<Sprung>()
        .add_message::<EnterTrial>()
        .add_message::<TrialSurvived>()
        .add_message::<FoeFell>()
        .add_message::<Gathered>()
        .add_message::<PlayerInputEvent<CancelGathering>>()
        .add_systems(
            Update,
            (credit_survivors, credit_fights, drop_supplies, spring_traps, gathering::cancel, gathering::watch, use_item, follow_up, send_away).chain().after(credit_deeds),
        );
}

/// What this quest wants to be called by its name in the texts.
const CAPTAINS: [(u32, u32); 4] = [(346, 23473), (354, 23479), (360, 23477), (368, 23482)];
const GHOSTS: [(u32, u32); 4] = [(352, 23476), (358, 23481), (366, 23476), (372, 23481)];

fn skill(id: u32) -> &'static RefSkillData {
    let mut skill = crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, vec![]);
    skill.ref_id = id;
    Box::leak(Box::new(skill))
}

impl Game {
    pub(super) fn drain<M: Message>(&mut self) -> Vec<M> {
        self.app.world_mut().resource_mut::<Messages<M>>().drain().collect()
    }

    pub(super) fn wait(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
    }

    pub(super) fn stand(&mut self, region: (u8, u8), x: f32, z: f32) {
        let place = LocalPosition(Region::from_xy(region.0, region.1), Vector3::new(x, 0., z)).to_global();
        self.app.world_mut().entity_mut(self.player).insert(Position::new(place, silkroad_game_base::Heading(0.)));
    }

    pub(super) fn has(&self, id: u32) -> u16 {
        self.stored.bag.values().filter(|held| held.0 == id).map(|held| held.1).sum()
    }

    /// Whether this use has to be stored.
    pub(super) fn use_up(&mut self, id: u32) -> bool {
        self.wait(120);
        self.use_up_at_once(id)
    }

    fn use_up_at_once(&mut self, id: u32) -> bool {
        let slot = *self.stored.bag.iter().find(|(_, held)| held.0 == id).expect("the item is in the bag").0;
        let type_id = quest_item(id, 1).unwrap().reference.common.type_id.to_packed_le_bytes();
        self.send(ItemUseRequest { slot, type_id, extra: vec![] });
        self.open_writes() > 0
    }

    /// Goes through the pages of the giver. Returns the quests whose trial is entered.
    fn enter_trial(&mut self, id: u32) -> Vec<u32> {
        let giver = self.rule(id).definition.giver;
        self.drain::<EnterTrial>();
        self.talk_about(giver, id);
        assert_eq!(self.offered(), Some(QuestTransition::Exchange), "{id}");
        self.step_through();
        while self.open_writes() > 0 {
            self.answer(false);
        }
        self.app.update();
        self.drain::<EnterTrial>().into_iter().map(|entry| entry.quest).collect()
    }

    pub(super) fn step_through(&mut self) {
        for _ in 0..20 {
            if self.page().is_some_and(|page| page.starts_with("Steps")) {
                self.choose(FIRST_CHOICE);
            }
        }
    }

    /// Plays what only these quests ask for.
    pub(super) fn feat(&mut self, id: u32) {
        let named = |list: [(u32, u32); 4]| list.iter().find(|(quest, _)| *quest == id).map(|&(_, monster)| monster);
        if let Some(monster) = named(CAPTAINS).or(named(GHOSTS)) {
            assert_eq!(self.enter_trial(id), [id]);
            self.kill(monster);
            return;
        }
        match id {
            131 | 265 | 298 => {
                self.capture(id);
                return;
            },
            140 => {
                self.rarities = vec![EntityRarityType::Champion.into()];
                self.kill(3874);
                assert_eq!(self.has(5940), 0, "only giants have it");
                self.rarities = vec![EntityRarityType::Giant.into()];
                // From the Brain Peak to the Tail Peak.
                let peaks = [((116, 94), 954., 1824.), ((107, 95), 1087., 341.), ((112, 93), 90., 179.), ((113, 91), 1895., 146.),
                    ((109, 90), 1421., 3.), ((116, 87), 877., 83.), ((107, 87), 846., 227.)];
                for (n, (region, x, z)) in peaks.into_iter().enumerate() {
                    let mut tries = 0;
                    while self.has(5933 + n as u32) == 0 {
                        self.stand((10, 10), 0., 0.);
                        while self.has(5940) < 2 {
                            self.kill(3874);
                        }
                        assert!(!self.use_up(5940), "not here");
                        let (region, x, z) = if tries == 0 && n < 6 { peaks[n + 1] } else { (region, x, z) };
                        self.stand(region, x, z);
                        if tries == 0 && n < 6 {
                            assert!(!self.use_up(5940), "the order of the peaks counts");
                        } else {
                            assert!(self.use_up(5940));
                            self.answer(false);
                        }
                        tries += 1;
                        assert!(tries < 500);
                    }
                    assert_eq!(self.stored.rows[&id].objective_counts.iter().sum::<u16>() as usize, n + 1);
                    if n == 3 {
                        self.relog();
                    }
                }
            },
            // The scene is played in instance/scene_tests.rs.
            304 | 310 => {
                assert_eq!(self.enter_trial(id), [id]);
                self.foe_falls(id, 0);
            },
            308 => {
                self.foe_falls(id, 0);
            },
            311 => {
                assert_eq!(self.enter_trial(id), [id]);
                for n in 0..3 {
                    assert_eq!(self.has(10579), 0);
                    self.foe_falls(id, n);
                }
                assert_eq!(self.has(10579), 1);
            },
            141 | 294 => {
                assert_eq!(self.enter_trial(id), [id]);
                if id == 141 {
                    self.foe_falls(id, 0);
                    return;
                }
                self.foe_falls(id, 0);
                self.foe_falls(id, 1);
                // The next fight begins with the first foe again.
                self.relog();
                assert_eq!(self.enter_trial(id), [id]);
                for (n, count) in [(0, 2), (1, 2), (2, 3), (3, 4)] {
                    self.foe_falls(id, n);
                    assert_eq!(self.stored.rows[&id].objective_counts.first(), Some(&count), "{id}");
                }
            },
            276 | 287 => {
                let (lure, before, after, each) = if id == 276 { (10544, 10542, 10543, 0) } else { (10561, 10558, 10559, 1) };
                assert!(!self.use_up(lure));
                assert!(self.drain::<EnterTrial>().is_empty(), "not here");
                if id == 276 { self.stand((7, 128), 60., 5500.) } else { self.stand((5, 128), 300., -300.) }
                assert!(!self.use_up(lure), "it is not used up");
                assert_eq!(self.drain::<EnterTrial>().into_iter().map(|entry| entry.quest).collect::<Vec<_>>(), [id]);
                let all = self.has(before);
                for n in 0..3 {
                    self.foe_falls(id, n);
                    assert_eq!(self.has(after), each * (u16::from(n) + 1), "{id}");
                }
                self.relog();
                assert_eq!(self.state(id), Some(QuestState::Hunting));
                self.foe_falls(id, 3);
                assert_eq!((self.has(before), self.has(after)), (0, all), "{id}");
            },
            286 => {
                for tries in 0.. {
                    if self.state(id) != Some(QuestState::Hunting) {
                        break;
                    }
                    assert!(tries < 500);
                    if self.has(10556) == 0 {
                        self.stored.rows.get_mut(&id).unwrap().supplied_day = None;
                        self.relog();
                        self.app.update();
                        self.talk_about(2008, id);
                        self.step_through();
                        self.answer(false);
                        assert_eq!(self.has(10556), 20);
                    }
                    let left = self.has(10556);
                    self.stand((7, 128), 0., 0.);
                    assert!(!self.use_up(10556), "only on the third and fourth level");
                    self.stand((if tries % 2 == 0 { 5 } else { 4 }, 128), 500., 500.);
                    assert!(self.use_up(10556));
                    self.answer(false);
                    assert_eq!(self.has(10556), left - 1, "each works once");
                    assert_eq!(self.stored.rows[&id].objective_counts.first().copied().unwrap_or(0), self.has(10557));
                }
                assert_eq!(self.has(10557), 10);
            },
            418 => {
                assert!(!self.use_up(24638), "not here");
                self.stand((148, 105), 1403., 1800.);
                assert!(self.use_up(24638));
                self.answer(false);
                assert_eq!(self.has(24638), 0);
            },
            349 | 363 => {
                assert!(!self.use_up(23329), "the bell is not used up");
                assert!(self.drain::<SpawnMonster>().is_empty(), "not here");
                if id == 349 { self.stand((172, 94), 60., 200.) } else { self.stand((71, 103), 60., 700.) }
                assert!(!self.use_up(23329));
                assert_eq!(self.drain::<SpawnMonster>().iter().map(|order| order.ref_id).collect::<Vec<_>>(), [23475]);
                self.kill(23475);
            },
            351 | 365 => {
                let mut tries = 0;
                while self.state(id) == Some(QuestState::Hunting) {
                    if self.has(23334) == 0 {
                        self.talk_about(self.rule(id).definition.giver, id);
                        self.step_through();
                        self.answer(false);
                        assert_eq!(self.has(23334), 10);
                    }
                    assert!(self.use_up(23334));
                    self.answer(false);
                    self.spring(30608, 3809, true);
                    while self.open_writes() > 0 {
                        self.answer(false);
                    }
                    tries += 1;
                    assert!(tries < 500);
                }
                assert_eq!(self.has(23331), 1);
            },
            356 | 370 => {
                self.kill(3867);
                assert_eq!(self.has(23340), 1);
                self.kill(3866);
                assert_eq!(self.has(23340), 1, "one is enough");
                assert!(!self.use_up(23340), "no target");
                let (wrong, right) = if id == 356 { (5862, 1943) } else { (1943, 5862) };
                self.aim_at(wrong);
                assert!(!self.use_up(23340));
                self.aim_at(right);
                assert!(self.use_up(23340));
                self.answer(false);
                assert_eq!((self.has(23340), self.has(23341)), (0, 1));
            },
            357 | 371 => {
                let mut tries = 0;
                while self.state(id) == Some(QuestState::Hunting) {
                    while self.has(23342) < 3 {
                        self.stand((10, 10), 0., 0.);
                        self.kill(if tries % 2 == 0 { 2111 } else { 2112 });
                    }
                    assert!(!self.use_up(23342), "not here");
                    if id == 357 { self.stand((157, 101), 700., 1300.) } else { self.stand((98, 101), 1600., 300.) }
                    assert!(self.use_up(23342));
                    self.answer(false);
                    tries += 1;
                    assert!(tries < 500);
                }
                assert_eq!(self.has(23343), 1);
            },
            _ => panic!("{id} has nothing special"),
        }
        // Back to the people of the town.
        self.app.world_mut().entity_mut(self.player).insert(place(1000.0));
    }

    /// What `instance/vault.rs` says to everybody in the fight.
    pub(super) fn foe_falls(&mut self, quest: u32, number: u8) {
        let player = self.player;
        self.app.world_mut().write_message(FoeFell { player, quest, number });
        self.app.update();
        while self.open_writes() > 0 {
            self.answer(false);
        }
    }

    pub(super) fn aim_at(&mut self, monster: u32) {
        self.next_id += 1;
        let object = GameEntity { unique_id: self.next_id, ref_id: monster };
        let rarity = silkroad_definitions::rarity::EntityRarityType::Normal.into();
        let stands = *self.app.world().get::<Position>(self.player).unwrap();
        let target = self.app.world_mut().spawn((Monster { target: None, rarity }, object, stands, Health::new(100))).id();
        self.app.world_mut().entity_mut(self.player).insert(Target::for_test(target));
    }

    fn spring(&mut self, trap: u32, monster: u32, first: bool) -> Entity {
        self.aim_at(monster);
        let victim = self.player::<Target, _>(Target::entity);
        let world = self.app.world_mut();
        let planter = EntityReference(self.player, *world.get::<GameEntity>(self.player).unwrap());
        let victim = EntityReference(victim, *world.get::<GameEntity>(victim).unwrap());
        world.write_message(Sprung { planter, victim, skill: skill(trap), first });
        self.app.update();
        victim.0
    }

    fn close(&mut self) {
        self.app.world_mut().resource_mut::<StarterQuests>().close_test_arena();
    }

    fn level(&self) -> u8 {
        self.player::<BerserkLevel, _>(|level| level.0)
    }
}

fn start(id: u32) -> Game {
    let mut game = game(&(346..=373).chain(643..=666).collect::<Vec<_>>());
    let rule = more::rules().find(|rule| rule.id == id).unwrap();
    game.join(id, rule.race.unwrap_or(Race::Chinese));
    for &previous in rule.previous {
        game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
    }
    game.relog();
    game.accept(id, false);
    game
}

#[test]
fn both_peoples_go_from_the_first_test_to_the_fourth_level() {
    for (race, first, last) in [(Race::Chinese, 346..=359, 659..=662), (Race::European, 360..=373, 663..=666)] {
        let mut game = game(&(346..=373).chain(643..=666).collect::<Vec<_>>());
        game.join(1, race);
        let mut levels = Vec::new();
        for id in first.chain(last) {
            // Nothing after it is open.
            let next = id + 1;
            if next != 374 && next != 663 && next != 667 && id != 659 && id != 663 && ![660, 661, 662, 664, 665, 666].contains(&id) {
                game.talk(game.rule(next).definition.giver);
                assert!(!game.page().unwrap_or_default().contains(&next.to_string()), "{next} is open before {id}");
            }
            if (660..=662).contains(&id) || (664..=666).contains(&id) {
                // The chain through the tomb is played in the other tests.
                for &previous in game.rule(id).definition.previous {
                    game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
                }
                game.relog();
            }
            game.accept(id, false);
            if !game.rule(id).delivery() {
                game.fulfil(id);
            }
            let receiver = game.rule(id).definition.turn_in;
            game.turn_in(id, receiver);
            game.save();
            levels.push(game.level());
            game.relog();
            assert_eq!(game.level(), *levels.last().unwrap(), "{id} after a new login");
        }
        assert_eq!(levels, [0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 2, 2, 3, 3, 4]);
    }
}

#[test]
fn a_level_never_falls_and_everybody_near_hears_of_it() {
    let mut game = start(353);
    game.stored.level = 3;
    game.relog();
    let receiver = game.rule(353).definition.turn_in;
    game.turn_in(353, receiver);
    game.app.update();
    assert_eq!((game.level(), game.stored.level), (3, 3));
    let news = |game: &mut Game| {
        let updates = game.app.world_mut().resource_mut::<crate::sync::SynchronizationCollector>().collect_updates();
        // Once for the player and once for the others.
        updates.iter().filter(|update| format!("{update:?}").matches("BerserkLevelUpdate(").count() == 2).count()
    };
    assert_eq!(news(&mut game), 0);
    let mut game = start(359);
    let receiver = game.rule(359).definition.turn_in;
    game.turn_in(359, receiver);
    game.app.update();
    assert_eq!((game.level(), news(&mut game)), (2, 1));
}

#[test]
fn the_pill_takes_two_pages_and_can_wait() {
    let mut game = start(353);
    let receiver = game.rule(353).definition.turn_in;
    game.talk_about(receiver, 353);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.offered()), (0, Some(QuestTransition::Complete)));
    // There is no second answer.
    game.choose(SECOND_CHOICE);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.page(), game.level()), (0, None, 0));
    // The window for rewards cannot skip the pages.
    game.talk_about(receiver, 353);
    game.send(SelectQuestReward { quest: 353, choices: vec![] });
    assert_eq!(game.open_writes(), 0);
    game.turn_in(353, receiver);
    assert_eq!(game.level(), 1);
}

#[test]
fn who_survives_has_passed_and_who_fails_hears_other_words() {
    let mut game = start(354);
    assert_eq!(game.enter_trial(354), [354]);
    assert_eq!(game.has(23339), 10);
    game.app.world_mut().get_mut::<QuestSession>(game.player).unwrap().trial_failed(354);
    // Some traps are gone. The giver fills them up.
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == 23339).unwrap().0;
    game.stored.bag.insert(slot, (23339, 4));
    game.app.world_mut().despawn(game.player);
    game.enter(354, Race::Chinese);
    assert_eq!(game.enter_trial(354), [354]);
    assert_eq!(game.has(23339), 10);
    game.app.world_mut().get_mut::<QuestSession>(game.player).unwrap().trial_failed(354);
    game.talk_about(2019, 354);
    assert!(game.page().unwrap().contains("(7, 8), (9, 5)"), "{:?}", game.page());
    let player = game.player;
    for quest in [346, 354, 354] {
        game.app.world_mut().write_message(TrialSurvived { player, quest });
    }
    game.app.update();
    while game.open_writes() > 0 {
        game.answer(false);
    }
    assert_eq!((game.state(354), game.state(346)), (Some(QuestState::Ready), None));
    game.turn_in(354, 2019);
    assert_eq!(game.has(23339), 0);
}

#[test]
fn the_way_into_the_arena_needs_room_for_the_kit() {
    let mut game = start(352);
    for slot in 17..109 {
        game.stored.bag.entry(slot).or_insert((1, 250));
    }
    game.relog();
    game.talk_about(2017, 352);
    game.step_through();
    assert_eq!((game.open_writes(), game.page().as_deref()), (0, Some("Message")));
    game.app.update();
    assert!(game.drain::<EnterTrial>().is_empty());
}

#[test]
fn giving_up_takes_the_tools_back() {
    for (id, tool) in [(349, 23329), (351, 23334), (354, 23339), (356, 23340), (357, 23342), (358, 23344)] {
        let mut game = start(id);
        match id {
            354 | 358 => assert_eq!(game.enter_trial(id), [id]),
            356 => game.kill(3867),
            357 => game.kill(2111),
            _ => {},
        }
        assert!(game.has(tool) > 0, "{id}");
        game.send(AbandonQuest { id });
        assert_eq!(game.answer(false), QuestWriteResult::Abandoned(None), "{id}");
        assert!(game.stored.bag.is_empty(), "{id}");
    }
}

/// The quests that lead a party to a fight, ready to be fought.
fn fighting(id: u32) -> Game {
    let mut game = game(&(136..=142).chain(273..=277).chain(285..=294).collect::<Vec<_>>());
    game.join(id, Race::Chinese);
    let previous = game.rule(id).definition.previous;
    for &previous in previous {
        game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
    }
    game.relog();
    game.accept(id, false);
    game
}

#[test]
fn a_fight_counts_once_and_only_for_its_quest() {
    let mut game = fighting(287);
    game.foe_falls(294, 0);
    game.foe_falls(287, 0);
    // The same foe in a second fight.
    game.foe_falls(287, 0);
    assert_eq!((game.has(10558), game.has(10559)), (3, 1));
    // Two at once, while the first one is still being stored.
    let player = game.player;
    for number in [1, 1, 2] {
        game.app.world_mut().write_message(FoeFell { player, quest: 287, number });
    }
    game.app.update();
    assert_eq!(game.open_writes(), 1);
    while game.open_writes() > 0 {
        game.answer(false);
        game.app.update();
    }
    assert_eq!((game.has(10558), game.has(10559)), (1, 3));
    game.send(AbandonQuest { id: 287 });
    game.answer(false);
    assert!(game.stored.bag.is_empty());
}

#[test]
fn a_dead_player_gets_the_tablets_and_a_full_bag_only_delays_them() {
    let mut game = fighting(276);
    game.app.world_mut().get_mut::<Health>(game.player).unwrap().reduce(100);
    for number in 0..3 {
        game.foe_falls(276, number);
    }
    assert_eq!((game.has(10542), game.has(10543)), (1, 0), "all four of them are needed");
    // The old tablets make room for the new ones, so give them company.
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == 10542).unwrap().0;
    game.stored.bag.insert(slot, (10542, 2));
    for slot in 17..109 {
        game.stored.bag.entry(slot).or_insert((1, 250));
    }
    game.relog();
    game.foe_falls(276, 3);
    assert_eq!((game.state(276), game.has(10543)), (Some(QuestState::Hunting), 0));
    let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(game.player).unwrap();
    let slot = bag.slot_from_raw(30).unwrap();
    bag.take_from_slot(slot, 250).unwrap();
    bag.take_final_slots();
    game.stored.bag.remove(&30);
    game.app.update();
    game.answer(false);
    assert_eq!((game.state(276), game.has(10543)), (Some(QuestState::Ready), 1));
}

#[test]
fn without_quest_fights_nobody_begins() {
    let mut game = fighting(294);
    game.app.world_mut().resource_mut::<StarterQuests>().close_quest_fights();
    game.drain::<EnterTrial>();
    game.talk_about(2019, 294);
    game.step_through();
    game.app.update();
    assert!(game.drain::<EnterTrial>().is_empty());
    game.send(AbandonQuest { id: 294 });
    game.answer(false);
    // The general has other quests to talk about.
    game.talk_about(2019, 294);
    assert!(!game.page().is_some_and(|page| page.contains("294")), "{:?}", game.page());
}

#[test]
fn a_tool_without_its_quest_does_nothing() {
    let mut game = start(349);
    game.stored.bag.insert(30, (23342, 5));
    game.relog();
    game.stand((157, 101), 700., 1300.);
    assert!(!game.use_up(23342));
    // Twice at once is once.
    game.stand((172, 94), 0., 120.);
    game.use_up(23329);
    let type_id = quest_item(23329, 1).unwrap().reference.common.type_id.to_packed_le_bytes();
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == 23329).unwrap().0;
    game.send(ItemUseRequest { slot, type_id, extra: vec![] });
    assert_eq!(game.drain::<SpawnMonster>().len(), 1);
    // The word of another item.
    game.wait(120);
    game.send(ItemUseRequest { slot, type_id: [0xEC, 0, 0, 0], extra: vec![] });
    assert!(game.drain::<SpawnMonster>().is_empty());
}

#[test]
fn a_trap_of_eradication_kills_a_surgeon_and_hurts_a_captain() {
    let mut game = start(354);
    for (monster, first, expected) in [(23479, true, 5), (23480, false, 100)] {
        game.spring(30609, monster, first);
        let hits = game.drain::<crate::event::DamageReceiveEvent>();
        assert_eq!(hits.iter().map(|hit| hit.hits[0].amount).collect::<Vec<_>>(), [expected]);
    }
    // Only for the quest that the trap belongs to.
    game.spring(30608, 3809, true);
    assert_eq!((game.open_writes(), game.drain::<crate::event::DamageReceiveEvent>().len()), (0, 0));
}

#[test]
fn without_the_test_arena_nothing_begins() {
    let mut rules = StarterQuests(more::rules().map(stand_in_quest).collect());
    let journal = QuestJournal::default();
    let open = |rules: &StarterQuests, id: u32| {
        rules.by_id(id).is_some_and(|quest| quest.definition.unlocked(&journal))
    };
    assert!(open(&rules, 346) && open(&rules, 360) && !open(&rules, 659));
    rules.close_test_arena();
    for quest in &rules.0 {
        let berserk = (346..=373).contains(&quest.id());
        assert_eq!(quest.can_offer(LEVEL), !berserk, "{}", quest.id());
    }
    assert!([659, 663].iter().all(|&id| !open(&rules, id)));
    let mut game = game(&(346..=373).collect::<Vec<_>>());
    game.join(1, Race::Chinese);
    game.close();
    game.talk(game.rule(346).definition.giver);
    assert!(!game.page().unwrap_or_default().contains("346"));
}

#[test]
fn a_quest_that_was_taken_before_the_arena_closed_can_be_given_up_or_finished() {
    let books = |game: &Game| {
        let journal = QuestJournal::for_test(game.stored.rows.values().next_back().unwrap().clone());
        game.app.world().resource::<StarterQuests>().active(&journal).len()
    };
    let mut game = start(354);
    assert_eq!(game.enter_trial(354), [354]);
    game.close();
    game.relog();
    assert_eq!((books(&game), game.has(23339)), (1, 10));
    game.drain::<EnterTrial>();
    let ask = |game: &mut Game, id| {
        game.talk_about(game.rule(id).definition.giver, id);
        game.step_through();
        game.app.update();
        assert!(game.open_writes() == 0 && game.drain::<EnterTrial>().is_empty(), "no way in");
        assert_eq!(game.page(), None);
    };
    ask(&mut game, 354);
    game.send(AbandonQuest { id: 354 });
    assert_eq!(game.answer(false), QuestWriteResult::Abandoned(None));
    assert!(game.stored.bag.is_empty());
    let mut game = start(352);
    game.close();
    ask(&mut game, 352);
    assert_eq!(game.has(23335), 0, "nobody gets a charm for a closed ritual");
    // What does not need the arena goes on, up to the reward.
    let mut game = start(351);
    game.close();
    game.relog();
    assert_eq!(books(&game), 1);
    game.feat(351);
    game.turn_in(351, game.rule(351).definition.turn_in);
    assert_eq!((game.state(351), game.has(23334), game.has(23331)), (Some(QuestState::Completed), 0, 0));
}

#[test]
fn a_bell_wakes_one_ghost_at_a_time() {
    let mut game = start(349);
    let ring = |game: &mut Game| {
        game.stand((172, 94), 60., 200.);
        game.use_up(23329);
        game.drain::<SpawnMonster>()
    };
    // As the spawn system does it.
    let wake = |game: &mut Game, by: SpawnedBy| {
        let object = GameEntity { unique_id: 900, ref_id: 23475 };
        let rarity = silkroad_definitions::rarity::EntityRarityType::Normal.into();
        game.app.world_mut().spawn((Monster { target: None, rarity }, object, place(1000.0), Health::new(100), by)).id()
    };
    let orders = ring(&mut game);
    assert_eq!(orders.len(), 1);
    // The harness gives the character the number of the quest.
    let by = orders[0].spawner.unwrap_or(SpawnedBy::None);
    assert!(matches!(by, SpawnedBy::Quest(349)));
    // The pause belongs to the character and not to the login.
    game.relog();
    game.stand((172, 94), 60., 200.);
    let type_id = quest_item(23329, 1).unwrap().reference.common.type_id.to_packed_le_bytes();
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == 23329).unwrap().0;
    game.send(ItemUseRequest { slot, type_id, extra: vec![] });
    assert!(game.drain::<SpawnMonster>().is_empty());
    // Its own ghost is still there, whatever the clock says and also after a new login.
    let ghost = wake(&mut game, by);
    assert!(ring(&mut game).is_empty());
    game.relog();
    assert!(ring(&mut game).is_empty());
    game.app.world_mut().entity_mut(ghost).insert(crate::agent::state::Dead);
    // What it left lies on the ground.
    let left = game.app.world_mut().spawn(Drop {
        owner: None, owner_character: Some(349), shared_party: None, item: quest_item(23330, 1).unwrap(),
        quest_id: Some(349), trader: None, claimed: false,
    }).id();
    assert!(ring(&mut game).is_empty());
    game.app.world_mut().despawn(left);
    assert_eq!(ring(&mut game).len(), 1);
    // A ghost of somebody else is no reason.
    wake(&mut game, SpawnedBy::Quest(5));
    assert_eq!(ring(&mut game).len(), 1);
}

#[test]
fn the_traps_stay_in_the_bag_of_their_owner() {
    use crate::game::companions::tests::item as any_item;
    for id in [23334, 23339, 23454] {
        let trap = any_item(id, TypeId(3, 3, 13, 1), 1);
        assert!(is_quest_item(&trap), "{id}");
        assert!(crate::game::inventory::check_public_drop(&trap).is_err());
    }
    assert!(!is_quest_item(&any_item(23333, TypeId(3, 3, 13, 1), 1)), "other items of this kind");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_quest_traps_cannot_be_given_away() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    for feat in feats::FEATS.iter() {
        for id in feat.loose_items() {
            let item = quest_item(id, 1).unwrap();
            assert!(is_quest_item(&item), "{id}");
            // The flag that player trades and stalls ask for, that of the storages and that of the ground.
            assert!(!item.reference.standard_exchange_flags && !item.reference.can_store && !item.reference.public_drop, "{id}");
            assert_eq!(item.reference.npc_sell_price.unwrap_or(0), 0, "{id}");
        }
    }
    for (id, pause) in [(23334, 60), (23339, 10), (23454, 10), (23342, 10)] {
        let usage = feats::FEATS.iter().filter_map(|feat| feat.usage.as_ref()).find(|usage| usage.item() == id).unwrap();
        assert_eq!(usage.pause(), Duration::from_secs(pause), "{id}");
    }
}

#[test]
fn a_trap_of_eradication_is_ready_again_after_ten_seconds() {
    let mut game = start(354);
    assert_eq!(game.enter_trial(354), [354]);
    let copy = Copied::new(std::num::NonZeroU32::new(4).unwrap(), place(1000.0).position());
    let player = game.player;
    game.app.world_mut().entity_mut(player).insert(place(1000.0).inside(copy));
    assert!(game.use_up(23339));
    game.answer(false);
    let type_id = quest_item(23339, 1).unwrap().reference.common.type_id.to_packed_le_bytes();
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == 23339).unwrap().0;
    for (seconds, ready) in [(9, false), (1, true)] {
        game.wait(seconds);
        game.send(ItemUseRequest { slot, type_id, extra: vec![] });
        assert_eq!(game.open_writes() > 0, ready, "after {seconds} more");
    }
}

#[test]
fn a_caught_monster_is_out_of_the_fight_and_has_one_spirit() {
    let mut game = start(351);
    let mut caught = 0;
    for _ in 0..200 {
        let victim = game.spring(30608, 3809, true);
        if game.open_writes() == 0 {
            assert_eq!(game.app.world().get::<Health>(victim).unwrap().current_health, 100);
            continue;
        }
        caught += 1;
        // Nothing that still flies towards it finds somebody alive, so nobody is paid for a kill.
        assert!(game.app.world().get::<Health>(victim).unwrap().is_dead());
        assert!(game.app.world().get::<crate::agent::state::Dead>(victim).is_some());
        // Neither does a second trap.
        game.answer(false);
        let world = game.app.world_mut();
        let planter = EntityReference(game.player, *world.get::<GameEntity>(game.player).unwrap());
        let body = EntityReference(victim, *world.get::<GameEntity>(victim).unwrap());
        for _ in 0..20 {
            world.write_message(Sprung { planter, victim: body, skill: skill(30608), first: true });
        }
        game.app.update();
        assert_eq!(game.open_writes(), 0);
        if game.state(351) != Some(QuestState::Hunting) {
            break;
        }
    }
    assert!(caught > 0);
}

/// The turn-in stores the level in the transaction of the quest, and the next login reads it.
#[tokio::test]
#[ignore = "requires a migrated disposable loopback SILKROAD_TEST_DATABASE_URL"]
async fn the_level_is_stored_with_the_quest_and_read_at_the_next_login() {
    use silkroad_agent_persistence::{CharacterOwner, CharacterPersistence};
    let url = std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    assert!(["127.0.0.1", "localhost"].contains(&options.get_host()), "only a local throwaway database");
    let connect = || sqlx::PgPool::connect_with(options.clone());
    let pool = connect().await.unwrap();
    let name = format!("Rank{}", rand::rng().random_range(0..1_000_000_000u32));
    let user: i32 = sqlx::query_scalar("INSERT INTO users(username, password) VALUES ($1, '') RETURNING id")
        .bind(&name).fetch_one(&pool).await.unwrap();
    let id: i32 = sqlx::query_scalar(
        "INSERT INTO characters(user_id, server_id, charname, character_type, scale) VALUES ($1, 7, $2, 1907, 34) RETURNING id",
    ).bind(user).bind(&name).fetch_one(&pool).await.unwrap();
    let owner = || CharacterOwner { user_id: user, server_id: 7 };
    // A new pool stands for a server that knows nothing.
    let login = || async { CharacterPersistence::new(connect().await.unwrap()).world_join(owner(), &name).await.unwrap() };
    assert_eq!(login().await.berserk_level, 0);
    let store = CharacterPersistence::new(pool.clone());
    // The third level first. The first one afterwards takes nothing away.
    for (quest, level) in [(660, 3), (353, 3), (662, 4)] {
        let rule = more::rules().find(|rule| rule.id == quest).unwrap();
        let rule = stand_in_quest(rule);
        assert!(rule.delivery());
        let step = |action, terms| store
            .transition_quest_on(owner(), id as u32, quest, action, vec![], terms);
        let mut before = login().await.berserk_level;
        for action in [QuestTransition::AcceptDelivery, QuestTransition::Complete, QuestTransition::Complete] {
            let result = step(action, rule.terms(None, false, None)).await.unwrap();
            if action == QuestTransition::Complete && before != u8::MAX {
                assert!(matches!(&result, QuestWriteResult::Saved(row) if row.state == QuestState::Completed), "{result:?}");
                assert_eq!(login().await.berserk_level, level, "{quest}");
                before = u8::MAX;
            } else if action == QuestTransition::Complete {
                assert!(matches!(result, QuestWriteResult::Rejected), "not twice");
            } else {
                assert!(matches!(&result, QuestWriteResult::Saved(row) if row.state == QuestState::Ready), "{result:?}");
                assert_eq!(login().await.berserk_level, before, "accepting is not enough");
            }
        }
    }
    sqlx::query("DELETE FROM users WHERE id = $1").bind(user).execute(&pool).await.unwrap();
}
