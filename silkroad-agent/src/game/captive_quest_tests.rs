//! Captured monsters, quests with a clock and conversations with several answers.
use super::*;
use crate::agent::goal::GoalTracker;
use crate::agent::state::Dead;

pub(super) fn register(app: &mut App) {
    app.init_resource::<crate::ext::EntityIdPool>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .add_message::<Captured>()
        .add_systems(Update, (subdue, follow_captor, run_out).chain().after(send_away));
}

/// Quest, item, monster and giver.
const HUNTS: [(u32, u32, u32, u32); 3] = [(131, 5924, 5949, 5910), (265, 10525, 22638, 2027), (298, 10568, 14818, 2005)];

fn of_quest(id: u32) -> (u32, u32, u32, u32) {
    *HUNTS.iter().find(|hunt| hunt.0 == id).unwrap()
}

impl Game {
    /// Uses the item until a monster gives in. The giver hands out more.
    pub(super) fn capture(&mut self, id: u32) {
        let (_, item, wild, giver) = of_quest(id);
        for _ in 0..200 {
            if self.held(item) == 0 {
                self.app.update();
                self.today += 1;
                self.stored.rows.get_mut(&id).unwrap().supplied_day = None;
                self.relog();
                self.app.update();
                self.supply(id, giver);
            }
            self.aim_at(wild);
            assert!(self.use_up(item), "{id}");
            self.answer(false);
            let seen = self.app.world_mut().resource_mut::<crate::sync::SynchronizationCollector>().collect_updates();
            let effects = seen.iter().filter(|update| format!("{update:?}").contains("MonsterCaptured")).count();
            assert_eq!(effects, usize::from(self.state(id) == Some(QuestState::Ready)), "{id}: only a success has the effect");
            if self.state(id) == Some(QuestState::Ready) {
                self.app.update();
                assert_eq!(self.captives().len(), 1, "{id}");
                return;
            }
            assert!(self.captives().is_empty());
        }
        panic!("{id} never succeeds");
    }

    fn supply(&mut self, id: u32, giver: u32) {
        self.talk_about(giver, id);
        self.step_through();
        assert_eq!(self.open_writes(), 1, "{id}: {:?}", self.page());
        self.answer(false);
        assert_eq!(self.held(of_quest(id).1), 5, "{id}");
    }

    fn captives(&mut self) -> Vec<(Entity, Captive)> {
        let world = self.app.world_mut();
        world.query::<(Entity, &Captive)>().iter(world).map(|(entity, captive)| (entity, captive.clone())).collect()
    }

    /// Lets everything happen that the server decides on its own.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.app.update();
            while self.open_writes() > 0 {
                self.answer(false);
            }
        }
    }

    fn overdue(&mut self, id: u32) {
        self.stored.rows.get_mut(&id).unwrap().due_at = Some(quest_now() - 1);
        self.relog();
    }
}

fn start(id: u32) -> Game {
    let mut game = game(&(39..=43).chain(127..=139).chain([264, 265, 297, 298, 299, 300]).collect::<Vec<_>>());
    game.join(id, Race::Chinese);
    for &previous in game.rule(id).definition.previous {
        game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
    }
    game.relog();
    game
}

fn hunting(id: u32) -> Game {
    let mut game = start(id);
    game.accept(id, false);
    game
}

#[test]
fn a_living_monster_is_led_to_the_giver() {
    for (id, item, wild, giver) in HUNTS {
        let mut game = hunting(id);
        assert_eq!(game.held(item), 5, "{id}");
        // A dead one does not count.
        game.kill(wild);
        assert_eq!(game.state(id), Some(QuestState::Hunting), "{id}");
        game.capture(id);
        let (entity, captive) = game.captives().remove(0);
        assert_eq!(captive.owner.0, game.player);
        assert!(game.app.world().get::<GoalTracker>(entity).unwrap().has_goal());
        // The next one would be too many.
        game.aim_at(wild);
        if game.held(item) > 0 {
            assert!(!game.use_up(item), "{id}");
        }
        game.turn_in(id, giver);
        game.settle();
        assert!(game.captives().is_empty(), "{id}");
        assert_eq!((game.held(item), game.state(id)), (0, Some(QuestState::Completed)), "{id}");
    }
}

#[test]
fn only_the_right_monster_nearby_can_be_captured_and_only_once() {
    let mut game = hunting(298);
    assert!(!game.use_up(10568), "no target");
    game.aim_at(14819);
    assert!(!game.use_up(10568), "another monster");
    game.aim_at(14818);
    let target = game.player::<Target, _>(Target::entity);
    let far = place(1000.0 + 300.0);
    let near = *game.app.world().get::<Position>(target).unwrap();
    game.app.world_mut().entity_mut(target).insert(far);
    assert!(!game.use_up(10568), "too far away");
    let mut health = Health::new(100);
    health.reduce(100);
    game.app.world_mut().entity_mut(target).insert((near, health));
    assert!(!game.use_up(10568), "dead");
    assert_eq!(game.held(10568), 5);
    game.app.world_mut().entity_mut(target).insert(Health::new(100));
    assert!(game.use_up(10568));
    // The same request again, before the answer.
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == 10568).unwrap().0;
    let request = |game: &mut Game| {
        let type_id = quest_item(10568, 1).unwrap().reference.common.type_id.to_packed_le_bytes();
        game.send(silkroad_protocol::inventory::ItemUseRequest { slot, type_id, extra: vec![] });
    };
    request(&mut game);
    assert_eq!(game.open_writes(), 1);
    game.answer(false);
    // And at once after it.
    if game.state(298) == Some(QuestState::Hunting) {
        request(&mut game);
        assert_eq!(game.open_writes(), 0);
    }
    assert_eq!(game.held(10568), 4);
}

#[test]
fn a_caught_monster_is_gone_for_everybody_else() {
    let mut game = hunting(298);
    for _ in 0..200 {
        game.aim_at(14818);
        let target = game.player::<Target, _>(Target::entity);
        if game.held(10568) == 0 {
            return a_caught_monster_is_gone_for_everybody_else();
        }
        assert!(game.use_up(10568));
        let caught = game.app.world().get::<Dead>(target).is_some() || game.app.world().get::<Health>(target).is_none();
        game.answer(false);
        assert_eq!(game.state(298) == Some(QuestState::Ready), caught);
        if caught {
            return;
        }
    }
}

#[test]
fn the_captive_runs_away_when_the_time_is_over_or_the_player_dies_or_leaves() {
    for (id, seconds) in [(131, 50 * 60), (265, 60 * 60), (298, 60 * 60)] {
        let mut game = hunting(id);
        game.capture(id);
        game.wait(seconds - 30);
        game.settle();
        assert_eq!((game.captives().len(), game.state(id)), (1, Some(QuestState::Ready)), "{id}");
        game.wait(60);
        game.settle();
        assert_eq!((game.captives().len(), game.state(id)), (0, Some(QuestState::Hunting)), "{id}");
        assert!(game.stored.rows[&id].objective_counts.iter().all(|&count| count == 0));

        game.capture(id);
        game.app.world_mut().get_mut::<Health>(game.player).unwrap().reduce(100);
        game.settle();
        assert_eq!((game.captives().len(), game.state(id)), (0, Some(QuestState::Hunting)), "{id}");
        game.app.world_mut().entity_mut(game.player).insert(Health::new(100));

        // Nothing is left of it after a new login.
        game.capture(id);
        game.relog();
        game.settle();
        assert_eq!((game.captives().len(), game.state(id)), (0, Some(QuestState::Hunting)), "{id}");
    }
}

#[test]
fn the_captive_catches_up_after_a_gate() {
    let mut game = hunting(298);
    game.capture(298);
    let before = game.captives().remove(0).0;
    game.stand((168, 97), 900., 900.);
    game.settle();
    let after = game.captives();
    assert_eq!((after.len(), game.state(298)), (1, Some(QuestState::Ready)));
    assert_ne!(after[0].0, before);
    let gap = |game: &Game, entity| {
        game.player::<Position, _>(|place| place.gap_to(game.app.world().get::<Position>(entity).unwrap()))
    };
    assert_eq!(gap(&game, after[0].0), 0.);
}

#[test]
fn giving_up_sets_the_captive_free() {
    let mut game = hunting(265);
    game.capture(265);
    game.send(AbandonQuest { id: 265 });
    game.settle();
    assert_eq!((game.captives().len(), game.state(265), game.held(10525)), (0, None, 0));
}

#[test]
fn the_giver_has_more_powder_once_a_day() {
    let mut game = hunting(298);
    let without = |game: &mut Game| {
        game.stored.bag.retain(|_, held| held.0 != 10568);
        game.relog();
        game.app.update();
    };
    game.app.update();
    game.talk_about(2005, 298);
    assert_eq!((game.offered(), game.page().as_deref()), (None, Some("Message")), "there is powder left");
    without(&mut game);
    game.supply(298, 2005);
    without(&mut game);
    game.talk_about(2005, 298);
    assert_eq!((game.offered(), game.page().as_deref()), (None, Some("Message")), "come back tomorrow");
    game.stored.rows.get_mut(&298).unwrap().supplied_day = Some(game.today - 1);
    game.relog();
    game.app.update();
    game.supply(298, 2005);
    // The feed of 131 never runs out.
    let mut game = hunting(131);
    for _ in 0..3 {
        game.stored.bag.retain(|_, held| held.0 != 5924);
        game.relog();
        game.app.update();
        game.supply(131, 5910);
    }
}

#[test]
fn the_teeth_have_to_arrive_in_time() {
    let mut game = hunting(39);
    let due = game.stored.rows[&39].due_at.unwrap() - quest_now();
    assert!((7100..=7200).contains(&due), "{due}");
    game.kill(3797);
    assert_eq!(game.held(2214), 1);
    game.settle();
    assert_eq!(game.state(39), Some(QuestState::Hunting));
    // The clock went on while the player was away.
    game.overdue(39);
    game.settle();
    assert_eq!((game.state(39), game.held(2214)), (None, 0));
    // One more try, and this time also with all teeth it is too late.
    game.accept(39, false);
    game.fulfil(39);
    game.overdue(39);
    game.settle();
    assert_eq!((game.state(39), game.held(2214)), (None, 0));
}

#[test]
fn bukhra_remembers_for_feathers_or_after_two_months() {
    let mut game = start(137);
    game.talk_about(5903, 137);
    game.choose(SECOND_CHOICE);
    game.answer(false);
    let due = game.stored.rows[&137].due_at.unwrap() - quest_now();
    assert!((107_900..=108_000).contains(&due), "{due}");
    // There are no feathers for somebody who waits.
    game.kill(3874);
    assert_eq!((game.held(5930), game.state(137)), (0, Some(QuestState::Hunting)));
    game.talk_about(5903, 137);
    assert_eq!(game.offered(), None);
    game.overdue(137);
    game.settle();
    assert_eq!(game.state(137), Some(QuestState::Ready));
    let before = game.player::<Experienced, _>(Experienced::experience);
    game.turn_in(137, 5903);
    // "None" is the reward for waiting.
    assert_eq!((game.held(9236), game.player::<Experienced, _>(Experienced::experience)), (0, before));
    assert!(!game.stored.rows[&137].reward_pending);

    let mut game = start(137);
    game.accept(137, false);
    assert_eq!(game.stored.rows[&137].due_at, None);
    game.fulfil(137);
    game.turn_in(137, 5903);
    assert_eq!((game.held(9236), game.held(5930)), (3, 0));
    assert!(game.stored.rows[&137].reward_pending);

    let mut game = start(137);
    game.talk_about(5903, 137);
    game.choose(THIRD_CHOICE);
    assert_eq!((game.open_writes(), game.page().as_deref()), (0, Some("Message")));
}

#[test]
fn whoever_admits_it_gets_no_second_bet() {
    let mut game = start(40);
    game.talk_about(2072, 40);
    game.choose(SECOND_CHOICE);
    assert_eq!((game.open_writes(), game.page().as_deref()), (0, Some("Message")));
    game.talk_about(2072, 40);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.offered(), Some(QuestTransition::Accept));
    // An answer that does not exist changes nothing.
    game.talk_about(2072, 40);
    game.choose(12);
    assert_eq!(game.open_writes(), 0);
}

#[test]
fn only_champions_carry_a_spirit() {
    let mut game = hunting(128);
    game.rarities = vec![EntityRarityType::Normal.into(), EntityRarityType::Giant.into()];
    game.kill(3869);
    game.kill(3869);
    assert_eq!(game.held(5920), 0);
    game.rarities = vec![EntityRarityType::Champion.into()];
    game.kill(3869);
    assert_eq!(game.held(5920), 1);
}

#[test]
fn the_entertainers_can_be_asked_in_any_order() {
    let mut game = hunting(300);
    for npc in [2046, 2041, 2044, 2042, 2045, 2043] {
        assert_eq!(game.state(300), Some(QuestState::Hunting));
        game.talk_about(npc, 300);
        game.choose(FIRST_CHOICE);
        game.answer(false);
        game.relog();
        game.talk_about(npc, 300);
        assert_eq!(game.offered(), None, "{npc} has said it all");
    }
    assert_eq!(game.state(300), Some(QuestState::Ready));
}

#[test]
fn the_other_slaves_know_nothing() {
    let mut game = start(139);
    game.talk(5904);
    assert_ne!(game.page().as_deref(), Some("Message"), "nobody has asked yet");
    game.accept(139, false);
    for npc in [5904, 5906] {
        game.talk_about(npc, 139);
        assert_eq!((game.page().as_deref(), game.open_writes()), (Some("Message"), 0));
    }
    game.turn_in(139, 5905);
}

#[test]
fn the_client_hears_that_the_captive_walks() {
    let mut game = hunting(298);
    game.capture(298);
    let captive = game.captives()[0].0;
    let uid = game.app.world().get::<GameEntity>(captive).unwrap().unique_id;
    let (connection, peer) = skrillax_server::Connection::detached();
    game.app.world_mut().entity_mut(game.player).insert(Client(connection));
    let shown = crate::sync::follower_steps(&mut game.app, game.player, &peer, uid);
    assert!((1..20).contains(&shown.messages), "{} messages in three seconds", shown.messages);
    assert!(shown.gap < 5., "{} units away from the shown way", shown.gap);
}
