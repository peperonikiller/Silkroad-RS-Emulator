use super::store::{credit, wear};
use super::*;
use crate::chat::fixture::{join, received};
use crate::comp::{inventory::PlayerInventory, EntityReference, Health};
use crate::game::spend_item::{bag, ticket, Spend};
use crate::game::stall::tests::database::on_test_schema;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::TypeId;
use silkroad_protocol::chat::ChatTarget;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use skrillax_packet::Packet;
use skrillax_server::DetachedPeer;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

const SNAKE: u32 = 14839;
const HOUR: Timed = Timed { id: 9, lasts: Duration::from_secs(3600) };

/// One achievement with one monster, one with two, and four that must not
/// grant anything.
fn rules() -> Catalog {
    Catalog::parse(
        "\u{feff}5\tSNAKE\t2\tX\t0\t0\r\n8\tTEMPLE\t2\tX\t0\t0\r\n9\tTITLE_TIMED\t2\tX\t1\t60\r\n1\tGOLD\t0\tX\t0\t0\r\n",
        "13\tA\t70\t2\t0\ta\tb\t0\t1\r\n18\tB\t95\t2\t0\ta\tb\t0\t1\r\n19\tC\t1\t2\t0\ta\tb\t0\t1\r\n\
         3\tD\t1\t0\t0\ta\tb\t0\t1\r\n20\tE\t1\t0\t0\ta\tb\t0\t0\r\n21\tF\t1\t0\t0\ta\tb\t0\t1\r\n",
        "13\t5\r\n18\t8\r\n19\t9\r\n3\t1\r\n20\t5\r\n",
        "26\t13\t1\t10\t1\r\n44\t18\t1\t10\t1\r\n45\t18\t2\t10\t1\r\n46\t18\t1\t1\t0\r\n\
         50\t19\t1\t10\t1\r\n1\t3\t100000000\t99\t1\r\n51\t20\t1\t10\t1\r\n",
        "26\t14839\t255\r\n44\t32767\t255\r\n45\t32768\t255\r\n50\t1\t255\r\n51\t1\t255\r\n",
        "",
        "",
    )
}

#[test]
fn only_achievements_with_understood_conditions_count() {
    let rules = rules();
    assert_eq!(rules.timed, [("TITLE_TIMED".to_owned(), HOUR)].into());
    let rules = rules.achievements;
    let kept: Vec<_> = rules
        .iter()
        .map(|a| (a.id, a.title, a.level, a.conditions.len()))
        .collect();
    // Out: a title that ends, an unknown kind, one that is switched off and
    // one without a title.
    assert_eq!(kept, [(13, Some(5), 70, 1), (18, Some(8), 95, 2)]);
    assert_eq!(
        rules[1].conditions[1],
        catalog::Condition {
            id: 45,
            deed: Deed::Slay(32768),
            amount: 2
        }
    );
}

struct Game {
    app: App,
    _runtime: Arc<Runtime>,
}

impl Game {
    /// The pool points at a closed port. Outcomes come from the test.
    fn new() -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let _guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(50))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.insert_resource(Rules(Arc::new(rules())))
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .init_resource::<ProgressionWrites>()
            .init_resource::<Pending>()
            .init_resource::<crest::Jobs>()
            .add_message::<PlayerInputEvent<ItemUseRequest>>()
            .add_message::<crate::event::ClientDisconnectedEvent>()
            .init_resource::<ItemLinks>()
            .init_resource::<Time>()
            .add_message::<PlayerInputEvent<TitleRequest>>()
            .add_message::<EntityDeath>()
            .add_message::<Achieved>()
            .add_systems(Update, systems());
        drop(_guard);
        Self { app, _runtime: runtime }
    }

    fn join(&mut self, id: u32, level: u8, titles: Option<Titles>) -> (Entity, DetachedPeer) {
        let (entity, peer) = join(&mut self.app, id, &format!("P{id}"));
        let mut player = self.app.world_mut().entity_mut(entity);
        player.insert((
            GameEntity {
                unique_id: id,
                ref_id: 1907,
            },
            Leveled::new(level, level),
            Visibility::with_radius(100.0),
        ));
        if let Some(titles) = titles {
            player.insert(titles);
        }
        (entity, peer)
    }

    fn see(&mut self, watcher: Entity, seen: Entity) {
        let reference = self.reference(seen);
        self.app
            .world_mut()
            .get_mut::<Visibility>(watcher)
            .unwrap()
            .entities_in_radius
            .insert(reference);
    }

    fn reference(&self, entity: Entity) -> EntityReference {
        EntityReference(entity, *self.app.world().get::<GameEntity>(entity).unwrap())
    }

    fn kill(&mut self, killer: Entity, ref_id: u32) {
        let rarity = EntityRarity::new(false, EntityRarityType::Unique);
        let monster = self
            .app
            .world_mut()
            .spawn((Monster { target: None, rarity }, GameEntity { unique_id: 900, ref_id }))
            .id();
        let (died, killer) = (self.reference(monster), Some(self.reference(killer)));
        self.app.world_mut().write_message(EntityDeath { died, killer });
        self.app.update();
    }

    fn send(&mut self, player: Entity, request: TitleRequest) {
        self.app
            .world_mut()
            .write_message(PlayerInputEvent::new(player, request));
        self.app.update();
    }

    /// Puts the answer of a working database in place of the real one.
    fn answer_wear(&mut self, title: u32) {
        let mut pending = self.app.world_mut().resource_mut::<Pending>();
        let [Waiting {
            change: Change::Wear { title: asked, result },
            ..
        }] = &mut pending.0[..]
        else {
            panic!()
        };
        assert_eq!(*asked, title);
        let (send, receive) = oneshot::channel();
        send.send(Ok(())).unwrap();
        *result = receive;
        self.app.update();
    }

    fn answer_kill(&mut self, credit: Credit) {
        let mut pending = self.app.world_mut().resource_mut::<Pending>();
        let [Waiting {
            change: Change::Count { result, .. },
            ..
        }] = &mut pending.0[..]
        else {
            panic!()
        };
        let (send, receive) = oneshot::channel();
        send.send(Ok(credit)).unwrap();
        *result = receive;
        self.app.update();
    }

    fn waiting(&self) -> usize {
        self.app.world().resource::<Pending>().0.len()
    }

    fn worn(&self, player: Entity) -> u32 {
        self.app.world().get::<Titles>(player).unwrap().worn()
    }
}

fn owning(owned: &[u32], worn: u32) -> Option<Titles> {
    let stored = Stored {
        owned: owned.iter().copied().collect(),
        worn,
        ..default()
    };
    Some(Titles { stored, ..default() })
}

fn opcodes(peer: &DetachedPeer) -> Vec<u16> {
    std::iter::from_fn(|| peer.sent())
        .map(|packet| packet.opcode())
        .collect()
}

#[test]
fn the_lists_come_once_per_world() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, 70, owning(&[5], 5));
    let (watcher, other) = game.join(2, 1, owning(&[], 0));
    game.see(watcher, player);
    game.app.update();
    assert_eq!(
        opcodes(&peer),
        [AchievementUpdate::ID, TitleUpdate::ID, TitleResponse::ID]
    );
    assert_eq!(
        received::<TitleResponse>(&other),
        [TitleResponse::Worn { unique_id: 1, title: 5 }]
    );
    game.app.update();
    assert!(opcodes(&peer).is_empty());

    // Another world. The others get the title with the spawn.
    for state in [SpawningState::Loading, SpawningState::Finished] {
        game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = state;
        game.app.update();
    }
    assert_eq!(
        opcodes(&peer),
        [AchievementUpdate::ID, TitleUpdate::ID, TitleResponse::ID]
    );
    assert!(opcodes(&other).is_empty());

    // Level 95 opens the second achievement.
    game.app.world_mut().entity_mut(player).insert(Leveled::new(95, 95));
    game.app.update();
    let conditions = [44, 45]
        .map(|condition| AchievementCondition {
            achievement: 18,
            condition,
        })
        .to_vec();
    assert_eq!(
        received::<AchievementUpdate>(&peer),
        [AchievementUpdate::Opened { conditions }]
    );
}

#[test]
fn the_list_shows_progress_and_finished_achievements() {
    let stored = Stored {
        owned: [8].into(),
        worn: 0,
        progress: [(45, 2)].into(),
        ..default()
    };
    let state = |level| {
        rows(&rules(), &stored, level)
            .iter()
            .map(|row| {
                (
                    row.achievement,
                    row.state,
                    row.progress.iter().map(|p| p.amount).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(state(1), [(18, AchievementState::Complete, vec![0, 2])]);
    assert_eq!(state(70)[0], (13, AchievementState::Open, vec![0]));
}

#[test]
fn only_an_owned_title_is_worn_and_everybody_sees_it() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, 70, owning(&[5], 0));
    let (watcher, near) = game.join(2, 1, owning(&[], 0));
    let (_, far) = game.join(3, 1, owning(&[], 0));
    game.see(watcher, player);
    game.app.update();
    for peer in [&peer, &near, &far] {
        opcodes(peer);
    }
    for foreign in [8, 1, u32::MAX] {
        game.send(player, TitleRequest::Wear { title: foreign });
        assert!(game.waiting() == 0 && opcodes(&peer).is_empty(), "{foreign}");
    }
    game.send(player, TitleRequest::Wear { title: 5 });
    assert_eq!(game.worn(player), 0, "nothing shows before it is stored");
    game.answer_wear(5);
    let worn = [TitleResponse::Worn { unique_id: 1, title: 5 }];
    assert_eq!(received::<TitleResponse>(&peer), worn);
    assert_eq!(received::<TitleResponse>(&near), worn);
    assert!(opcodes(&far).is_empty());
    game.send(player, TitleRequest::Wear { title: 0 });
    game.answer_wear(0);
    assert_eq!(game.worn(player), 0);
    assert_eq!(
        received::<TitleResponse>(&near),
        [TitleResponse::Worn { unique_id: 1, title: 0 }]
    );
}

#[test]
fn a_kill_counts_only_for_an_open_achievement() {
    let mut game = Game::new();
    let (low, _low) = game.join(1, 69, owning(&[], 0));
    let (done, _done) = game.join(2, 70, owning(&[5], 0));
    let (player, peer) = game.join(3, 70, owning(&[], 0));
    game.app.update();
    opcodes(&peer);
    game.kill(low, SNAKE);
    game.kill(done, SNAKE);
    game.kill(player, 1);
    assert_eq!(game.waiting(), 0);
    game.kill(player, SNAKE);
    game.kill(player, SNAKE);
    assert_eq!(game.waiting(), 1, "one kill is enough, so the second is not stored");
    assert!(opcodes(&peer).is_empty());
    game.answer_kill(Credit {
        amount: 1,
        gained: true,
    });
    assert_eq!(
        opcodes(&peer),
        [AchievementUpdate::ID, AchievementUpdate::ID, TitleUpdate::ID]
    );
    game.kill(player, SNAKE);
    assert_eq!(game.waiting(), 0);
}

#[test]
fn trades_and_arena_wins_count_for_their_own_title() {
    let mut game = Game::new();
    let rules = Catalog::parse(
        "2\tA\t0\tX\t0\t0\r\n3\tB\t0\tX\t0\t0\r\n11\tC\t3\tX\t0\t0\r\n",
        "7\tA\t20\t0\t0\ta\tb\t0\t1\r\n10\tB\t20\t0\t0\ta\tb\t0\t1\r\n25\tC\t20\t3\t0\ta\tb\t0\t1\r\n",
        "7\t2\r\n10\t3\r\n25\t11\r\n",
        "14\t7\t100\t21\t1\r\n17\t10\t100\t22\t1\r\n5\t25\t200\t17\t1\r\n",
        "",
        "",
        "",
    );
    game.app.insert_resource(Rules(Arc::new(rules)));
    let (player, _peer) = game.join(1, 20, owning(&[], 0));
    let (low, _low) = game.join(2, 19, owning(&[], 0));
    game.app.update();
    for (deed, condition) in [
        (Deed::Consignment, 14),
        (Deed::TargetTrade, 17),
        (Deed::BattleArenaWin, 5),
    ] {
        for player in [player, low] {
            game.app.world_mut().write_message(Achieved { player, deed });
        }
        game.app.update();
        let waiting = std::mem::take(&mut game.app.world_mut().resource_mut::<Pending>().0);
        assert!(
            matches!(&waiting[..], [Waiting { player: who, change: Change::Count { condition: id, .. } }]
            if *who == player && *id == condition)
        );
    }
}

#[test]
fn a_failed_change_reads_the_titles_again() {
    let mut game = Game::new();
    let (player, _peer) = game.join(1, 70, owning(&[5], 0));
    game.app.update();
    game.send(player, TitleRequest::Wear { title: 5 });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while game.app.world().get::<Titles>(player).is_some() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
        game.app.update();
    }
    game.app.update();
    assert!(game.app.world().get::<Loading>(player).is_some());
    assert_eq!(game.waiting(), 0);
}

#[test]
fn foreign_titles_are_not_announced_for_a_chat_line() {
    use silkroad_protocol::chat::ChatMessage;
    let mut game = Game::new();
    let (player, _peer) = game.join(1, 70, owning(&[5], 0));
    game.app.update();
    let line = ChatMessage {
        target: ChatTarget::All,
        index: 0,
        contains_link: true,
        unknown: 0,
        recipient: None,
        message: "\u{2}5\u{3}".into(),
    };
    for (titles, linked) in [
        (vec![5, 8], false),
        (vec![5; 4], false),
        (vec![], false),
        (vec![5], true),
    ] {
        game.send(
            player,
            TitleRequest::Link {
                target: ChatTarget::All,
                recipient: None,
                titles,
            },
        );
        let claimed = game.app.world_mut().resource_mut::<ItemLinks>().claim(player, &line);
        assert_eq!(claimed.is_some(), linked);
    }
}

/// The client asserts and drops 3612 kind 1 and 3 for an achievement that it
/// has not got in a list.
#[test]
fn a_kill_stored_during_a_teleport_shows_in_the_next_list() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, 70, owning(&[], 0));
    game.app.update();
    game.kill(player, SNAKE);
    opcodes(&peer);
    game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Loading;
    game.answer_kill(Credit {
        amount: 1,
        gained: true,
    });
    assert!(opcodes(&peer).is_empty());
    game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    let progress = vec![AchievementProgress {
        condition: 26,
        amount: 1,
    }];
    let rows = vec![AchievementRow {
        achievement: 13,
        state: AchievementState::Complete,
        progress,
    }];
    assert_eq!(received::<AchievementUpdate>(&peer), [AchievementUpdate::List { rows }]);
    assert!(game.app.world().get::<Titles>(player).unwrap().owns(5));
}

#[test]
fn a_kill_that_raises_the_level_opens_the_achievement_first() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, 69, owning(&[], 0));
    game.app.update();
    opcodes(&peer);
    // The new level and the stored kill arrive in the same tick.
    game.app.world_mut().entity_mut(player).insert(Leveled::new(70, 70));
    let (send, result) = oneshot::channel();
    send.send(Ok(Credit {
        amount: 1,
        gained: true,
    }))
    .unwrap();
    let change = Change::Count {
        achievement: 0,
        condition: 26,
        result,
    };
    game.app
        .world_mut()
        .resource_mut::<Pending>()
        .0
        .push(Waiting { player, change });
    game.app.update();
    assert_eq!(
        received::<AchievementUpdate>(&peer),
        [
            AchievementUpdate::Opened {
                conditions: vec![AchievementCondition {
                    achievement: 13,
                    condition: 26
                }]
            },
            AchievementUpdate::Progress {
                progress: AchievementProgress {
                    condition: 26,
                    amount: 1
                }
            },
            AchievementUpdate::Completed { achievement: 13 },
        ]
    );
}

#[test]
fn a_title_taken_off_during_a_teleport_is_off_afterwards() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, 70, owning(&[5], 5));
    game.app.update();
    game.send(player, TitleRequest::Wear { title: 0 });
    opcodes(&peer);
    game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Loading;
    game.answer_wear(0);
    assert!(opcodes(&peer).is_empty());
    game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    assert_eq!(
        received::<TitleResponse>(&peer),
        [TitleResponse::Worn { unique_id: 1, title: 0 }]
    );
}

#[test]
fn crafted_title_crest_reloads_as_a_consumable() {
    use silkroad_agent_persistence::CharacterWorldItem;
    use silkroad_game_base::ItemTypeData;

    let mut reference = ticket(44137, "ITEM_ETC_MK_HIGH_ACM_TITLE_259", 1).reference.clone();
    reference.common.type_id = TypeId(3, 3, 12, 10);
    let row = CharacterWorldItem {
        slot: 17,
        reference_id: 44137,
        amount: 1,
        variance: None,
        upgrade_level: 0,
        durability: None,
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    };
    let restored = PlayerInventory::stored_item(Box::leak(Box::new(reference)), &row).unwrap();
    assert!(matches!(restored.type_data, ItemTypeData::Consumable { amount: 1 }));
    assert!(restored.reference.common.type_id == TypeId(3, 3, 12, 10));
}

/// Needs a disposable database with all migrations. Nothing here ran it.
fn crest_item(amount: u32) -> silkroad_game_base::Item {
    let mut item = ticket(41315, "ITEM_ETC_TITLE_SURVIVALARENA", amount);
    let mut reference = item.reference.clone();
    reference.common.type_id = TypeId(3, 3, 12, 9);
    reference.linked_skill = Some("TITLE_TIMED".into());
    item.reference = Box::leak(Box::new(reference));
    item
}

fn using(extra: Vec<u8>) -> ItemUseRequest {
    ItemUseRequest { slot: 20, type_id: TypeId(3, 3, 12, 9).to_packed_le_bytes(), extra }
}

fn settle_crest(game: &mut Game, outcome: crest::Outcome) {
    let (send, receive) = oneshot::channel();
    send.send(outcome).unwrap();
    game.app.world_mut().resource_mut::<crest::Jobs>().answer_for_test(receive);
    game.app.update();
}

#[test]
fn a_crest_gives_its_title_for_a_time() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, 1, owning(&[], 0));
    let (watcher, near) = game.join(2, 1, owning(&[], 0));
    game.see(watcher, player);
    game.app.world_mut().entity_mut(player).insert((bag(&[(20, crest_item(2))]), Health::new(100)));
    game.app.update();
    opcodes(&peer);
    opcodes(&near);
    let ask = |game: &mut Game, extra| {
        game.app.world_mut().write_message(PlayerInputEvent::new(player, using(extra)));
        game.app.update();
    };
    let busy = |game: &Game| game.app.world().get::<PlayerInventory>(player).unwrap().busy();
    ask(&mut game, vec![1]);
    assert_eq!(received::<ItemUseResponse>(&peer), [ItemUseResponse::Failure { error_code: 0x1803 }]);
    ask(&mut game, vec![]);
    assert!(busy(&game) && opcodes(&peer).is_empty(), "nothing shows before it is stored");
    ask(&mut game, vec![]);
    assert_eq!(received::<ItemUseResponse>(&peer), [ItemUseResponse::Failure { error_code: 0x181E }]);
    settle_crest(&mut game, crest::Outcome::Refused);
    assert!(!busy(&game));
    opcodes(&peer);
    ask(&mut game, vec![]);
    settle_crest(&mut game, crest::Outcome::Done);
    assert!(!busy(&game));
    let gained = received::<TitleUpdate>(&peer);
    assert!(matches!(&gained[..], [TitleUpdate::Gained { title: OwnedTitle { title: 9, remaining: Some(3590..=3600) } }]));
    ask(&mut game, vec![]);
    assert_eq!(received::<ItemUseResponse>(&peer), [ItemUseResponse::Failure { error_code: 0x183E }], "the second one stays");

    game.send(player, TitleRequest::Wear { title: 9 });
    game.answer_wear(9);
    assert_eq!(received::<TitleResponse>(&near), [TitleResponse::Worn { unique_id: 1, title: 9 }]);
    opcodes(&peer);
    // The time ends while another choice is on its way.
    game.send(player, TitleRequest::Wear { title: 9 });
    game.app.world_mut().get_mut::<Titles>(player).unwrap().stored.ends.insert(9, Instant::now());
    game.app.update();
    assert_eq!(received::<TitleUpdate>(&peer), [TitleUpdate::Lost { title: 9 }]);
    assert_eq!(received::<TitleResponse>(&near), [TitleResponse::Worn { unique_id: 1, title: 0 }]);
    game.answer_wear(9);
    assert_eq!(game.worn(player), 0);
}

#[test]
#[ignore = "set SILKROAD_TEST_DATABASE_URL to a disposable migrated database"]
fn stored_kills_give_one_title() {
    on_test_schema("titles", |pool| async move {
        for table in ["character_titles", "character_title_progress"] {
            sqlx::raw_sql(&format!("CREATE TABLE {table} (LIKE public.{table} INCLUDING ALL)"))
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::raw_sql(
            "CREATE TABLE character_worn_title (character_id integer PRIMARY KEY, title_id integer NOT NULL,
             FOREIGN KEY (character_id, title_id) REFERENCES character_titles(character_id, title_id))",
        )
        .execute(&pool)
        .await
        .unwrap();
        let rules = rules();
        let temple = &rules.achievements[1];
        assert!(wear(&pool, 11, 8).await.is_err(), "not owned");
        assert_eq!(
            credit(&pool, 11, temple, 45, 1).await.unwrap(),
            Credit {
                amount: 1,
                gained: false
            }
        );
        assert_eq!(
            credit(&pool, 11, temple, 44, 1).await.unwrap(),
            Credit {
                amount: 1,
                gained: false
            }
        );
        assert_eq!(
            credit(&pool, 11, temple, 45, 1).await.unwrap(),
            Credit {
                amount: 2,
                gained: true
            }
        );
        assert_eq!(
            credit(&pool, 11, temple, 45, 1).await.unwrap(),
            Credit {
                amount: 2,
                gained: true
            }
        );
        wear(&pool, 11, 8).await.unwrap();
        let stored = store::load(&pool, 11).await.unwrap();
        assert_eq!((stored.owned, stored.worn), ([8].into(), 8));
        assert_eq!(stored.progress, [(44, 1), (45, 2)].into());
        wear(&pool, 11, 0).await.unwrap();
        assert_eq!(store::load(&pool, 11).await.unwrap().worn, 0);
        assert_eq!(store::load(&pool, 22).await.unwrap(), Stored::default());
        let mut goal = Achievement {
            id: 4,
            title: None,
            level: 1,
            conditions: vec![catalog::Condition {
                id: 2,
                deed: Deed::EarnGold,
                amount: 100_000_000,
            }],
        };
        assert_eq!(
            credit(&pool, 22, &goal, 2, 99_999_999).await.unwrap().amount,
            99_999_999
        );
        assert!(!store::load(&pool, 22).await.unwrap().completed(&goal));
        assert_eq!(
            credit(&pool, 22, &goal, 2, 6).await.unwrap(),
            Credit {
                amount: 100_000_000,
                gained: true
            }
        );
        let reloaded = store::load(&pool, 22).await.unwrap();
        assert!(reloaded.completed(&goal) && reloaded.owned.is_empty());
        assert!(!store::load(&pool, 11).await.unwrap().completed(&goal));
        goal.title = Some(1);
        goal.id = 3;
        goal.conditions[0] = catalog::Condition {
            id: 1,
            deed: Deed::SpendGold,
            amount: 100_000_000,
        };
        assert!(credit(&pool, 22, &goal, 1, 100_000_000).await.unwrap().gained);
        wear(&pool, 22, 1).await.unwrap();
        assert_eq!(store::load(&pool, 22).await.unwrap().worn, 1);
        assert!(wear(&pool, 11, 1).await.is_err());

        // A crest and its item go together, and the time ends in the database too.
        sqlx::raw_sql(
            "DROP TABLE character_items CASCADE;
             CREATE TABLE character_items(character_id int,slot smallint,item_obj_id int,amount smallint);
             INSERT INTO character_items VALUES(33,20,41315,2);
             ALTER TABLE character_worn_title DROP CONSTRAINT character_worn_title_character_id_title_id_fkey;
             ALTER TABLE character_worn_title ADD FOREIGN KEY (character_id, title_id)
                 REFERENCES character_titles(character_id, title_id) ON DELETE CASCADE",
        )
        .execute(&pool)
        .await
        .unwrap();
        let inventory = |amount| bag(&[(20, crest_item(amount))]);
        let use_one = async |amount| {
            let item = Spend::at(&inventory(amount), 20, |_| true).unwrap();
            let mut tx = pool.begin().await.unwrap();
            let outcome = crest::write(&mut tx, 33, HOUR, item).await.unwrap();
            if outcome == crest::Outcome::Done { tx.commit().await.unwrap() } else { tx.rollback().await.unwrap() }
            outcome
        };
        assert_eq!(use_one(1).await, crest::Outcome::Reload, "the stored stack is another one");
        assert!(store::load(&pool, 33).await.unwrap().owned.is_empty());
        assert_eq!(use_one(2).await, crest::Outcome::Done);
        assert_eq!(use_one(1).await, crest::Outcome::Refused, "it still has the title");
        wear(&pool, 33, 9).await.unwrap();
        let stored = store::load(&pool, 33).await.unwrap();
        assert_eq!((stored.owned.clone(), stored.worn), ([9].into(), 9));
        assert!((3590..=3600).contains(&stored.shown(9).remaining.unwrap()));
        sqlx::query("UPDATE character_titles SET expires_at=now() WHERE character_id=33").execute(&pool).await.unwrap();
        assert_eq!(store::load(&pool, 33).await.unwrap(), Stored::default());
        assert_eq!(use_one(1).await, crest::Outcome::Done, "the last one, after the time");
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM character_items").fetch_one(&pool).await.unwrap();
        assert_eq!(left, 0);
    });
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn active_client_achievements_and_title_rewards() {
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
    let rules = catalog::read(&media).unwrap();
    let items = silkroad_data::itemdata::load_item_map(&media).unwrap();
    let days = |days: u64| Duration::from_secs(days * 86400);
    for (item, title, lasts) in
        [(41315, 14, days(28)), (41339, 15, days(28)), (41340, 16, days(28)), (41341, 17, days(28)), (44137, 284, days(10))]
    {
        let reference = items.find_id(item).unwrap();
        assert_eq!(PlayerInventory::uses_equipment_data(reference), Some(false), "crest {item}");
        let named = reference.linked_skill.as_deref().unwrap();
        assert_eq!(rules.timed[named], Timed { id: title, lasts }, "{item}");
    }
    let rules = rules.achievements;
    for (title, deed, amount) in [
        (2, Deed::Consignment, 100),
        (3, Deed::TargetTrade, 100),
        (11, Deed::BattleArenaWin, 200),
    ] {
        let achievement = rules.iter().find(|a| a.title == Some(title)).unwrap();
        assert!(matches!(&achievement.conditions[..], [only] if only.deed == deed && only.amount == amount));
    }
    let mut titles: Vec<_> = rules.iter().filter_map(|a| a.title).collect();
    titles.sort_unstable();
    assert_eq!(titles, [1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 136, 137]);
    assert_eq!(rules.len(), 32);
    assert_eq!(rules.iter().map(|a| a.conditions.len()).sum::<usize>(), 62);
    assert!(rules.iter().all(|a| !a.conditions.is_empty() && a.id != 12));
    assert_eq!(
        rules[0].conditions[0].deed,
        Deed::UseItem(silkroad_definitions::TypeId(3, 3, 1, 1).to_packed_le_bytes())
    );
    assert_eq!(
        rules.iter().find(|a| a.id == 11).unwrap().conditions[0].deed,
        Deed::ReachLevel(120)
    );
}

#[test]
fn real_level_and_consumption_finish_without_fake_titles() {
    let mut game = Game::new();
    let mut rules = Catalog::default();
    for (id, deed) in [
        (11, Deed::ReachLevel(120)),
        (1, Deed::UseItem(TypeId(3, 3, 1, 1).to_packed_le_bytes())),
        (31, Deed::StyriaWin),
    ] {
        rules.achievements.push(Achievement {
            id,
            title: None,
            level: 1,
            conditions: vec![catalog::Condition { id, deed, amount: 1 }],
        });
    }
    game.app.insert_resource(Rules(Arc::new(rules)));
    let (player, peer) = game.join(1, 120, owning(&[], 0));
    game.app.update();
    opcodes(&peer);
    assert_eq!(game.waiting(), 1);
    game.answer_kill(Credit {
        amount: 1,
        gained: true,
    });
    assert_eq!(opcodes(&peer), [AchievementUpdate::ID, AchievementUpdate::ID]);
    for deed in [
        Deed::BattleArenaWin,
        Deed::UseItem(TypeId(3, 3, 1, 2).to_packed_le_bytes()),
        Deed::UseItem(TypeId(3, 3, 1, 1).to_packed_le_bytes()),
    ] {
        game.app.world_mut().write_message(Achieved { player, deed });
    }
    game.app.update();
    assert_eq!(game.waiting(), 1);
    game.answer_kill(Credit {
        amount: 1,
        gained: true,
    });
    assert_eq!(opcodes(&peer), [AchievementUpdate::ID, AchievementUpdate::ID]);
    let stored = &game.app.world().get::<Titles>(player).unwrap().stored;
    assert_eq!(stored.progress, [(1, 1), (11, 1)].into());
    assert!(stored.owned.is_empty());
}

#[test]
fn a_returning_players_saved_title_reaches_early_observers() {
    let mut game = Game::new();
    let (player, own) = game.join(1, 70, owning(&[5], 5));
    let (watcher, near) = game.join(2, 1, owning(&[], 0));
    game.see(watcher, player);
    game.app.update();
    let worn = [TitleResponse::Worn { unique_id: 1, title: 5 }];
    assert_eq!(received::<TitleResponse>(&own), worn);
    assert_eq!(received::<TitleResponse>(&near), worn);
    game.app.update();
    assert!(opcodes(&near).is_empty());
}

#[test]
fn login_balance_and_transfers_do_not_earn_a_spending_title() {
    use crate::comp::gold::GoldPouch;
    let mut game = Game::new();
    game.app.insert_resource(Rules(Arc::new(Catalog {
        achievements: vec![Achievement {
            id: 3,
            title: Some(1),
            level: 1,
            conditions: vec![catalog::Condition {
                id: 1,
                deed: Deed::SpendGold,
                amount: 100_000_000,
            }],
        }],
        ..default()
    })));
    let (player, _peer) = game.join(1, 90, owning(&[], 0));
    game.app
        .world_mut()
        .entity_mut(player)
        .insert(GoldPouch::new(300_000_000));
    game.app.update();
    game.app
        .world_mut()
        .get_mut::<GoldPouch>(player)
        .unwrap()
        .transfer(200_000_000);
    game.app.update();
    assert_eq!(game.waiting(), 0);
    game.app
        .world_mut()
        .get_mut::<GoldPouch>(player)
        .unwrap()
        .spend(100_000_000);
    game.app.update();
    assert_eq!(game.waiting(), 1);
    game.answer_kill(Credit {
        amount: 100_000_000,
        gained: true,
    });
    assert!(game.app.world().get::<Titles>(player).unwrap().owns(1));
}
