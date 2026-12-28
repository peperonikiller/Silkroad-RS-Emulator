//! The end of the White Viper story, quests 304 to 312, in order.
use super::*;
use crate::game::instance::{EnterTrial, SHINMOO};

const WALYOUNG: u32 = 23258;
const SOCHIL: u32 = 2039;

fn story(race: Race) -> Game {
    let mut game = game(&(304..=312).collect::<Vec<_>>());
    game.join(1, race);
    game.stored.rows.insert(303, StoredQuest::new(303, QuestState::Completed));
    game.relog();
    game
}

impl Game {
    /// Asks for the way to a scene. Returns where it leads.
    fn way(&mut self, npc: u32, id: u32) -> Vec<u32> {
        self.drain::<EnterTrial>();
        self.talk_about(npc, id);
        if self.offered() != Some(QuestTransition::Exchange) {
            return vec![];
        }
        self.step_through();
        self.app.update();
        self.drain::<EnterTrial>().into_iter().map(|entry| entry.quest).collect()
    }

    fn done(&mut self, id: u32) {
        self.stored.rows.insert(id, StoredQuest::new(id, QuestState::Completed));
        self.relog();
    }
}

#[test]
fn the_story_is_played_from_the_duel_to_the_cure() {
    let people = [(304, LEEBAEK, LEEBAEK), (305, LEEBAEK, LEEBAEK), (306, LEEBAEK, LEEBAEK), (307, LEEBAEK, SHINMOO), (308, SHINMOO, SHINMOO),
        (309, LEEBAEK, LEEBAEK), (310, WALYOUNG, WALYOUNG), (311, WALYOUNG, WALYOUNG), (312, WALYOUNG, SOCHIL)];
    for (race, ring) in [(Race::Chinese, 1828), (Race::European, 14530)] {
        let mut game = story(race);
        for (id, giver, receiver) in people {
            for (later, giver, _) in people.into_iter().filter(|next| next.0 > id) {
                game.talk_about(giver, later);
                // The only quest of somebody is shown without a list.
                let shown = game.page().is_some_and(|page| page.contains(&format!("quest: {later},")));
                assert!(!shown, "{later} before {id}");
            }
            assert_eq!((game.rule(id).definition.giver, game.rule(id).definition.turn_in), (giver, receiver), "{id}");
            game.accept(id, false);
            game.relog();
            if !game.rule(id).delivery() {
                game.fulfil(id);
            }
            game.relog();
            game.turn_in(id, receiver);
            let paid = (game.stored.gold, game.stored.bag.clone());
            game.save();
            game.relog();
            game.talk_about(receiver, id);
            let again = game.page().is_some_and(|page| page.contains(&format!("quest: {id},")));
            assert!(!again || game.offered() != Some(QuestTransition::Complete), "{id}: only once");
            assert_eq!((game.stored.gold, game.stored.bag.clone()), paid);
        }
        let reward: BTreeMap<_, _> = game.stored.bag.values().copied().collect();
        assert_eq!(reward, BTreeMap::from([(10578, 5), (ring, 1)]));
    }
}

#[test]
fn leebaek_opens_the_way_until_the_escape_is_over() {
    let mut game = story(Race::Chinese);
    game.done(306);
    assert!(game.way(LEEBAEK, 307).is_empty());
    game.accept(307, false);
    assert_eq!((game.state(307), game.held(10577)), (Some(QuestState::Ready), 1));
    // Again after each failure, also after a new login.
    for _ in 0..2 {
        assert_eq!(game.way(LEEBAEK, 307), [307]);
        game.relog();
    }
    assert_eq!(game.held(10577), 1);
    game.turn_in(307, SHINMOO);
    assert_eq!(game.held(10577), 0);
    assert_eq!(game.way(LEEBAEK, 307), [307], "without the next quest");
    game.accept(308, false);
    assert_eq!(game.way(LEEBAEK, 307), [307], "after a failure");
    game.foe_falls(308, 0);
    assert_eq!(game.state(308), Some(QuestState::Ready));
    game.foe_falls(308, 0);
    assert_eq!(game.way(LEEBAEK, 307), [307], "ShinMoo has the reward");
    game.turn_in(308, SHINMOO);
    assert!(game.way(LEEBAEK, 307).is_empty());
    assert_eq!(game.open_writes(), 0);
}

#[test]
fn the_duel_can_be_tried_until_it_was_played_to_its_end() {
    let mut game = story(Race::Chinese);
    game.accept(304, false);
    for _ in 0..3 {
        assert_eq!(game.way(LEEBAEK, 304), [304]);
        game.relog();
        assert_eq!(game.state(304), Some(QuestState::Hunting));
    }
    // The end of another scene does not count.
    game.foe_falls(310, 0);
    assert_eq!(game.state(304), Some(QuestState::Hunting));
    game.foe_falls(304, 0);
    assert_eq!(game.state(304), Some(QuestState::Ready));
    assert!(game.way(LEEBAEK, 304).is_empty());
}

#[test]
fn the_blood_needs_all_three_foes_and_room_in_the_bag() {
    let mut game = story(Race::Chinese);
    game.done(310);
    game.accept(311, false);
    game.foe_falls(311, 0);
    game.foe_falls(311, 1);
    game.relog();
    assert_eq!((game.state(311), game.held(10579)), (Some(QuestState::Hunting), 0));
    game.foe_falls(311, 2);
    assert_eq!((game.state(311), game.held(10579)), (Some(QuestState::Ready), 1));
    game.turn_in(311, WALYOUNG);
    assert_eq!((game.held(10579), game.held(1828)), (0, 1));
}

#[test]
fn without_quest_fights_the_story_waits() {
    let mut game = story(Race::Chinese);
    game.accept(304, false);
    game.app.world_mut().resource_mut::<StarterQuests>().close_quest_fights();
    for id in [304, 307, 308, 310, 311] {
        assert!(game.rule(id).closed, "{id}");
    }
    assert!(game.way(LEEBAEK, 304).is_empty());
    assert_eq!(game.state(304), Some(QuestState::Hunting));
}
