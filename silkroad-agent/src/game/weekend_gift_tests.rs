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

    /// Another character. What is stored of the last one is kept in `others`.
    fn change_to(&mut self, id: u32, others: &mut BTreeMap<u32, Stored>) {
        let last = self.player::<Player, _>(|player| player.character.id);
        self.app.world_mut().despawn(self.player);
        let stored = others.remove(&id).unwrap_or(Stored { gold: GOLD, ..Stored::default() });
        others.insert(last, std::mem::replace(&mut self.stored, stored));
        self.enter(id, Race::Chinese);
    }

    /// Puts two characters into the game at the same time.
    fn swap(&mut self, (player, stored): &mut (Entity, Stored)) {
        std::mem::swap(&mut self.player, player);
        std::mem::swap(&mut self.stored, stored);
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
fn two_accounts_at_once_both_get_theirs() {
    let mut game = so_ok();
    game.clock("2026-12-25 11:10:00");
    let mut other = (game.player, std::mem::take(&mut game.stored));
    game.stored = Stored { gold: GOLD, ..Stored::default() };
    game.enter(2, Race::European);
    game.talk_about(SO_OK, 420);
    game.choose(FIRST_CHOICE);
    game.swap(&mut other);
    game.talk_about(SO_OK, 420);
    game.choose(FIRST_CHOICE);
    // Both writes are open now, and both are stored.
    for _ in 0..2 {
        assert_eq!(game.open_writes(), 1);
        game.answer(false);
        game.swap(&mut other);
    }
    for _ in 0..2 {
        game.turn_in(420, SO_OK);
        assert_eq!(game.held(24640), 3);
        assert!(!game.offers(420));
        game.swap(&mut other);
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

#[test]
fn an_account_gets_each_gift_once_a_day() {
    let mut game = so_ok();
    let mut others = BTreeMap::new();
    game.account = Some(7);
    game.join(1, Race::Chinese);
    game.clock("2026-12-25 11:10:00");
    game.take_gift(420);
    game.change_to(2, &mut others);
    assert!(!game.offers(420), "the account had it");
    assert!(game.rule(420).guidance_in(&game.player::<QuestJournal, _>(|journal| QuestJournal {
        account_days: journal.account_days.clone(), ..QuestJournal::default()
    }), LEVEL, quest_day(), 25000).is_none(), "and no marker shows the way");
    // Somebody else is not concerned.
    game.account = Some(8);
    game.change_to(3, &mut others);
    game.take_gift(420);
    assert_eq!(game.held(24640), 3);
    // The next hour and the next day are free again, for either character.
    game.account = Some(7);
    game.change_to(2, &mut others);
    game.clock("2026-12-25 15:10:00");
    game.take_gift(421);
    game.clock("2026-12-26 11:10:00");
    game.take_gift(420);
    assert_eq!((game.held(24198), game.held(24640)), (3, 3));
    game.change_to(1, &mut others);
    assert!(!game.offers(420));
    // A clock that is set back gives nothing.
    game.clock("2026-12-25 11:30:00");
    assert!(!game.offers(420));
}

#[test]
fn a_gift_that_is_dropped_or_does_not_fit_costs_the_account_nothing() {
    let mut game = so_ok();
    let mut others = BTreeMap::new();
    game.account = Some(7);
    game.join(1, Race::Chinese);
    game.clock("2026-12-25 11:10:00");
    game.accept(420, false);
    game.send(AbandonQuest { id: 420 });
    game.answer(false);
    assert_eq!((game.state(420), game.claims.len()), (None, 0));
    game.accept(420, false);
    // The database refuses, as when the bag changed while the write was on its way.
    game.talk_about(SO_OK, 420);
    game.choose(FIRST_CHOICE);
    let pending = &mut game.app.world_mut().get_mut::<QuestSession>(game.player).unwrap().pending;
    assert_eq!(pending.len(), 1);
    let (answer, receiver) = tokio::sync::oneshot::channel();
    pending[0].result = receiver;
    assert!(answer.send(Ok(QuestWriteResult::Rejected)).is_ok());
    game.app.update();
    assert_eq!((game.held(24640), game.claims.len()), (0, 0));
    game.change_to(2, &mut others);
    game.take_gift(420);
    assert_eq!(game.held(24640), 3);
}

#[test]
fn the_second_character_that_took_the_quest_is_refused_at_the_hand_over() {
    let mut game = so_ok();
    game.account = Some(7);
    game.join(1, Race::Chinese);
    game.clock("2026-12-25 11:10:00");
    game.accept(420, false);
    let mut other = (game.player, std::mem::take(&mut game.stored));
    game.stored = Stored { gold: GOLD, ..Stored::default() };
    game.enter(2, Race::European);
    game.accept(420, false);
    // Both hand over at once. The database takes the first.
    for _ in 0..2 {
        game.talk_about(SO_OK, 420);
        game.choose(FIRST_CHOICE);
        assert_eq!(game.open_writes(), 1);
        game.swap(&mut other);
    }
    assert!(matches!(game.answer(false), QuestWriteResult::Saved(_)));
    game.swap(&mut other);
    assert_eq!(game.answer(false), QuestWriteResult::Rejected);
    assert_eq!((game.held(24640), game.state(420)), (0, Some(QuestState::Ready)));
    assert!(!game.player::<PlayerInventory, _>(|bag| bag.quest_pending), "the bag is free again");
    // After a new login the server knows, and says so instead of asking.
    game.relog();
    game.talk_about(SO_OK, 420);
    assert_eq!(game.offered(), None);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.held(24640)), (0, 0));
    // The quest ends with its hour, and the next day is free.
    game.stored.rows.get_mut(&420).unwrap().due_at = Some(quest_now() - 1);
    game.relog();
    game.settled();
    assert_eq!(game.state(420), None);
    game.clock("2026-12-26 11:00:00");
    game.take_gift(420);
    assert_eq!(game.held(24640), 3);
}

#[test]
fn nothing_is_handed_over_after_the_hour_also_not_after_a_new_login() {
    for (id, hour, scroll) in GIFTS {
        let mut game = so_ok();
        game.clock(&format!("2026-12-25 {hour}:59:00"));
        game.accept(id, false);
        let after = if hour == 23 { "2026-12-26 00:00:00".to_owned() } else { format!("2026-12-25 {}:00:00", hour + 1) };
        game.clock(&after);
        for _ in 0..2 {
            game.talk_about(SO_OK, id);
            assert_eq!(game.offered(), None, "{id}");
            game.choose(FIRST_CHOICE);
            assert_eq!((game.open_writes(), game.held(scroll)), (0, 0), "{id}");
            game.relog();
        }
        // Even in the same hour of the next day the old quest pays nothing.
        game.stored.rows.get_mut(&id).unwrap().due_at = Some(quest_now() - 1);
        game.relog();
        game.clock(&format!("2026-12-26 {hour}:10:00"));
        game.settled();
        assert_eq!((game.state(id), game.held(scroll), game.claims.len()), (None, 0, 0), "{id}");
    }
}

/// The count of the account, the quest and the scrolls are one transaction of the real database.
#[tokio::test]
#[ignore = "requires a migrated disposable loopback SILKROAD_TEST_DATABASE_URL"]
async fn the_database_counts_a_gift_for_the_account_together_with_the_scrolls() {
    use silkroad_agent_persistence::{CharacterOwner, CharacterPersistence, QuestInventorySlot};
    use QuestTransition::{Abandon, AcceptDelivery, Complete};
    const DAY: i32 = 20_000;
    let url = std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    assert!(["127.0.0.1", "localhost"].contains(&options.get_host()), "only a local throwaway database");
    let pool = sqlx::PgPool::connect_with(options).await.unwrap();
    let store = CharacterPersistence::new(pool.clone());
    let tag = rand::rng().random_range(0..100_000_000u32);
    let mut users = vec![];
    let mut characters = vec![];
    for (number, account) in [0, 0, 1].into_iter().enumerate() {
        if users.len() == account {
            let user: i32 = sqlx::query_scalar("INSERT INTO users(username, password) VALUES ($1, '') RETURNING id")
                .bind(format!("Gift{account}{tag}")).fetch_one(&pool).await.unwrap();
            users.push(user);
        }
        let name = format!("G{number}{tag}");
        let id: i32 = sqlx::query_scalar(
            "INSERT INTO characters(user_id, server_id, charname, character_type, scale) VALUES ($1, 7, $2, 1907, 34) RETURNING id",
        ).bind(users[account]).bind(&name).fetch_one(&pool).await.unwrap();
        characters.push((users[account], id, name));
    }
    let step = |who: usize, quest: u32, action, day: i32, before: Option<(u32, u16)>| {
        let mut rule = stand_in_quest(more::rules().find(|rule| rule.id == quest).unwrap());
        rule.gift_hour = Some(more::weekend::GiftHour { day, ends: i64::MAX });
        let scroll = GIFTS.iter().find(|gift| gift.0 == quest).unwrap().2;
        let held = before.map_or(0, |(_, amount)| amount);
        let change = QuestInventorySlot { slot: (quest - 400) as u8, before, after: Some((scroll, held + 3)) };
        let slots = if action == Complete { vec![change] } else { vec![] };
        let owner = CharacterOwner { user_id: characters[who].0, server_id: 7 };
        let (store, id, terms) = (store.clone(), characters[who].1 as u32, rule.terms(None, false, None));
        async move { store.transition_quest_on(owner, id, quest, action, slots, terms).await.unwrap() }
    };
    let scrolls = |who: usize| sqlx::query_scalar::<_, i64>("SELECT coalesce(sum(amount), 0) FROM character_items WHERE character_id = $1")
        .bind(characters[who].1).fetch_one(&pool);
    let known = |who: usize| {
        let owner = CharacterOwner { user_id: characters[who].0, server_id: 7 };
        let (store, name) = (store.clone(), characters[who].2.clone());
        async move { store.world_join(owner, &name).await.unwrap().account_quests }
    };
    let saved = |result: &QuestWriteResult| matches!(result, QuestWriteResult::Saved(_));

    // Taking and dropping it costs nothing, and neither does a bag that is not as expected.
    assert!(saved(&step(0, 420, AcceptDelivery, DAY, None).await));
    assert!(matches!(step(0, 420, Abandon, DAY, None).await, QuestWriteResult::Abandoned(None)));
    for who in 0..3 {
        assert!(saved(&step(who, 420, AcceptDelivery, DAY, None).await));
    }
    assert_eq!(step(0, 420, Complete, DAY, Some((1, 1))).await, QuestWriteResult::Rejected);
    assert_eq!((known(0).await, scrolls(0).await.unwrap()), (vec![], 0));

    // The transaction fails at its very end, after everything was written.
    let trigger = format!(
        "CREATE FUNCTION fail_{tag}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test'; END $$;
         CREATE CONSTRAINT TRIGGER fail_{tag} AFTER INSERT ON account_event_claims DEFERRABLE INITIALLY DEFERRED
         FOR EACH ROW WHEN (NEW.user_id = {}) EXECUTE FUNCTION fail_{tag}()", users[0]);
    sqlx::raw_sql(&trigger).execute(&pool).await.unwrap();
    let failed = step(0, 420, Complete, DAY, None).await;
    sqlx::raw_sql(&format!("DROP FUNCTION fail_{tag}() CASCADE")).execute(&pool).await.unwrap();
    assert_eq!(failed, QuestWriteResult::Uncertain);
    assert_eq!((known(0).await, scrolls(0).await.unwrap()), (vec![], 0));

    // Both characters of the account hand over at once, each of them twice.
    let results = tokio::join!(
        step(0, 420, Complete, DAY, None), step(1, 420, Complete, DAY, None),
        step(0, 420, Complete, DAY, None), step(1, 420, Complete, DAY, None),
    );
    let results = [results.0, results.1, results.2, results.3];
    assert_eq!(results.iter().filter(|result| saved(result)).count(), 1, "{results:?}");
    assert_eq!(scrolls(0).await.unwrap() + scrolls(1).await.unwrap(), 3);
    // A new login of either character knows about it.
    assert_eq!((known(0).await, known(1).await, known(2).await), (vec![(420, DAY)], vec![(420, DAY)], vec![]));
    let late = usize::from(scrolls(0).await.unwrap() == 3);
    assert_eq!(step(late, 420, Complete, DAY, None).await, QuestWriteResult::Rejected, "one after the other");
    // Another account has its own count.
    assert!(saved(&step(2, 420, Complete, DAY, None).await));
    assert_eq!(scrolls(2).await.unwrap(), 3);

    // The next hour and the next day are free. A clock that is set back gives nothing.
    assert!(saved(&step(late, 421, AcceptDelivery, DAY, None).await));
    assert!(saved(&step(late, 421, Complete, DAY, None).await));
    assert_eq!(step(late, 420, Complete, DAY - 1, None).await, QuestWriteResult::Rejected);
    assert!(saved(&step(late, 420, Complete, DAY + 1, None).await));
    assert_eq!(scrolls(late).await.unwrap(), 6);
    let mut account = known(0).await;
    account.sort();
    assert_eq!(account, [(420, DAY + 1), (421, DAY)]);
    sqlx::query("DELETE FROM users WHERE id = ANY($1)").bind(&users).execute(&pool).await.unwrap();
}
