//! The scenes with ShinMoo, with the clock in the hands of the test.
use super::super::scene::{Escort, Ground, SCENES, SHINMOO};
use super::super::trial::EnterTrial;
use super::super::vault::FoeFell;
use super::*;
use crate::comp::EntityReference;
use crate::event::EntityDeath;
use crate::game::quest::QuestJournal;
use silkroad_agent_persistence::{QuestState, StoredQuest};
use silkroad_protocol::quest::{EndScene, PlayScene, QuestNotice};

const DUEL: u32 = 304;
const LETTER: u32 = 307;
const ESCAPE: u32 = 308;
const VISIT: u32 = 310;
const FOE: u32 = 22653;

fn journal(rows: &[(u32, QuestState)]) -> QuestJournal {
    let mut journal = QuestJournal::default();
    for &(quest, state) in rows {
        journal.note_for_test(StoredQuest::new(quest, state));
    }
    journal
}

fn notices(peer: &DetachedPeer) -> Vec<String> {
    sent::<QuestNotice>(peer).into_iter().map(|notice| notice.text_key).collect()
}

fn lines(part: u8, numbers: &[u8]) -> Vec<String> {
    numbers.iter().map(|n| format!("SN_TALK_QNO_TQ_BAEKRYEONG_{part}_{n:02}")).collect()
}

impl Game {
    fn with_scenes() -> Self {
        let mut game = Self::new();
        // The films have tests of their own.
        game.app.world_mut().resource_mut::<GameConfig>().systems.scenes = false;
        game.app.world_mut().resource_mut::<Instances>().scenes = Some(Some(Arc::new(Ground::flat())));
        game
    }

    fn guest(&mut self, id: u32, rows: &[(u32, QuestState)]) -> (Entity, DetachedPeer) {
        let (player, peer) = self.join(id, 100);
        self.know(player, rows);
        (player, peer)
    }

    fn know(&mut self, player: Entity, rows: &[(u32, QuestState)]) {
        let rows = journal(rows);
        self.change(player, |player| { player.insert(rows); });
    }

    fn visit(&mut self, player: Entity, quest: u32) -> bool {
        self.app.world_mut().write_message(EnterTrial { player, quest });
        self.app.update();
        self.arrive(player)
    }

    fn appear(&mut self) -> Vec<(u32, Entity)> {
        let orders: Vec<_> = self.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect();
        orders.into_iter().map(|order| {
            let rarity = silkroad_definitions::rarity::EntityRarityType::Normal.into();
            let body = GameEntity { unique_id: 7000, ref_id: order.ref_id };
            let foe = (Monster { target: None, rarity }, body, order.beside.unwrap(), Health::new(10), GoalTracker::default());
            (order.ref_id, self.app.world_mut().spawn(foe).id())
        }).collect()
    }

    fn kills(&mut self, victim: Entity) {
        let body = *self.app.world().get::<GameEntity>(victim).unwrap();
        let mut health = self.app.world_mut().get_mut::<Health>(victim).unwrap();
        let rest = health.current_health;
        health.reduce(rest);
        self.app.world_mut().write_message(EntityDeath { died: EntityReference(victim, body), killer: None });
        self.app.update();
    }

    /// Quests whose scene has come to its end for this player.
    fn credits(&mut self) -> Vec<(Entity, u32)> {
        let all: Vec<_> = self.app.world_mut().resource_mut::<Messages<FoeFell>>().drain().collect();
        all.into_iter().map(|fell| (fell.player, fell.quest)).collect()
    }

    /// Where ShinMoo stands to be spoken to in this copy.
    fn hosts(&mut self, copy: u32) -> Vec<Position> {
        let mut npcs = self.app.world_mut().query::<(&GameEntity, &NPC, &Position)>();
        npcs.iter(self.app.world()).filter(|(body, _, place)| body.ref_id == SHINMOO && place.copy_number() == copy)
            .map(|(_, npc, place)| {
                assert!(npc.option_mask & 1 << silkroad_protocol::world::NPC_MENU_BIT_TALK_START != 0);
                *place
            }).collect()
    }

    fn escorts(&mut self) -> Vec<(u32, u32, Entity)> {
        let mut all = self.app.world_mut().query::<(Entity, &GameEntity, &Position, &Escort)>();
        all.iter(self.app.world()).map(|(entity, body, place, _)| (body.ref_id, place.copy_number(), entity)).collect()
    }

    fn stand_at(&mut self, player: Entity, place: Position) {
        self.change(player, |player| {
            let here = *player.get::<Position>().unwrap();
            player.insert(here.beside(place.position(), Heading(0.)));
        });
    }

    /// Until ShinMoo attacks.
    fn duel(&mut self, player: Entity) -> Entity {
        assert!(self.visit(player, DUEL));
        self.step(1);
        for _ in 0..5 {
            self.step(4);
        }
        let foes = self.appear();
        assert_eq!(foes.iter().map(|foe| foe.0).collect::<Vec<_>>(), [FOE]);
        self.step(1);
        foes[0].1
    }

    fn is_home(&mut self, player: Entity) -> bool {
        self.arrive(player) && self.copy(player) == 0 && self.region(player) == 25000
    }
}

#[test]
fn shinmoo_speaks_and_then_fights() {
    let mut game = Game::with_scenes();
    let (a, peer) = game.guest(1, &[(DUEL, QuestState::Hunting)]);
    assert!(game.visit(a, DUEL));
    let copy = game.copy(a);
    assert_eq!((copy != 0, game.region(a)), (true, 32771));
    game.step(1);
    assert_eq!(game.hosts(copy).len(), 1);
    for _ in 0..4 {
        assert!(game.appear().is_empty());
        game.step(4);
    }
    assert_eq!(notices(&peer), lines(10, &[5, 6, 7, 8]));
    game.step(4);
    assert!(game.hosts(copy).is_empty(), "he does not stand there twice");
    let foe = game.appear()[0].1;
    game.step(1);
    assert_eq!(game.app.world().get::<GoalTracker>(foe).unwrap().attack_target(), Some(a));
    assert!(game.credits().is_empty());
}

#[test]
fn the_duel_ends_the_task_for_the_winner_and_for_the_loser() {
    for wins in [false, true] {
        let mut game = Game::with_scenes();
        let (a, _peer) = game.guest(1, &[(DUEL, QuestState::Hunting)]);
        let foe = game.duel(a);
        let place = *game.app.world().get::<Position>(a).unwrap();
        assert!(game.app.world().resource::<Instances>().spares(&place), "the defeat costs no experience");
        game.kills(if wins { foe } else { a });
        assert_eq!(game.credits(), [(a, DUEL)], "{wins}");
        game.know(a, &[(DUEL, QuestState::Ready)]);
        game.step(14);
        assert!(!game.arrive(a));
        assert!(game.credits().is_empty(), "once");
        game.step(1);
        assert!(game.is_home(a));
        for _ in 0..2 {
            game.step(1);
        }
        assert_eq!(game.open_copies(), 0);
        assert!(!game.app.world().resource::<Instances>().spares(&town()));
        // Nothing leads there a second time.
        assert!(!game.visit(a, DUEL));
    }
}

#[test]
fn whoever_leaves_the_duel_can_try_again() {
    // By a scroll, without a connection, and by waiting too long.
    for way in 0..3 {
        let mut game = Game::with_scenes();
        let rows = [(DUEL, QuestState::Hunting)];
        let (mut a, mut peer) = game.guest(1, &rows);
        let foe = game.duel(a);
        match way {
            0 => game.change(a, |a| { a.insert(town()); }),
            1 => {
                game.app.world_mut().despawn(a);
            },
            _ => {
                game.step(20 * 60);
                assert!(game.app.world().get_entity(foe).is_err());
                game.step(15);
                assert!(game.is_home(a));
            },
        }
        for _ in 0..3 {
            game.step(1);
        }
        assert_eq!(game.open_copies(), 0, "{way}");
        assert!(game.credits().is_empty(), "{way}");
        if way == 1 {
            (a, peer) = game.guest(1, &rows);
        }
        notices(&peer);
        let foe = game.duel(a);
        assert_eq!(notices(&peer).len(), 4);
        game.kills(foe);
        assert_eq!(game.credits(), [(a, DUEL)]);
    }
}

#[test]
fn two_players_fight_in_copies_of_their_own() {
    let mut game = Game::with_scenes();
    let (a, _a) = game.guest(1, &[(DUEL, QuestState::Hunting)]);
    let (b, _b) = game.guest(2, &[(DUEL, QuestState::Hunting)]);
    let first = game.duel(a);
    let second = game.duel(b);
    let copies = [game.copy(a), game.copy(b)];
    assert!(copies[0] != copies[1] && game.open_copies() == 2);
    assert_eq!(game.app.world().get::<GoalTracker>(second).unwrap().attack_target(), Some(b));
    game.kills(first);
    assert_eq!(game.credits(), [(a, DUEL)]);
    game.step(15);
    assert!(game.is_home(a) && !game.arrive(b));
    assert!(game.app.world().get_entity(second).is_ok());
    game.kills(b);
    assert_eq!(game.credits(), [(b, DUEL)]);
}

#[test]
fn only_somebody_with_the_quest_comes_in_and_only_once() {
    let mut game = Game::with_scenes();
    let (a, peer) = game.guest(1, &[(DUEL, QuestState::Ready), (LETTER, QuestState::Hunting), (VISIT, QuestState::Completed)]);
    for quest in [DUEL, LETTER, VISIT] {
        assert!(!game.visit(a, quest), "{quest}");
        assert!(refused(&peer).is_some());
    }
    game.know(a, &[(DUEL, QuestState::Hunting)]);
    for _ in 0..2 {
        game.app.world_mut().write_message(EnterTrial { player: a, quest: DUEL });
    }
    game.app.update();
    assert_eq!(game.open_copies(), 1);
    // Without the map nobody is sent anywhere.
    let mut game = Game::with_scenes();
    game.app.world_mut().resource_mut::<Instances>().scenes = Some(None);
    let (a, peer) = game.guest(1, &[(DUEL, QuestState::Hunting)]);
    assert!(!game.visit(a, DUEL) && refused(&peer).is_some());
}

#[test]
fn the_escape_begins_with_shinmoo_and_ends_at_the_exit() {
    let mut game = Game::with_scenes();
    let (a, peer) = game.guest(1, &[(LETTER, QuestState::Ready)]);
    assert!(game.visit(a, LETTER));
    let copy = game.copy(a);
    game.step(60);
    assert_eq!(game.hosts(copy).len(), 1, "he waits for the letter");
    game.know(a, &[(LETTER, QuestState::Completed)]);
    game.step(60);
    assert!(game.escorts().is_empty() && game.appear().is_empty());
    game.know(a, &[(LETTER, QuestState::Completed), (ESCAPE, QuestState::Hunting)]);
    game.step(1);
    assert!(game.hosts(copy).is_empty());
    let with = game.escorts();
    assert_eq!((with.len(), with[0].0, with[0].1), (1, 22657, copy));
    let mut chasers = vec![];
    for _ in 0..5 {
        game.step(20);
        chasers.extend(game.appear());
    }
    assert_eq!(chasers.len(), 6, "never more at once");
    assert!(chasers.iter().all(|chaser| chaser.0 == 22655));
    assert_eq!(game.app.world().get::<GoalTracker>(chasers[0].1).unwrap().attack_target(), Some(a));
    // Too far for him to follow.
    let exit = Ground::flat().exit.arrival;
    game.stand_at(a, exit);
    game.step(1);
    assert_eq!(game.credits(), [(a, ESCAPE)]);
    assert!(game.escorts().is_empty() && chasers.iter().all(|chaser| game.app.world().get_entity(chaser.1).is_err()));
    let host = game.hosts(copy);
    assert_eq!(host.len(), 1);
    assert!(host[0].gap_to(game.app.world().get::<Position>(a).unwrap()) <= 200. * 200.);
    game.know(a, &[(LETTER, QuestState::Completed), (ESCAPE, QuestState::Ready)]);
    game.step(60);
    assert!(!game.arrive(a) && game.credits().is_empty(), "he waits");
    game.know(a, &[(LETTER, QuestState::Completed), (ESCAPE, QuestState::Completed)]);
    game.step(1);
    game.step(5);
    assert!(game.is_home(a));
    assert!(notices(&peer).is_empty());
    assert!(!game.visit(a, LETTER), "the way is closed now");
}

#[test]
fn a_failed_escape_begins_again_at_leebaek() {
    let rows = [(LETTER, QuestState::Completed), (ESCAPE, QuestState::Hunting)];
    for dies in [true, false] {
        let mut game = Game::with_scenes();
        let (a, peer) = game.guest(1, &rows);
        assert!(game.visit(a, LETTER));
        game.step(1);
        if dies {
            game.kills(a);
        } else {
            for _ in 0..20 {
                game.step(60);
            }
        }
        let heard = notices(&peer);
        assert_eq!(heard, lines(14, if dies { &[19] } else { &[16, 17, 19] }));
        assert!(game.escorts().is_empty() && game.credits().is_empty());
        game.step(15);
        assert!(game.is_home(a));
        game.step(1);
        game.step(1);
        game.change(a, |a| { a.insert(Health::new(100)); });
        assert!(game.visit(a, LETTER));
        game.step(1);
        assert_eq!(game.escorts().len(), 1);
    }
}

#[test]
fn the_next_try_begins_without_the_long_story() {
    let mut game = Game::with_scenes();
    let (a, _peer) = game.guest(1, &[(VISIT, QuestState::Hunting)]);
    game.change(a, |a| { a.insert(crate::game::quest::QuestSession::default()); });
    assert!(game.visit(a, VISIT));
    game.step(1);
    let failed = |game: &Game| game.app.world().get::<crate::game::quest::QuestSession>(a).unwrap().has_failed(VISIT);
    assert!(!failed(&game));
    game.kills(a);
    assert!(failed(&game));
}

#[test]
fn an_escort_that_lost_the_way_is_there_again() {
    let mut game = Game::with_scenes();
    let (a, _peer) = game.guest(1, &[(VISIT, QuestState::Hunting)]);
    assert!(game.visit(a, VISIT));
    game.step(1);
    let first = game.escorts();
    let mut far = *game.app.world().get::<Position>(a).unwrap();
    far = far.beside(silkroad_game_base::GlobalPosition(far.position().0 + cgmath::Vector3::new(5000., 0., 0.)), Heading(0.));
    game.stand_at(a, far);
    game.step(1);
    let second = game.escorts();
    assert_eq!((first.len(), second.len()), (1, 1));
    assert_ne!(first[0].2, second[0].2);
    // Without the player nobody is left.
    game.app.world_mut().despawn(a);
    game.step(1);
    game.step(1);
    assert!(game.escorts().is_empty());
    assert_eq!(game.open_copies(), 0);
}

#[test]
fn walyoung_finds_shinmoo_and_they_talk() {
    let mut game = Game::with_scenes();
    let (a, peer) = game.guest(1, &[(VISIT, QuestState::Hunting)]);
    assert!(game.visit(a, VISIT));
    let copy = game.copy(a);
    game.step(1);
    assert_eq!(notices(&peer), lines(16, &[9, 40]));
    assert_eq!((game.escorts()[0].0, game.hosts(copy).len()), (22658, 1));
    game.step(20);
    assert!(game.appear().iter().all(|foe| foe.0 == 23472));
    game.stand_at(a, Ground::flat().flame.arrival);
    game.step(1);
    assert_eq!(game.credits(), [(a, VISIT)]);
    game.know(a, &[(VISIT, QuestState::Ready)]);
    for _ in 0..25 {
        game.step(4);
    }
    assert_eq!(notices(&peer).len(), 25);
    assert_eq!(game.escorts().len(), 1, "she listens");
    game.step(4);
    game.step(1);
    assert!(game.is_home(a) && game.credits().is_empty());
}

#[test]
fn a_companion_is_never_slower_than_its_player() {
    use crate::agent::component::Agent;
    let mut app = App::new();
    app.init_resource::<crate::sync::SynchronizationCollector>().add_systems(Update, super::super::scene::keep_pace);
    let body = |id| GameEntity { unique_id: id, ref_id: 1 };
    let owner = app.world_mut().spawn((body(1), Agent::new(16., 50., 100.))).id();
    // The walking and running speeds of 22658 and 22657 in the client data.
    let [walyoung, shinmoo] = [(2, 20., 20.), (3, 46., 55.)].map(|(id, walk, run)| {
        let escort = Escort { owner: EntityReference(owner, body(1)) };
        app.world_mut().spawn((body(id), Agent::new(walk, run, 100.), escort)).id()
    });
    let speeds = |app: &App| [walyoung, shinmoo].map(|entity| app.world().get::<Agent>(entity).unwrap().running_speed);
    app.update();
    assert!(speeds(&app).iter().all(|&speed| speed > 50. && speed < 60.), "{:?}", speeds(&app));
    app.world_mut().get_mut::<Agent>(owner).unwrap().running_speed = 100.;
    app.update();
    assert!(speeds(&app).iter().all(|&speed| speed > 100.));
    app.world_mut().get_mut::<Agent>(owner).unwrap().running_speed = 30.;
    app.update();
    assert_eq!(speeds(&app)[1], 55., "never slower than the client data says");
    app.world_mut().despawn(owner);
    app.update();
}

/// What a player is told, in order: lines, the names of films, and "end".
fn told(peer: &DetachedPeer) -> Vec<String> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
        if let Some(film) = packet.as_packet::<PlayScene>() {
            return Some(film.name.clone());
        }
        if let Some(notice) = packet.as_packet::<QuestNotice>() {
            return Some(notice.text_key.clone());
        }
        packet.as_packet::<EndScene>().map(|_| "end".into())
    }).collect()
}

const DUEL_FILM: &str = "qno_tq_baekryoung_10";
const LETTER_FILM: &str = "qno_tq_baekryoung_13";
const VISIT_FILM: &str = "qno_tq_baekryoung_16";

impl Game {
    fn with_films() -> Self {
        let mut game = Self::with_scenes();
        game.app.world_mut().resource_mut::<GameConfig>().systems.scenes = true;
        game
    }

    fn viewer(&mut self, id: u32, rows: &[(u32, QuestState)]) -> (Entity, DetachedPeer) {
        let (player, peer) = self.guest(id, rows);
        self.change(player, |player| { player.insert(crate::game::quest::QuestSession::default()); });
        (player, peer)
    }

    fn skips(&mut self, player: Entity) {
        self.send(player, EndScene);
    }
}

#[test]
fn the_film_of_the_duel_takes_the_place_of_the_greeting() {
    let mut game = Game::with_films();
    let rows = [(DUEL, QuestState::Hunting)];
    let (a, peer) = game.viewer(1, &rows);
    let (_b, other) = game.viewer(2, &rows);
    assert!(game.visit(a, DUEL));
    game.step(1);
    assert_eq!(told(&peer), [DUEL_FILM]);
    game.step(39);
    assert!(game.appear().is_empty() && told(&peer).is_empty());
    game.step(1);
    assert_eq!(told(&peer), ["end"]);
    let foes = game.appear();
    assert_eq!(foes.iter().map(|foe| foe.0).collect::<Vec<_>>(), [FOE]);
    assert!(game.credits().is_empty(), "the defeat in the film is not the duel");
    game.step(1);
    game.skips(a);
    assert!(told(&peer).is_empty() && game.appear().is_empty(), "too late to skip");
    game.kills(foes[0].1);
    assert_eq!(game.credits(), [(a, DUEL)]);
    assert!(told(&other).is_empty(), "nobody else sees anything of it");
}

#[test]
fn a_film_can_be_skipped_and_comes_once() {
    let mut game = Game::with_films();
    let (a, peer) = game.viewer(1, &[(DUEL, QuestState::Hunting)]);
    game.skips(a);
    assert!(game.visit(a, DUEL));
    game.step(1);
    assert_eq!(told(&peer), [DUEL_FILM], "there was nothing to skip before");
    game.skips(a);
    assert_eq!(told(&peer), ["end"]);
    assert_eq!(game.appear().len(), 1);
    game.skips(a);
    assert!(game.appear().is_empty());
    // Out by a scroll. The next try has the spoken lines.
    game.change(a, |a| { a.insert(town()); });
    for _ in 0..3 {
        game.step(1);
    }
    assert_eq!(game.open_copies(), 0);
    game.duel(a);
    assert_eq!(told(&peer), lines(10, &[5, 6, 7, 8]));
}

#[test]
fn a_film_that_breaks_off_costs_nothing() {
    use silkroad_protocol::movement::EntityMovementInterrupt;
    let rows = [(DUEL, QuestState::Hunting)];
    // By death, by a lost connection, and without the quest.
    for way in 0..3 {
        let mut game = Game::with_films();
        let (mut a, mut peer) = game.viewer(1, &rows);
        assert!(game.visit(a, DUEL));
        game.step(1);
        assert_eq!(told(&peer), [DUEL_FILM]);
        match way {
            0 => {
                game.kills(a);
                let (mut ended, mut stands) = (0, 0);
                while let Some(packet) = peer.sent() {
                    ended += usize::from(packet.as_packet::<EndScene>().is_some());
                    stands += usize::from(packet.as_packet::<EntityMovementInterrupt>().is_some());
                }
                assert_eq!((ended, stands), (1, 1));
                game.step(15);
                assert!(game.is_home(a));
            },
            1 => {
                game.app.world_mut().despawn(a);
            },
            _ => {
                game.know(a, &[]);
                game.step(1);
                assert_eq!(told(&peer), ["end"]);
                game.step(1);
                assert!(game.is_home(a));
            },
        }
        for _ in 0..3 {
            game.step(1);
        }
        assert!(game.credits().is_empty() && game.appear().is_empty(), "{way}");
        assert_eq!(game.open_copies(), 0, "{way}");
        if way == 1 {
            (a, peer) = game.viewer(1, &rows);
            assert!(game.visit(a, DUEL));
            game.step(1);
            assert_eq!(told(&peer), [DUEL_FILM], "again after a new login");
        }
    }
}

#[test]
fn the_film_with_the_letter_is_only_for_somebody_who_has_it() {
    let mut game = Game::with_films();
    let (a, peer) = game.viewer(1, &[(LETTER, QuestState::Ready)]);
    assert!(game.visit(a, LETTER));
    let copy = game.copy(a);
    game.step(1);
    assert_eq!(told(&peer), [LETTER_FILM]);
    game.step(30);
    assert!(told(&peer).is_empty());
    game.step(1);
    assert_eq!(told(&peer), ["end"]);
    assert_eq!(game.hosts(copy).len(), 1, "he waits for the letter");
    game.know(a, &[(LETTER, QuestState::Completed), (ESCAPE, QuestState::Hunting)]);
    game.step(1);
    assert_eq!(game.escorts().len(), 1);
    // Whoever gave it to him before begins with the way.
    let (b, other) = game.viewer(2, &[(LETTER, QuestState::Completed), (ESCAPE, QuestState::Hunting)]);
    assert!(game.visit(b, LETTER));
    game.step(1);
    assert!(told(&other).is_empty());
    assert_eq!(game.escorts().len(), 2);
}

#[test]
fn the_last_film_comes_after_the_way_and_after_the_credit() {
    for skips in [false, true] {
        let mut game = Game::with_films();
        let (a, peer) = game.viewer(1, &[(VISIT, QuestState::Hunting)]);
        assert!(game.visit(a, VISIT));
        game.step(1);
        assert_eq!(told(&peer), lines(16, &[9, 40]));
        game.stand_at(a, Ground::flat().flame.arrival);
        game.step(1);
        assert_eq!(game.credits(), [(a, VISIT)], "nothing is lost with the connection");
        assert_eq!(told(&peer), [VISIT_FILM]);
        game.know(a, &[(VISIT, QuestState::Ready)]);
        if skips {
            game.skips(a);
        } else {
            game.step(200);
            assert!(told(&peer).is_empty() && !game.arrive(a));
            game.step(1);
        }
        assert_eq!(told(&peer), ["end"]);
        game.step(1);
        assert!(game.is_home(a) && game.credits().is_empty());
    }
}

/// The people, the words, the places and the way between them are really in the client.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_scenes_of_the_client_data() {
    use crate::world::WorldData;
    let open = |name| {
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), crate::world::BLOWFISH_KEY).unwrap()
    };
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |region: silkroad_definitions::Region| region.id() == 32771);
    let mesh = Navmesh::from(mesh.unwrap());
    let ground = Ground::read(&mesh).unwrap();
    for (name, spot) in [("flame", &ground.flame), ("exit", &ground.exit)] {
        println!("{name}: middle {:?}, {}, arrival {:?}", spot.middle.to_local().1, spot.height, spot.arrival.position().to_local().1);
    }
    // On foot from ShinMoo to the exit.
    let (start, goal) = (ground.flame.arrival, ground.exit.arrival);
    let step = 40.;
    let mut seen = BTreeMap::from([((0i32, 0i32), start.position())]);
    let mut next = std::collections::VecDeque::from([(0i32, 0i32)]);
    let mut found = false;
    while let Some(cell) = next.pop_front() {
        let here = seen[&cell];
        if (here.0.x - goal.position().0.x).hypot(here.0.z - goal.position().0.z) < 100. && (here.0.y - goal.position().0.y).abs() < 50. {
            found = true;
            break;
        }
        for (x, z) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let cell = (cell.0 + x, cell.1 + z);
            if seen.contains_key(&cell) || cell.0.abs().max(cell.1.abs()) > 200 {
                continue;
            }
            let there = silkroad_game_base::GlobalLocation(start.location().0 + cgmath::Vector2::new(cell.0 as f32, cell.1 as f32) * step);
            if let Some(y) = mesh.footing(here, there).filter(|_| mesh.clear_segment(here, there, |_| true)) {
                seen.insert(cell, there.with_y(y));
                next.push_back(cell);
            }
        }
    }
    assert!(found, "no way on foot after {} places", seen.len());
    let texts: std::collections::BTreeSet<String> = {
        let read = |file: &str| crate::game::alchemy::stones::catalog::table(&media, file).unwrap();
        // The table is a list of its parts.
        read("textquest_queststring.txt").lines().flat_map(|part| {
            let part = read(part.trim());
            // Some texts have line breaks, so only the start of a row is sure.
            part.lines().filter_map(|line| line.split('\t').nth(2).map(String::from)).collect::<Vec<_>>()
        }).collect()
    };
    for arena in &SCENES {
        let scene = arena.scene.as_ref().unwrap();
        assert_eq!(WorldData::quests().find_id(scene.quest).unwrap().level, arena.levels.0);
        let (people, keys) = scene.contents();
        for id in people.into_iter().chain([SHINMOO]) {
            assert!(WorldData::characters().find_id(id).unwrap().common.service, "{id}");
        }
        for key in keys {
            assert!(texts.contains(&key), "{key}");
        }
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_films_are_as_long_as_the_server_thinks() {
    let expected: [&[u8]; 3] = [
        &[5, 6, 7, 8, 16],
        &[11, 6, 7, 10],
        &[10, 11, 12, 13, 14, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 15, 16, 17, 18, 22, 23, 24],
    ];
    for (arena, lines) in SCENES.iter().zip(expected) {
        let scene = arena.scene.as_ref().unwrap();
        let (seconds, mut said) = crate::game::cutscene::script(scene.film, scene.code);
        said.dedup();
        assert_eq!((seconds, said.as_slice()), (scene.film.seconds, lines), "{}", scene.film.name);
    }
}

/// On 28 December 2026 the official client kept both where they had appeared.
#[test]
fn the_client_hears_that_the_companion_walks() {
    for (quest, rows) in [
        (LETTER, vec![(LETTER, QuestState::Completed), (ESCAPE, QuestState::Hunting)]),
        (VISIT, vec![(VISIT, QuestState::Hunting)]),
    ] {
        let mut game = Game::with_scenes();
        let (a, peer) = game.guest(1, &rows);
        assert!(game.visit(a, quest));
        game.step(1);
        let (_, _, companion) = game.escorts()[0];
        let uid = game.app.world().get::<GameEntity>(companion).unwrap().unique_id;
        let shown = crate::sync::follower_steps(&mut game.app, a, &peer, uid);
        assert!((1..20).contains(&shown.messages), "{quest}: {} messages in three seconds", shown.messages);
        assert!(shown.gap < 5., "{quest}: {} units away from the shown way", shown.gap);
    }
}
