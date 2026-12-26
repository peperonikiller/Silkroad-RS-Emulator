//! The quests for the berserk level, played with the harness of the other quests. The Test Arena
//! itself is in instance/trial_tests.rs.
use super::*;
use crate::event::SpawnMonster;
use crate::game::ground::{Plant, Sprung};
use crate::game::hwan::BerserkLevel;
use crate::game::instance::{EnterTrial, TrialSurvived};
use silkroad_data::skilldata::RefSkillData;
use silkroad_definitions::Region;
use silkroad_protocol::inventory::ItemUseRequest;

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
        .add_systems(
            Update,
            (credit_survivors, drop_supplies, spring_traps, use_item, follow_up, send_away).chain().after(credit_deeds),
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
    fn drain<M: Message>(&mut self) -> Vec<M> {
        self.app.world_mut().resource_mut::<Messages<M>>().drain().collect()
    }

    fn wait(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
    }

    fn stand(&mut self, region: (u8, u8), x: f32, z: f32) {
        let place = LocalPosition(Region::from_xy(region.0, region.1), Vector3::new(x, 0., z)).to_global();
        self.app.world_mut().entity_mut(self.player).insert(Position::new(place, silkroad_game_base::Heading(0.)));
    }

    fn has(&self, id: u32) -> u16 {
        self.stored.bag.values().filter(|held| held.0 == id).map(|held| held.1).sum()
    }

    /// Whether this use has to be stored.
    fn use_up(&mut self, id: u32) -> bool {
        self.wait(120);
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
        for _ in 0..3 {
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

    fn aim_at(&mut self, monster: u32) {
        self.next_id += 1;
        let object = GameEntity { unique_id: self.next_id, ref_id: monster };
        let rarity = EntityRarityType::Normal.into();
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
    assert!((346..=373).chain([659, 663]).all(|id| !open(&rules, id)));
}
