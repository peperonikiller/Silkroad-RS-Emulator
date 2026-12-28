//! The weekend gifts of Event So-Ok: hours, days, limits and what happens at the end of an hour.
use super::*;
use crate::game::events::config::WeekendGiftsConfig;
use chrono::NaiveDateTime;

const SO_OK: u32 = 3861;
/// Quest, hour and scroll.
const GIFTS: [(u32, u32, u32); 4] = [(420, 11, 24640), (421, 15, 24198), (422, 19, 24641), (423, 23, 24196)];

fn at(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap()
}

fn config(text: &str) -> WeekendGiftsConfig {
    config::Config::builder()
        .add_source(config::File::from_str(text, config::FileFormat::Toml))
        .build().unwrap().try_deserialize().unwrap()
}

impl Game {
    fn look(&mut self, settings: &WeekendGiftsConfig, now: &str) {
        self.app.world_mut().resource_mut::<StarterQuests>().look_at(settings, at(now), quest_now());
    }

    /// Sets the clock, with the hours of the client.
    fn clock(&mut self, now: &str) {
        self.look(&WeekendGiftsConfig::default(), now);
    }

    fn offers(&mut self, id: u32) -> bool {
        self.talk(SO_OK);
        self.player::<QuestSession, _>(|session| match session.dialogue.as_ref().map(|dialogue| &dialogue.page) {
            Some(DialoguePage::SelectQuest { ids, .. }) => ids.contains(&id),
            Some(DialoguePage::Confirm { quest, action: QuestTransition::Accept }) => *quest == id,
            _ => false,
        })
    }

    fn take_gift(&mut self, id: u32) {
        self.accept(id, false);
        assert_eq!(self.state(id), Some(QuestState::Ready));
        self.turn_in(id, SO_OK);
    }

    fn settled(&mut self) {
        for _ in 0..3 {
            self.app.update();
            while self.open_writes() > 0 {
                self.answer(false);
            }
        }
    }
}

fn so_ok() -> Game {
    game(&GIFTS.map(|gift| gift.0))
}

// 2026-12-25 is a Friday.

#[test]
fn each_gift_has_its_hour_on_three_days() {
    let mut game = so_ok();
    for (id, hour, _) in GIFTS {
        for (day, open) in [(24, false), (25, true), (26, true), (27, true), (28, false)] {
            for (time, inside) in [
                (format!("{:02}:59:59", hour - 1), false), (format!("{hour:02}:00:00"), true), (format!("{hour:02}:59:59"), true),
            ] {
                game.clock(&format!("2026-12-{day} {time}"));
                assert_eq!(game.offers(id), open && inside, "{id} on {day} at {time}");
            }
        }
        // The hour of one gift is not that of another.
        game.clock(&format!("2026-12-25 {hour:02}:30:00"));
        for (other, ..) in GIFTS {
            assert_eq!(game.offers(other), other == id);
        }
    }
    game.clock("2026-12-26 00:00:00");
    assert!(!game.offers(423), "the last hour ends at midnight");
}

#[test]
fn a_gift_comes_once_in_its_hour_and_again_on_the_next_day() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:10:00");
    game.take_gift(420);
    assert_eq!(game.held(24640), 3);
    assert!(!game.offers(420));
    game.relog();
    assert!(!game.offers(420), "signing in again changes nothing");
    game.clock("2026-12-25 11:59:59");
    assert!(!game.offers(420));
    // The next hour has a gift of its own.
    game.clock("2026-12-25 15:00:00");
    assert!(!game.offers(420));
    game.take_gift(421);
    game.clock("2026-12-26 11:00:00");
    game.take_gift(420);
    assert_eq!((game.held(24640), game.held(24198)), (6, 3));
    // A clock that is set back gives nothing twice.
    game.clock("2026-12-25 11:30:00");
    assert!(!game.offers(420));
}

#[test]
fn two_answers_to_one_page_give_one_gift() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:10:00");
    game.accept(420, false);
    game.talk_about(SO_OK, 420);
    let player = game.player;
    for _ in 0..2 {
        game.app.world_mut().write_message(PlayerInputEvent { player, input: QuestDialogueSelection { selection: FIRST_CHOICE } });
    }
    game.app.update();
    assert_eq!(game.open_writes(), 1);
    game.answer(false);
    assert_eq!((game.open_writes(), game.held(24640)), (0, 3));
}

#[test]
fn a_full_bag_keeps_the_gift_for_later() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:10:00");
    game.accept(420, false);
    let slots: Vec<u8> = game.player::<PlayerInventory, _>(|bag| {
        (0..bag.size() as u8).filter(|&slot| matches!(bag.slot_from_raw(slot), Ok(MainInventorySlot::Bag(_)))).collect()
    });
    for slot in slots {
        game.stored.bag.insert(slot, (1, 250));
    }
    game.relog();
    game.talk_about(SO_OK, 420);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.page().as_deref()), (0, Some("Message")));
    assert_eq!(game.rule(420).line(3), "SN_QEV_CH_EVENT_KISAENG_SROR_2_D");
    assert_eq!(game.state(420), Some(QuestState::Ready));
    let slot = *game.stored.bag.keys().last().unwrap();
    game.stored.bag.remove(&slot);
    game.relog();
    game.turn_in(420, SO_OK);
    assert_eq!(game.held(24640), 3);
}

#[test]
fn whoever_signs_out_gets_the_gift_in_the_same_hour() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:10:00");
    game.accept(420, false);
    game.relog();
    game.settled();
    game.clock("2026-12-25 11:50:00");
    assert_eq!(game.state(420), Some(QuestState::Ready));
    game.turn_in(420, SO_OK);
    assert_eq!(game.held(24640), 3);
}

#[test]
fn the_gift_is_gone_with_the_end_of_its_hour() {
    // The quest ends with the hour that was open when it was taken.
    let mut game = so_ok();
    game.clock("2026-12-25 11:59:00");
    game.accept(420, false);
    let left = game.stored.rows[&420].due_at.unwrap() - quest_now();
    assert!((58..=60).contains(&left), "{left}");
    // The page is open while the hour ends.
    game.talk_about(SO_OK, 420);
    assert_eq!(game.offered(), Some(QuestTransition::Complete));
    game.clock("2026-12-25 12:00:00");
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.held(24640)), (0, 0));
    game.stored.rows.get_mut(&420).unwrap().due_at = Some(quest_now() - 1);
    game.relog();
    game.settled();
    assert_eq!((game.state(420), game.held(24640)), (None, 0));
    // It does not cost the gift of the next day, also after a day away.
    game.clock("2026-12-26 11:00:00");
    game.accept(420, false);
    game.stored.rows.get_mut(&420).unwrap().due_at = Some(quest_now() - 80_000);
    game.relog();
    game.clock("2026-12-27 11:00:00");
    game.settled();
    assert_eq!(game.state(420), None);
    game.take_gift(420);
    assert_eq!(game.held(24640), 3);
}

#[test]
fn an_offer_that_stays_open_after_the_hour_is_refused() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:59:59");
    game.talk_about(SO_OK, 420);
    assert_eq!(game.offered(), Some(QuestTransition::Accept));
    game.clock("2026-12-25 12:00:00");
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.state(420)), (0, None));
}

#[test]
fn two_characters_at_once_both_get_theirs() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:10:00");
    let swap = |game: &mut Game, (player, stored): &mut (Entity, Stored)| {
        std::mem::swap(&mut game.player, player);
        std::mem::swap(&mut game.stored, stored);
    };
    let mut other = (game.player, std::mem::take(&mut game.stored));
    game.stored = Stored { gold: GOLD, ..Stored::default() };
    game.enter(2, Race::European);
    game.talk_about(SO_OK, 420);
    game.choose(FIRST_CHOICE);
    swap(&mut game, &mut other);
    game.talk_about(SO_OK, 420);
    game.choose(FIRST_CHOICE);
    // Both writes are open now, and both are stored.
    for _ in 0..2 {
        assert_eq!(game.open_writes(), 1);
        game.answer(false);
        swap(&mut game, &mut other);
    }
    for _ in 0..2 {
        game.turn_in(420, SO_OK);
        assert_eq!(game.held(24640), 3);
        assert!(!game.offers(420));
        swap(&mut game, &mut other);
    }
}

#[test]
fn the_change_of_daylight_saving_time_gives_no_second_gift() {
    let night = config(r#"return-scrolls = [{ days = ["sunday"], from = "02:00", to = "03:00" }]"#);
    let mut game = so_ok();
    // The clock goes from 03:00 back to 02:00 on 2026-10-25, so this hour comes twice.
    game.look(&night, "2026-10-25 02:10:00");
    game.take_gift(420);
    game.look(&night, "2026-10-25 02:10:00");
    assert!(!game.offers(420));
    // Whoever missed it the first time can still have it the second time.
    let mut game = so_ok();
    game.look(&night, "2026-10-25 02:59:00");
    game.accept(420, false);
    game.stored.rows.get_mut(&420).unwrap().due_at = Some(quest_now() - 1);
    game.relog();
    game.look(&night, "2026-10-25 02:00:00");
    game.settled();
    game.take_gift(420);
    assert_eq!(game.held(24640), 3);
    // The clock jumps from 02:00 to 03:00 on 2027-03-28. The end by the clock counts, although
    // the quest was to last an hour longer.
    let long = config(r#"return-scrolls = [{ days = ["sunday"], from = "01:00", to = "04:00" }]"#);
    let mut game = so_ok();
    game.look(&long, "2027-03-28 01:30:00");
    game.accept(420, false);
    assert!(game.stored.rows[&420].due_at.unwrap() - quest_now() > 8_900);
    game.look(&long, "2027-03-28 04:00:00");
    game.talk_about(SO_OK, 420);
    assert_eq!(game.offered(), None);
    // The usual hours are the same on such a day.
    let mut game = so_ok();
    game.clock("2026-10-25 11:00:00");
    assert!(game.offers(420));
}

#[test]
fn the_configuration_moves_or_ends_a_gift() {
    let other = config(r#"
        return-scrolls = [{ days = ["monday"], from = "08:00", to = "09:00" }]
        speed-scrolls = []
    "#);
    let mut game = so_ok();
    game.look(&other, "2026-12-28 08:30:00");
    assert!(game.offers(420));
    game.look(&other, "2026-12-25 11:30:00");
    assert!(!game.offers(420));
    game.look(&other, "2026-12-25 15:30:00");
    assert!(!game.offers(421));
    game.look(&other, "2026-12-25 19:30:00");
    assert!(game.offers(422), "the others keep their hours");
}

#[test]
fn without_the_switch_there_are_no_gifts() {
    let mut game = so_ok();
    game.app.world_mut().resource_mut::<StarterQuests>().close_weekend_gifts();
    for (id, ..) in GIFTS {
        assert!(!game.offers(id));
    }
    assert!(!crate::config::SystemsConfig::NONE.weekend_gifts && crate::config::SystemsConfig::default().weekend_gifts);
}

#[test]
fn a_window_over_midnight_is_one_hour_of_one_day() {
    let late = config(r#"experience-scrolls = [{ days = ["saturday"], from = "23:30", to = "00:30" }]"#);
    let mut game = so_ok();
    game.look(&late, "2026-12-26 23:45:00");
    game.take_gift(423);
    game.look(&late, "2026-12-27 00:15:00");
    assert!(!game.offers(423));
}
