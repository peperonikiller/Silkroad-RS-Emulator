//! The Test Arena and the rituals, with the clock in the hands of the test.
use super::super::trial::{Ground, TrialSurvived, Warded, EnterTrial, TRIALS};
use super::*;
use crate::comp::status::ActiveStatusEffects;
use crate::event::SpawnMonster;
use crate::game::quest::{QuestJournal, QuestSession};
use silkroad_agent_persistence::{QuestState, StoredQuest};
use silkroad_protocol::quest::{EndScene, PlayScene, QuestDialogue, QuestNotice};

fn row(quest: u32, state: QuestState) -> QuestJournal {
    QuestJournal::for_test(StoredQuest::new(quest, state))
}

impl Game {
    fn with_trials() -> Self {
        let mut game = Self::new();
        // The scenes have tests of their own.
        game.app.world_mut().resource_mut::<GameConfig>().systems.scenes = false;
        let grounds = TRIALS.iter().filter_map(|arena| {
            let trial = arena.trial.as_ref()?;
            Some((trial.quest, Arc::new(Ground::flat(trial))))
        });
        game.app.world_mut().resource_mut::<Instances>().trials = Some(grounds.collect());
        game
    }

    fn student(&mut self, id: u32, quest: u32) -> (Entity, DetachedPeer) {
        let (player, peer) = self.join(id, 100);
        self.change(player, |player| {
            player.insert((row(quest, QuestState::Hunting), QuestSession::default(), ActiveStatusEffects::default()));
        });
        (player, peer)
    }

    fn begin(&mut self, player: Entity, quest: u32) -> u32 {
        self.app.world_mut().write_message(EnterTrial { player, quest });
        self.app.update();
        assert!(self.arrive(player), "{quest} did not open");
        self.step(1);
        self.copy(player)
    }

    /// The ordered monsters by reference. They appear with the health of ten.
    fn foes(&mut self) -> Vec<(u32, Entity)> {
        let orders: Vec<_> = self.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect();
        orders.into_iter().map(|order| {
            let place = order.beside.unwrap();
            let rarity = silkroad_definitions::rarity::EntityRarityType::Normal.into();
            let body = GameEntity { unique_id: 7000, ref_id: order.ref_id };
            let foe = (Monster { target: None, rarity }, body, place, Health::new(10), GoalTracker::default());
            (order.ref_id, self.app.world_mut().spawn(foe).id())
        }).collect()
    }

    fn survived(&mut self) -> usize {
        self.app.world_mut().resource_mut::<Messages<TrialSurvived>>().drain().count()
    }

    fn alive(&self, entity: Entity) -> bool {
        self.app.world().get_entity(entity).is_ok()
    }
}

fn notices(peer: &DetachedPeer) -> Vec<String> {
    sent::<QuestNotice>(peer).into_iter().map(|notice| notice.text_key).collect()
}

/// What the player saw of the scene: its name, and "" for its end.
fn scenes(peer: &DetachedPeer) -> Vec<String> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| match packet.as_packet::<PlayScene>() {
            Some(scene) => Some(scene.name.clone()),
            None => packet.as_packet::<EndScene>().map(|_| String::new()),
        })
        .collect()
}

impl Game {
    fn before_a_ritual(quest: u32) -> (Self, Entity, DetachedPeer) {
        let mut game = Self::with_trials();
        game.app.world_mut().resource_mut::<GameConfig>().systems.scenes = true;
        let (player, peer) = game.student(1, quest);
        (game, player, peer)
    }

    fn ask_in(&mut self, player: Entity, quest: u32) {
        self.app.world_mut().write_message(EnterTrial { player, quest });
        self.app.update();
    }

    fn skip(&mut self, player: Entity) {
        self.app.world_mut().write_message(PlayerInputEvent { player, input: EndScene });
        self.app.update();
    }
}

#[test]
fn a_ritual_begins_with_its_scene() {
    for (quest, name) in
        [(352, "qno_ch_hwan_1_5"), (358, "qno_ch_hwan_2_5"), (366, "qno_eu_hwan_1_5"), (372, "qno_eu_hwan_2_5")]
    {
        let (mut game, a, peer) = Game::before_a_ritual(quest);
        let (_b, other) = game.student(2, quest);
        game.ask_in(a, quest);
        game.ask_in(a, quest);
        assert_eq!(scenes(&peer), [name], "a second click changes nothing");
        game.step(12);
        assert!(!game.arrive(a) && game.open_copies() == 0);
        game.step(1);
        assert_eq!(scenes(&peer), [""]);
        assert!(game.arrive(a));
        game.step(1);
        assert_eq!(game.open_copies(), 1);
        assert!(other.sent().is_none(), "nobody else sees anything of it");
    }
    let (mut game, a, peer) = Game::before_a_ritual(346);
    game.ask_in(a, 346);
    assert!(game.arrive(a) && scenes(&peer).is_empty(), "the tests have none");
}

#[test]
fn escape_ends_the_scene_and_opens_the_way() {
    let (mut game, a, peer) = Game::before_a_ritual(352);
    game.skip(a);
    assert!(scenes(&peer).is_empty() && !game.arrive(a), "there is no scene");
    game.ask_in(a, 352);
    scenes(&peer);
    game.skip(a);
    assert_eq!(scenes(&peer), [""]);
    assert!(game.arrive(a));
    game.skip(a);
    game.step(13);
    assert_eq!(game.open_copies(), 1, "only once");
}

#[test]
fn nobody_watches_a_scene_in_front_of_a_closed_door() {
    let (mut game, a, peer) = Game::before_a_ritual(352);
    crate::game::jobs::dress_for_test(game.app.world_mut(), a, 3);
    game.ask_in(a, 352);
    game.step(13);
    let mut said = Vec::new();
    while let Some(packet) = peer.sent() {
        assert!(packet.as_packet::<PlayScene>().is_none());
        said.extend(packet.as_packet::<QuestDialogue>().map(|page| page.text_key.clone()));
    }
    assert_eq!(said, ["SN_TALK_QNO_CH_HWAN_1_5_11"]);
    assert!(!game.arrive(a));
}

#[test]
fn whoever_dies_or_leaves_during_the_scene_does_not_enter() {
    use silkroad_protocol::movement::EntityMovementInterrupt;
    let (mut game, a, peer) = Game::before_a_ritual(358);
    game.ask_in(a, 358);
    game.change(a, |a| a.get_mut::<Health>().unwrap().current_health = 0);
    scenes(&peer);
    game.step(1);
    let (mut ended, mut stands) = (0, 0);
    while let Some(packet) = peer.sent() {
        ended += usize::from(packet.as_packet::<EndScene>().is_some());
        stands += usize::from(packet.as_packet::<EntityMovementInterrupt>().is_some());
    }
    assert_eq!((ended, stands), (1, 1));
    game.change(a, |a| a.get_mut::<Health>().unwrap().current_health = 100);
    game.step(20);
    assert!(!game.arrive(a) && game.open_copies() == 0);

    // A loading screen, and a lost connection.
    game.ask_in(a, 358);
    scenes(&peer);
    game.change(a, |a| a.get_mut::<Player>().unwrap().character.state = SpawningState::Loading);
    game.step(20);
    game.change(a, |a| a.get_mut::<Player>().unwrap().character.state = SpawningState::Finished);
    game.step(1);
    assert!(scenes(&peer).is_empty() && !game.arrive(a));
    game.ask_in(a, 358);
    game.app.world_mut().despawn(a);
    game.step(20);
    assert_eq!(game.open_copies(), 0);
}

#[test]
fn a_test_is_over_when_the_captain_falls() {
    let mut game = Game::with_trials();
    let [(a, peer), (b, other)] = [1, 2].map(|id| game.student(id, 346));
    let first = game.begin(a, 346);
    let mut captains = game.foes();
    let second = game.begin(b, 346);
    captains.extend(game.foes());
    assert!(first != 0 && second != 0 && first != second, "each player is alone");
    assert_eq!((game.region(a), game.region(b)), (22966, 22966));
    assert_eq!(captains.iter().map(|foe| foe.0).collect::<Vec<_>>(), [23473, 23473]);
    // Two soldiers a minute, and no more than six foes at once.
    game.step(1);
    let mut soldiers = 0;
    for _ in 0..4 {
        game.step(60);
        let new = game.foes();
        assert!(new.iter().all(|foe| foe.0 == 23474));
        soldiers += new.len();
    }
    assert_eq!(soldiers, 2 * 5, "the captain counts as one of six");
    let captain = captains[0].1;
    assert_eq!(game.app.world().get::<GoalTracker>(captain).unwrap().attack_target(), Some(a));
    // The quest says so when the fight is won.
    game.change(a, |a| { a.insert(row(346, QuestState::Ready)); });
    game.step(1);
    assert!(!game.alive(captain) && game.alive(captains[1].1));
    game.step(14);
    assert_eq!(game.copy(a), first);
    assert!(!game.arrive(a));
    game.step(1);
    assert!(game.arrive(a));
    assert_eq!((game.copy(a), game.region(a), game.copy(b)), (0, 25000, second));
    for _ in 0..2 {
        game.step(1);
    }
    assert_eq!(game.open_copies(), 1);
    assert!(notices(&peer).is_empty() && notices(&other).is_empty());
}

#[test]
fn ten_minutes_are_enough() {
    let mut game = Game::with_trials();
    let (a, peer) = game.student(1, 368);
    let copy = game.begin(a, 368);
    assert_eq!((game.region(a), game.foes()[0].0), (22454, 23482));
    game.step(299);
    assert!(notices(&peer).is_empty());
    game.step(1);
    game.step(1);
    assert_eq!(notices(&peer), ["SN_TALK_QNO_EU_HWAN_2_1_14"]);
    game.step(298);
    assert_eq!(game.survived(), 0);
    game.step(5);
    game.step(5);
    assert_eq!((game.survived(), game.copy(a)), (1, copy));
    game.change(a, |a| { a.insert(row(368, QuestState::Ready)); });
    game.step(1);
    game.step(15);
    assert!(game.arrive(a) && game.copy(a) == 0);
}

#[test]
fn a_dead_player_has_failed_and_comes_home_alive() {
    let mut game = Game::with_trials();
    let (a, peer) = game.student(1, 354);
    game.begin(a, 354);
    let captain = game.foes()[0].1;
    game.step(1);
    game.change(a, |a| a.get_mut::<Health>().unwrap().current_health = 0);
    game.step(1);
    assert!(!game.alive(captain));
    assert_eq!(notices(&peer), ["SN_TALK_QNO_CH_HWAN_2_1_11"]);
    game.step(15);
    let trip = game.app.world().get::<Recovery>(a).expect("a way home");
    assert!(trip.revives_for_test());
    assert!(game.arrive(a) && game.copy(a) == 0);
    game.step(1);
    game.step(1);
    assert_eq!((game.open_copies(), game.survived()), (0, 0));
    // And again.
    game.change(a, |a| a.get_mut::<Health>().unwrap().current_health = 100);
    assert_ne!(game.begin(a, 354), 0);
}

#[test]
fn only_the_berserk_mode_reaches_the_ghost() {
    let mut game = Game::with_trials();
    let (a, peer) = game.student(1, 352);
    game.begin(a, 352);
    let (reference, ghost) = game.foes()[0];
    assert_eq!(reference, 23476);
    game.step(1);
    let warded = |game: &Game| game.app.world().get::<Warded>(ghost).is_some();
    assert!(warded(&game));
    for berserk in [true, false] {
        game.change(a, |a| {
            a.get_mut::<ActiveStatusEffects>().unwrap().frenzy_until = berserk.then_some(Duration::from_secs(900));
        });
        game.step(1);
        assert_eq!(warded(&game), !berserk);
    }
    // No soldiers come, and nobody wins by waiting.
    game.step(300);
    assert!(game.foes().is_empty());
    game.step(300);
    assert_eq!(notices(&peer), ["SN_TALK_QNO_CH_HWAN_1_5_10", "SN_TALK_QNO_CH_HWAN_1_5_09"]);
    assert!(!game.alive(ghost));
    assert_eq!(game.survived(), 0);
}

#[test]
fn outfit_and_transport_stay_outside() {
    let mut game = Game::with_trials();
    let texts = |peer: &DetachedPeer| {
        sent::<QuestDialogue>(peer).into_iter().map(|page| page.text_key).collect::<Vec<_>>()
    };
    let (a, peer) = game.student(1, 360);
    crate::game::jobs::dress_for_test(game.app.world_mut(), a, 3);
    game.app.world_mut().write_message(EnterTrial { player: a, quest: 360 });
    game.app.update();
    assert!(!game.arrive(a));
    assert_eq!(texts(&peer), ["SN_TALK_QNO_EU_HWAN_1_1_10"]);
    let (b, peer) = game.student(2, 372);
    game.change(b, |b| { b.insert(crate::game::companions::PetKeeper::leading_for_test()); });
    game.app.world_mut().write_message(EnterTrial { player: b, quest: 372 });
    game.app.update();
    assert!(!game.arrive(b));
    assert_eq!((texts(&peer), game.open_copies()), (vec!["SN_TALK_QNO_EU_HWAN_2_5_11".into()], 0));
}

/// The first tests and rituals have a text for the outfit, the second rituals one for the transport.
#[test]
fn a_reason_without_a_text_of_its_own_gets_the_general_one() {
    use silkroad_protocol::dungeon::codes::enter::{BUSY, DEAD, RIDING};
    use skrillax_packet::Packet;
    let mut game = Game::with_trials();
    for (id, quest, code) in [(1, 360, RIDING), (2, 372, BUSY), (3, 346, DEAD)] {
        let (player, peer) = game.student(id, quest);
        match code {
            RIDING => game.change(player, |player| { player.insert(crate::game::companions::PetKeeper::leading_for_test()); }),
            BUSY => { crate::game::jobs::dress_for_test(game.app.world_mut(), player, 3); },
            _ => game.change(player, |player| player.get_mut::<Health>().unwrap().current_health = 0),
        }
        game.app.world_mut().write_message(EnterTrial { player, quest });
        game.app.update();
        assert!(!game.arrive(player));
        let mut texts = 0;
        let mut codes = Vec::new();
        while let Some(packet) = peer.sent() {
            if packet.opcode() == QuestDialogue::ID {
                texts += 1;
            } else if packet.opcode() == GateTravelResult::ID {
                if let Ok(GateTravelResult::Failure { code }) = packet.into_packet::<GateTravelResult>() {
                    codes.push(code);
                }
            }
        }
        assert_eq!((texts, codes), (0, vec![code]), "{quest}");
    }
}

#[test]
fn whoever_survived_is_never_told_the_opposite() {
    // The database takes its time, or it never stores the success.
    for slow in [true, false] {
        let mut game = Game::with_trials();
        let (a, peer) = game.student(1, 346);
        let copy = game.begin(a, 346);
        let captain = game.foes()[0].1;
        game.step(301);
        notices(&peer);
        game.step(300);
        assert_eq!(game.survived(), 1);
        assert!(!game.alive(captain), "the fight is over");
        if slow {
            let _answer = game.app.world_mut().get_mut::<QuestSession>(a).unwrap().write_for_test(346);
            for _ in 0..20 {
                game.step(10);
            }
            assert_eq!((game.copy(a), notices(&peer)), (copy, vec![]));
            game.change(a, |a| {
                a.get_mut::<QuestSession>().unwrap().settle_for_test();
                a.insert(row(346, QuestState::Ready));
            });
        } else {
            game.step(31);
        }
        game.step(1);
        game.step(15);
        assert!(game.arrive(a) && game.copy(a) == 0, "{slow}");
        assert!(notices(&peer).is_empty());
    }
}

#[test]
fn the_last_blow_of_a_dying_player_counts_once_it_is_stored() {
    for stored in [true, false] {
        let mut game = Game::with_trials();
        let (a, peer) = game.student(1, 346);
        game.begin(a, 346);
        let _answer = game.app.world_mut().get_mut::<QuestSession>(a).unwrap().write_for_test(346);
        game.change(a, |a| a.get_mut::<Health>().unwrap().current_health = 0);
        game.step(1);
        assert!(notices(&peer).is_empty(), "nobody knows yet");
        game.change(a, |a| {
            a.get_mut::<QuestSession>().unwrap().settle_for_test();
            if stored {
                a.insert(row(346, QuestState::Ready));
            }
        });
        game.step(1);
        assert_eq!(notices(&peer).len(), usize::from(!stored));
    }
}

#[test]
fn leaving_or_giving_up_closes_the_copy() {
    let mut game = Game::with_trials();
    // The connection is gone. What was saved is the place before the test.
    let (a, _peer) = game.student(1, 346);
    game.begin(a, 346);
    assert_eq!(game.app.world().get::<Position>(a).unwrap().saved().region().id(), 25000);
    let captain = game.foes()[0].1;
    game.app.world_mut().despawn(a);
    game.step(1);
    game.step(1);
    assert!(game.open_copies() == 0 && !game.alive(captain));
    // A scroll home.
    let (b, _peer) = game.student(2, 346);
    game.begin(b, 346);
    game.change(b, |b| { b.insert(town()); });
    game.step(1);
    game.step(1);
    assert_eq!(game.open_copies(), 0);
    // Without the quest there is nothing to do here.
    let (c, _peer) = game.student(3, 346);
    game.begin(c, 346);
    game.change(c, |c| { c.insert(QuestJournal::default()); });
    game.step(1);
    game.step(1);
    assert!(game.arrive(c) && game.copy(c) == 0);
}

/// The map, the monsters and the words are really in the client.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_test_arena_of_the_client_data() {
    use crate::world::WorldData;
    use silkroad_data::DataEntry;
    let open = |name| {
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), crate::world::BLOWFISH_KEY).unwrap()
    };
    WorldData::load_data_from(&open("SILKROAD_MEDIA_PK2")).unwrap();
    let wanted = |region: silkroad_definitions::Region| [22454, 22966].contains(&region.id());
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), wanted).unwrap();
    let mesh = Navmesh::from(mesh);
    for arena in &TRIALS {
        let trial = arena.trial.as_ref().unwrap();
        let ground = Ground::read(trial, &mesh).unwrap();
        // All twelve places and the arrival are on the platform, which has a closed edge.
        assert_eq!(ground.survey(&mesh), (12, true), "{}", arena.name);
        for (code, id) in trial.monsters() {
            let monster = WorldData::characters().find_id(id).unwrap();
            assert!(monster.common.id.contains(code) && monster.common.service, "{}", monster.common.id);
            assert_eq!(monster.ref_id(), id);
        }
        assert_eq!(WorldData::quests().find_id(trial.quest).unwrap().level, arena.levels.0);
    }
}
