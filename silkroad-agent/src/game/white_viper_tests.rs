//! The end of the White Viper story, quests 304 to 312, in order.
use super::*;
use crate::game::instance::{EnterTrial, SHINMOO};
use silkroad_protocol::quest::{EndScene, PlayScene};
use skrillax_server::DetachedPeer;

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

/// Follows Leebaek behind the house. Returns what the player gets.
fn behind_the_house() -> (Game, DetachedPeer) {
    let mut game = story(Race::Chinese);
    game.app.world_mut().resource_mut::<GameConfig>().systems.scenes = true;
    game.done(308);
    game.accept(309, false);
    let peer = game.watcher();
    game.talk_about(LEEBAEK, 309);
    game.told(&peer);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.told(&peer), ["qno_tq_baekryoung_15"]);
    (game, peer)
}

impl Game {
    fn watcher(&mut self) -> DetachedPeer {
        let (client, peer) = skrillax_server::Connection::detached();
        self.app.world_mut().entity_mut(self.player).insert(Client(client));
        peer
    }

    /// Pages, the names of films, and "end".
    fn told(&self, peer: &DetachedPeer) -> Vec<String> {
        std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
            if let Some(film) = packet.as_packet::<PlayScene>() {
                return Some(film.name.clone());
            }
            if let Some(page) = packet.as_packet::<QuestDialogue>() {
                return Some(page.text_key.clone());
            }
            packet.as_packet::<EndScene>().map(|_| "end".into())
        }).collect()
    }

    fn later(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
        self.app.update();
    }
}

const LAST_PAGE: &str = "SN_TALK_QNO_TQ_BAEKRYEONG_15_14";

#[test]
fn leebaek_shows_the_truth_and_then_the_reward() {
    for skips in [false, true] {
        let (mut game, peer) = behind_the_house();
        // An answer or a second click changes nothing.
        game.choose(FIRST_CHOICE);
        assert!(game.told(&peer).is_empty() && game.open_writes() == 0);
        if skips {
            game.send(EndScene);
        } else {
            game.later(202);
            assert!(game.told(&peer).is_empty());
            game.later(1);
        }
        assert_eq!(game.told(&peer), ["end", LAST_PAGE]);
        game.send(EndScene);
        assert!(game.told(&peer).is_empty());
        game.choose(FIRST_CHOICE);
        assert_eq!(game.open_writes(), 1);
        game.answer(false);
        assert_eq!(game.state(309), Some(QuestState::Completed));
        assert!(!game.told(&peer).contains(&"qno_tq_baekryoung_15".into()));
    }
}

#[test]
fn whoever_dies_or_leaves_during_the_truth_can_ask_again() {
    // By death, on a loading screen, and too far away.
    for way in 0..3 {
        let (mut game, peer) = behind_the_house();
        let player = game.player;
        let mut body = game.app.world_mut().entity_mut(player);
        match way {
            0 => body.get_mut::<Health>().unwrap().current_health = 0,
            1 => body.get_mut::<Player>().unwrap().character.state = SpawningState::Loading,
            _ => {
                body.insert(place(1900.0));
            },
        }
        game.later(203);
        assert_eq!(game.told(&peer), if way == 1 { vec![] } else { vec!["end"] }, "{way}");
        assert!(game.page().is_none() && game.open_writes() == 0);
        assert_eq!(game.state(309), Some(QuestState::Ready));
        let mut body = game.app.world_mut().entity_mut(player);
        body.insert((Health::new(100), place(1000.0)));
        body.get_mut::<Player>().unwrap().character.state = SpawningState::Finished;
        // The rest of it is enough in this session.
        game.talk_about(LEEBAEK, 309);
        assert_eq!(game.told(&peer).last().unwrap(), LAST_PAGE);
        game.choose(FIRST_CHOICE);
        assert_eq!(game.open_writes(), 1);
    }
    // After a new login the scene comes again.
    let (mut game, _peer) = behind_the_house();
    game.relog();
    let peer = game.watcher();
    game.talk_about(LEEBAEK, 309);
    game.told(&peer);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.told(&peer), ["qno_tq_baekryoung_15"]);
}

#[test]
fn whoever_saw_the_letter_delivered_hears_only_the_last_page() {
    let mut game = story(Race::Chinese);
    game.done(306);
    game.accept(307, false);
    let peer = game.watcher();
    game.talk_about(SHINMOO, 307);
    assert_eq!(game.told(&peer).last().unwrap(), "SN_TALK_QNO_TQ_BAEKRYEONG_13_11");
    let player = game.player;
    assert!(game.app.world_mut().get_mut::<QuestSession>(player).unwrap().sees(307));
    game.talk_about(SHINMOO, 307);
    assert_eq!(game.told(&peer).last().unwrap(), "SN_TALK_QNO_TQ_BAEKRYEONG_13_10");
    game.choose(FIRST_CHOICE);
    assert_eq!(game.open_writes(), 1);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_truth_is_as_long_as_the_server_thinks() {
    let film = pages::film(309, QuestTransition::Complete).unwrap();
    let (seconds, said) = crate::game::cutscene::script(film, "QNO_TQ_BAEKRYEONG_15");
    assert_eq!(seconds, film.seconds);
    // What the pages say is all in the scene, except the way to it.
    let pages = pages::steps(309, QuestTransition::Complete, None);
    assert!(pages[1..].iter().all(|step| said.contains(&step.0)), "{said:?}");
}
