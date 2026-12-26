use super::*;
use crate::chat::fixture::{join, received};
use crate::comp::npc::NpcMenu;
use crate::config::FortressOwners;
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalPosition};
use silkroad_protocol::world::WorldReset;
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

const MANAGER: u32 = 900;
const JANGAN_SMITH: u32 = 2003;

fn inside(region: u16) -> Position {
    let place = LocalPosition(Region::new(region), cgmath::Vector3::new(500.0, 0.0, 500.0));
    Position::new(place.to_global(), Heading(0.0))
}

fn holding(guild: u32, rate: u8) -> Holding {
    Holding { guild, name: "Dawn".into(), master: "P1".into(), rate, alliance: 5, allies: [guild, 8].into(), ..default() }
}

/// Guild 7 owns Jangan. The pool points at a closed port.
fn game(on: bool) -> (App, Arc<Runtime>) {
    catalog::set_regions_for_test();
    let runtime = Arc::new(Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.fortress_war = on;
    let mut app = App::new();
    app.insert_resource(config)
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(ServerId(1))
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .init_resource::<Directory>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .init_resource::<Time<Real>>()
        .add_message::<ClientDisconnectedEvent>();
    install(&mut app);
    app.insert_resource(Fortresses {
        owned: Some(BTreeMap::from([(1, holding(7, 10))])),
        reading: None,
        next: Duration::MAX,
    });
    (app, runtime)
}

/// Stands at the manager inside the Jangan fortress.
fn visitor(app: &mut App, id: u32, guild: Option<u32>) -> (Entity, DetachedPeer) {
    let npc = NPC { raw_heading: 0, menu: NpcMenu::Special, option_mask: 1 << NPC_MENU_BIT_MANAGER, travel: None };
    let manager = app.world_mut().spawn((GameEntity { unique_id: MANAGER, ref_id: 19521 }, inside(17990), npc)).id();
    let (entity, peer) = join(app, id, &format!("P{id}"));
    app.world_mut().entity_mut(entity).insert((
        Health::new(100),
        inside(17990),
        GoldPouch::new(1_000),
        PlayerInventory::for_test(49),
        Target::for_test(manager),
        GameEntity { unique_id: id, ref_id: 1907 },
        Visibility::with_radius(100.0),
        GoalTracker::default(),
        AgentStateQueue::default(),
        ActiveStatusEffects::default(),
    ));
    if let Some(guild) = guild {
        app.world_mut().resource_mut::<Directory>().0.insert(entity, (guild, "Dawn".into()));
    }
    (entity, peer)
}

fn ask(app: &mut App, player: Entity, action: Manage) {
    app.world_mut().write_message(PlayerInputEvent::new(player, ManageRequest { npc: MANAGER, action }));
    app.update();
}

fn refused(kind: u8, error: u16) -> Vec<ManageReply> {
    vec![ManageReply::Refused { kind, error }]
}

#[test]
fn regions_name_their_fortress() {
    let text = "\u{feff}17990\t1\t2\tFORT_JA_AREA\r\n-32761\t1\t2\tFORT_BJ_AREA\r\n25000\t1\t2\tJANGAN\r\nx\n";
    assert_eq!(catalog::regions(text), HashMap::from([(17990, 1), (32775, 6)]));
    assert_eq!(catalog::entered_by(153).unwrap().id, 3);
    assert!(catalog::entered_by(46).is_none(), "the way out");
    assert!(catalog::entered_by(65_536 + 49).is_none());
    assert_eq!(npc_options("NPC_CH_FORTRESS_MANAGER1"), 1 << 0x33);
    assert_eq!(npc_options("NPC_CH_FORTRESS_OFFICIAL"), 0);
}

#[test]
fn taxes_round_down_and_never_exceed_the_price() {
    assert_eq!(tax_on(100, 20), 20);
    assert_eq!(tax_on(99, 10), 9);
    assert_eq!(tax_on(4, 20), 0);
    assert_eq!(tax_on(1_000, 0), 0);
    assert!(tax_on(u64::MAX, 20) < u64::MAX);
}

#[test]
fn only_strangers_pay_taxes() {
    let (mut app, _runtime) = game(true);
    let (own, _a) = visitor(&mut app, 1, Some(7));
    let (ally, _b) = visitor(&mut app, 2, Some(8));
    let (other, _c) = visitor(&mut app, 3, Some(9));
    let (alone, _d) = visitor(&mut app, 4, None);
    let mut state = bevy::ecs::system::SystemState::<Taxes>::new(app.world_mut());
    let taxes = state.get(app.world()).unwrap();
    let pay_for = |pieces, player, shop, before, now| {
        let mut gold = GoldPouch::new(now);
        let tax = taxes.collect(player, shop, pieces, before, &mut gold);
        (tax.map(|tax| tax.map(|tax| (tax.fortress, tax.amount))).map_err(drop), gold.amount())
    };
    let pay = |player, shop, before, now| pay_for(1, player, shop, before, now);
    // Ten for 19 each: the window shows 20 each, so 200 and not 209.
    assert_eq!(pay_for(10, other, JANGAN_SMITH, 1_000, 810), (Ok(Some((1, 10))), 800));
    assert_eq!(pay_for(10, other, JANGAN_SMITH, 810, 1_000), (Ok(Some((1, 10))), 990));
    assert_eq!(pay_for(10, other, JANGAN_SMITH, 1_000, 910), (Ok(None), 910), "9 each is free of tax");
    for free in [own, ally] {
        assert_eq!(pay(free, JANGAN_SMITH, 1_000, 900), (Ok(None), 900));
    }
    for player in [other, alone] {
        // A purchase and a sale for 100.
        assert_eq!(pay(player, JANGAN_SMITH, 1_000, 900), (Ok(Some((1, 10))), 890));
        assert_eq!(pay(player, JANGAN_SMITH, 900, 1_000), (Ok(Some((1, 10))), 990));
        assert_eq!(pay(player, JANGAN_SMITH, 109, 9).0, Err(()), "too little gold");
        assert_eq!(pay(player, 2072, 1_000, 900), (Ok(None), 900), "nobody owns Hotan");
        assert_eq!(pay(player, 2010, 1_000, 900), (Ok(None), 900), "trade goods");
    }
}

#[test]
fn only_the_owner_and_its_allies_enter() {
    let (mut app, _runtime) = game(true);
    let (own, _a) = visitor(&mut app, 1, Some(7));
    let (ally, _b) = visitor(&mut app, 2, Some(8));
    let (other, _c) = visitor(&mut app, 3, Some(9));
    let (alone, _d) = visitor(&mut app, 4, None);
    let bag = PlayerInventory::for_test(49);
    let mut state = bevy::ecs::system::SystemState::<Entrance>::new(app.world_mut());
    let entrance = state.get(app.world()).unwrap();
    assert_eq!(entrance.refusal(own, &bag, 49), None);
    assert_eq!(entrance.refusal(ally, &bag, 51), None);
    for player in [other, alone] {
        assert_eq!(entrance.refusal(player, &bag, 49), Some(codes::GATE_NOT_OWNER));
        assert_eq!(entrance.refusal(player, &bag, 46), None, "the way out");
    }
    assert_eq!(entrance.refusal(own, &bag, 153), Some(codes::GATE_NOT_OWNER), "nobody owns Hotan");
}

#[test]
fn every_client_gets_the_whole_list_once() {
    let (mut app, _runtime) = game(true);
    let (_, peer) = visitor(&mut app, 1, None);
    app.update();
    app.update();
    let news = received::<FortressNews>(&peer);
    let [FortressNews::List { fortresses, state: 4, applied: 0 }] = &news[..] else { panic!("{news:?}") };
    assert_eq!(fortresses.iter().map(|row| row.fortress).collect::<Vec<_>>(), [1, 3, 4, 6]);
    assert_eq!((fortresses[0].guild.as_str(), fortresses[0].guild_id, fortresses[0].alliance), ("Dawn", 7, 5));
    assert_eq!(fortresses[1], FortressRow { fortress: 3, ..default() });
}

#[test]
fn the_manager_checks_every_request() {
    let (mut app, _runtime) = game(true);
    let (own, peer) = visitor(&mut app, 1, Some(7));
    let (other, stranger) = visitor(&mut app, 2, Some(8));
    let next = |app: &mut App, player, action, peer: &DetachedPeer| {
        app.world_mut().resource_mut::<Work>().attempts = Throttle::new(5, Duration::from_secs(1));
        ask(app, player, action);
        received::<ManageReply>(peer)
    };
    let look = Manage::Tax { fortress: 1 };
    assert_eq!(next(&mut app, other, look.clone(), &stranger), refused(0, codes::NOT_MASTER));
    assert_eq!(next(&mut app, own, Manage::Tax { fortress: 3 }, &peer), refused(0, codes::WRONG_STATE), "not in there");
    for rate in [-1, 21, i16::MAX] {
        let request = Manage::SetRate { fortress: 1, rate };
        assert_eq!(next(&mut app, own, request, &peer), refused(1, codes::RATE_NOT_ALLOWED));
    }
    let nothing = Manage::Levy { fortress: 1, amount: 0 };
    assert_eq!(next(&mut app, own, nothing, &peer), refused(2, codes::WRONG_STATE));
    let long = Manage::SetIntroduction { fortress: 1, text: "x".repeat(101) };
    assert_eq!(next(&mut app, own, long, &peer), refused(0x1a, codes::INTRODUCTION_TOO_LONG));
    let empty = Manage::Employed { fortress: 1 };
    assert_eq!(next(&mut app, own, empty, &peer), [ManageReply::Employed { mask: 0 }]);
    let employ = Manage::Employ { fortress: 1, npc: 2 };
    assert_eq!(next(&mut app, own, employ, &peer), refused(4, codes::WRONG_STATE));
    assert!(app.world().resource::<Work>().jobs.is_empty(), "nothing reached the database");

    app.world_mut().entity_mut(own).insert(inside(14661));
    assert_eq!(next(&mut app, own, look.clone(), &peer), refused(0, codes::WRONG_STATE), "too far away");
    app.world_mut().entity_mut(own).insert((inside(17990), Health::new(0)));
    assert_eq!(next(&mut app, own, look, &peer), refused(0, codes::WRONG_STATE), "dead");
}

fn run_until_idle(app: &mut App) {
    let started = std::time::Instant::now();
    while !app.world().resource::<Work>().jobs.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20), "never settled");
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
}

#[test]
fn a_levy_locks_the_bag_and_a_failure_changes_nothing() {
    let (mut app, _runtime) = game(true);
    let (own, peer) = visitor(&mut app, 1, Some(7));
    ask(&mut app, own, Manage::Levy { fortress: 1, amount: 50 });
    assert!(app.world().get::<PlayerInventory>(own).unwrap().busy());
    ask(&mut app, own, Manage::Levy { fortress: 1, amount: 50 });
    assert_eq!(received::<ManageReply>(&peer), refused(2, codes::WRONG_STATE), "one at a time");
    run_until_idle(&mut app);
    assert_eq!(received::<ManageReply>(&peer), refused(2, codes::WRONG_STATE), "no database");
    assert_eq!(app.world().get::<GoldPouch>(own).unwrap().amount(), 1_000);
    assert!(!app.world().get::<PlayerInventory>(own).unwrap().busy());
}

/// Replaces the database by this answer.
fn answer(app: &mut App, settled: Option<Settled>) {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    match &mut app.world_mut().resource_mut::<Work>().jobs[0].result {
        Pending::Plain(result) => *result = receiver,
        Pending::Wallet(write) => write.result = receiver,
    }
    match settled {
        Some(settled) => sender.send(settled).unwrap(),
        None => drop(sender),
    }
}

/// Files the request in the same tick as its answer, before `settle` ran again.
fn ask_and_answer(app: &mut App, player: Entity, action: Manage, settled: Option<Settled>) {
    ask(app, player, action);
    answer(app, settled);
    app.update();
}

#[test]
fn gold_and_rate_follow_the_commit() {
    let (mut app, _runtime) = game(true);
    let (own, peer) = visitor(&mut app, 1, Some(7));
    let (_, stranger) = visitor(&mut app, 2, None);
    ask_and_answer(&mut app, own, Manage::Levy { fortress: 1, amount: 50 }, Some(Settled::Levied(50)));
    assert_eq!(app.world().get::<GoldPouch>(own).unwrap().amount(), 1_050);
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Levied { amount: 50 }]);

    received::<FortressNews>(&stranger);
    ask_and_answer(&mut app, own, Manage::SetRate { fortress: 1, rate: 15 }, Some(Settled::Rate(15)));
    assert_eq!(app.world().resource::<Fortresses>().rate_at(JANGAN_SMITH), 15);
    assert_eq!(received::<FortressNews>(&stranger), [FortressNews::TaxRate { fortress: 1, rate: 15 }]);
}

#[test]
fn an_unknown_levy_ends_the_session_with_the_bag_locked() {
    let (mut app, _runtime) = game(true);
    let (own, _peer) = visitor(&mut app, 1, Some(7));
    ask_and_answer(&mut app, own, Manage::Levy { fortress: 1, amount: 50 }, None);
    assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
    assert!(app.world().get::<PlayerInventory>(own).unwrap().busy());
    assert_eq!(app.world().get::<GoldPouch>(own).unwrap().amount(), 1_000);
    assert!(app.world().resource::<VitalWrites>().held(1));
    app.world_mut().despawn(own);
    app.update();
    assert!(app.world().resource::<Work>().jobs.is_empty());
    assert!(!app.world().resource::<VitalWrites>().held(1));
}

#[test]
fn returning_needs_an_own_fortress() {
    let (mut app, _runtime) = game(true);
    let (own, peer) = visitor(&mut app, 1, Some(7));
    let (ally, friend) = visitor(&mut app, 2, Some(8));
    let ask = |app: &mut App, player, peer: &DetachedPeer, fortress| {
        app.world_mut().write_message(PlayerInputEvent::new(player, FortressReturn { fortress }));
        app.update();
        assert!(received::<WorldReset>(peer).is_empty());
    };
    let error = |peer: &DetachedPeer| peer.sent().map(|packet| packet.into_packet::<FortressReturnReply>().ok());
    app.update();
    received::<FortressNews>(&peer);
    received::<FortressNews>(&friend);
    app.world_mut().write_message(PlayerInputEvent::new(ally, FortressReturn { fortress: 1 }));
    app.update();
    assert_eq!(error(&friend), Some(Some(FortressReturnReply::Failure { error: codes::RETURN_NO_FORTRESS })));
    app.world_mut().write_message(PlayerInputEvent::new(own, FortressReturn { fortress: 3 }));
    app.update();
    assert_eq!(error(&peer), Some(Some(FortressReturnReply::Failure { error: codes::RETURN_NO_FORTRESS })));
    app.world_mut().resource_mut::<Work>().returned.insert(1, Duration::ZERO);
    app.world_mut().write_message(PlayerInputEvent::new(own, FortressReturn { fortress: 1 }));
    app.update();
    assert_eq!(error(&peer), Some(Some(FortressReturnReply::Failure { error: codes::RETURN_NOT_YET })));
    let mut stunned = ActiveStatusEffects::default();
    assert!(held(true, &stunned) && !held(false, &stunned), "a match keeps its players");
    stunned.bad_status.apply(silkroad_game_base::BadStatusType::Stun, 5_000, 0, 1, 0);
    app.world_mut().entity_mut(own).insert(stunned);
    app.world_mut().write_message(PlayerInputEvent::new(own, FortressReturn { fortress: 1 }));
    app.update();
    assert_eq!(error(&peer), Some(Some(FortressReturnReply::Failure { error: codes::RETURN_NOT_ALLOWED })));
    app.world_mut().entity_mut(own).insert((ActiveStatusEffects::default(), Health::new(0)));
    ask(&mut app, own, &peer, 1);
}

#[test]
fn a_switched_off_system_stays_silent() {
    let (mut app, _runtime) = game(false);
    let (own, peer) = visitor(&mut app, 1, Some(7));
    ask(&mut app, own, Manage::Tax { fortress: 1 });
    app.world_mut().write_message(PlayerInputEvent::new(own, FortressReturn { fortress: 1 }));
    app.update();
    assert!(peer.sent().is_none());
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn fortress_transactions() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA fortress_test; SET LOCAL search_path TO fortress_test;
         CREATE TABLE characters(id int PRIMARY KEY, user_id int, server_id int DEFAULT 1, charname varchar,
           deletion_end timestamptz, gold bigint DEFAULT 1000);
         INSERT INTO characters(id, user_id, charname) SELECT n, n, 'Player'||n FROM generate_series(1, 40) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
        include_str!("../../../../migrations/20261229000028_owner_rules.sql").split("-- Taxes that").nth(1).map(|sql| sql.split_once('\n').unwrap().1).unwrap(),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    sqlx::raw_sql(
        "INSERT INTO local_guild(id, server_id, name) VALUES (1, 1, 'One'), (2, 1, 'Two');
         INSERT INTO local_guild_member VALUES (1, 1, 3), (2, 1, 1), (10, 2, 3);
         INSERT INTO local_alliance(id, leader) VALUES (4, 1);
         INSERT INTO local_alliance_guild VALUES (1, 4), (2, 4);",
    )
    .execute(&mut *tx)
    .await?;

    // The second fortress of guild One and the unknown guild get nothing.
    let owners = |jangan: &str| FortressOwners {
        jangan: Some(jangan.into()),
        hotan: Some("ONE".into()),
        bandit: Some("Nobody".into()),
        ..default()
    };
    store::claim(&mut tx, 1, &owners("one")).await?;
    store::claim(&mut tx, 1, &owners("Two")).await?;
    let owned = store::load(&mut tx, 1).await?;
    assert_eq!(owned.keys().copied().collect::<Vec<_>>(), [1]);
    assert_eq!((owned[&1].name.as_str(), owned[&1].master.as_str(), owned[&1].alliance), ("One", "Player1", 4));
    assert!(owned[&1].admits(2) && !owned[&1].admits(3));
    assert!(store::load(&mut tx, 2).await?.is_empty(), "another server");

    for amount in [30, 12] {
        Tax { server: 1, fortress: 1, guild: 1, amount }.write(&mut tx).await?;
    }
    // Another owner, and a fortress without one.
    Tax { server: 1, fortress: 1, guild: 2, amount: 99 }.write(&mut tx).await?;
    Tax { server: 1, fortress: 3, guild: 1, amount: 99 }.write(&mut tx).await?;
    let denied = Settled::Refused(codes::NOT_MASTER);
    assert_eq!(store::apply(&mut tx, 1, 1, 2, &Order::Look).await?, denied);
    assert_eq!(store::apply(&mut tx, 1, 1, 10, &Order::Look).await?, denied);
    let taxes = |income| Settled::Taxes { rate: 0, income };
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::Look).await?, taxes(42));
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::Look).await?, taxes(42), "counted once");
    let levy = |amount, gold| Order::Levy { amount, gold, account: 1 };
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &levy(43, 1_000)).await?, Settled::Refused(codes::WRONG_STATE));
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &levy(40, 1_000)).await?, Settled::Levied(40));
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::Look).await?, taxes(2));
    let gold: i64 = sqlx::query_scalar("SELECT gold FROM characters WHERE id = 1").fetch_one(&mut *tx).await?;
    assert_eq!(gold, 1_040);

    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::Rate(15)).await?, Settled::Rate(15));
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::Rate(15)).await?, Settled::Refused(codes::SAME_RATE));
    let text = Order::Introduction(Some("Hi".into()));
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &text).await?, Settled::IntroductionSaved("Hi".into()));
    let read = store::apply(&mut tx, 1, 1, 1, &Order::Introduction(None)).await?;
    assert_eq!(read, Settled::Introduction("Hi".into()));

    // The next owner starts without a rate, a text and the taxes of the guild that
    // is gone, whether they were counted or not. A late trade pays nobody.
    let late = Tax { server: 1, fortress: 1, guild: 1, amount: 7 };
    late.write(&mut tx).await?;
    sqlx::query("DELETE FROM local_guild WHERE id = 1").execute(&mut *tx).await?;
    assert!(store::load(&mut tx, 1).await?.is_empty());
    late.write(&mut tx).await?;
    store::claim(&mut tx, 1, &owners("Two")).await?;
    late.write(&mut tx).await?;
    let owned = store::load(&mut tx, 1).await?;
    assert_eq!((owned[&1].guild, owned[&1].rate, owned[&1].introduction.as_str()), (2, 0, ""));
    assert_eq!(store::apply(&mut tx, 1, 1, 10, &Order::Look).await?, taxes(0));
    Tax { server: 1, fortress: 1, guild: 2, amount: 3 }.write(&mut tx).await?;
    assert_eq!(store::apply(&mut tx, 1, 1, 10, &levy(1, 5)).await?, Settled::Unknown, "the wallet changed");
    tx.rollback().await
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2, and run this test alone"]
fn the_shipped_gates_lead_into_their_fortress() {
    use crate::world::WorldData;
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    catalog::load(&media).unwrap();
    use silkroad_protocol::world::{TEMPLE_GATES, TOMB_GATE_BUILDING};
    // `00DC6520` reads one more block for these before the menu. The server knows the two numbers of
    // the temple and the entries of the Pharaoh's Tomb.
    let mut known_gates = Vec::new();
    for (gate, building, _) in WorldData::return_gates() {
        let name = building.common.id.as_str();
        let special = ["TOMB_GATE_IN", "DESERT_MERCHANT_HUNTER_GATE", "DESERT_THIEF_GATE", "SETH_TELEPORT", "TAHOMET_GATE"]
            .iter()
            .any(|special| name.contains(special));
        let known = TEMPLE_GATES.contains(&building.common.ref_id) || building.common.ref_id == TOMB_GATE_BUILDING;
        assert_eq!(special, known, "{}", gate.code);
        assert_eq!(name.contains("TOMB_GATE_IN"), building.common.ref_id == TOMB_GATE_BUILDING, "{name}");
        known_gates.extend(known.then_some(building.common.ref_id));
    }
    known_gates.sort();
    assert_eq!(known_gates, [TOMB_GATE_BUILDING, TEMPLE_GATES[0], TEMPLE_GATES[1]]);
    let mut gates = 0;
    for (gate, building, has_tax) in WorldData::return_gates().filter(|(gate, ..)| catalog::is_gate(gate.ref_id)) {
        let fortress = catalog::entered_by(gate.ref_id.into()).map(|fortress| fortress.id);
        for region in [gate.spawn_region, building.region] {
            assert_eq!(catalog::at(region).map(|fortress| fortress.id), fortress, "{}", gate.code);
        }
        assert!(!has_tax, "B045 has no tax for these gates");
        let mut ways = WorldData::gate_links().iter().filter(|link| link.source_id == gate.ref_id).peekable();
        assert!(ways.peek().is_some());
        assert!(ways.all(|link| link.cost == 0 && catalog::entered_by(link.target_id.into()).is_some() != fortress.is_some()));
        gates += 1;
    }
    assert_eq!(gates, 24);
    for (manager, region) in [(19521, 17990), (22443, 17487), (22457, 15173), (22462, 15709)] {
        assert_ne!(npc_options(&WorldData::characters().find_id(manager).unwrap().common.id), 0);
        assert!(catalog::at(Region::new(region)).is_some());
    }
}
