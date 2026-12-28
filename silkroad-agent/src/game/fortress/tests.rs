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

pub(super) fn inside(region: u16) -> Position {
    let place = LocalPosition(Region::new(region), cgmath::Vector3::new(500.0, 0.0, 500.0));
    Position::new(place.to_global(), Heading(0.0))
}

pub(super) fn holding(guild: u32, rate: u8) -> Holding {
    Holding { guild, name: "Dawn".into(), master: "P1".into(), rate, alliance: 5, allies: [guild, 8].into(), ..default() }
}

/// Guild 7 owns Jangan. The pool points at a closed port.
pub(super) fn game(on: bool) -> (App, Arc<Runtime>) {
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
        .init_resource::<Queue>()
        .init_resource::<crate::ext::EntityIdPool>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .add_message::<ClientDisconnectedEvent>();
    install(&mut app);
    app.insert_resource(Fortresses { owned: Some(BTreeMap::from([(1, holding(7, 10))])), next: Duration::MAX, ..default() });
    // A Wednesday.
    app.world_mut().resource_mut::<war::Wars>().clock =
        chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap().and_hms_opt(12, 0, 0);
    (app, runtime)
}

/// Stands at the manager inside the Jangan fortress.
pub(super) fn visitor(app: &mut App, id: u32, guild: Option<u32>) -> (Entity, DetachedPeer) {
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
        crate::game::contest::Contests::default(),
    ));
    if let Some(guild) = guild {
        app.world_mut().resource_mut::<Directory>().0.insert(entity, (guild, "Dawn".into()));
    }
    (entity, peer)
}

pub(super) fn ask(app: &mut App, player: Entity, action: Manage) {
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
    assert_eq!(npc_options("NPC_CH_FORTRESS_MANAGER1"), 1 << 0x15);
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
    assert_eq!(entrance.refusal(own, &bag, None, 49), None);
    assert_eq!(entrance.refusal(ally, &bag, None, 51), None);
    for player in [other, alone] {
        assert_eq!(entrance.refusal(player, &bag, None, 49), Some(codes::GATE_NOT_OWNER));
        assert_eq!(entrance.refusal(player, &bag, None, 46), None, "the way out");
    }
    assert_eq!(entrance.refusal(own, &bag, None, 153), Some(codes::GATE_NOT_OWNER), "nobody owns Hotan");
}

#[test]
fn every_client_gets_the_whole_list_once() {
    let (mut app, _runtime) = game(true);
    let (_, peer) = visitor(&mut app, 1, None);
    app.update();
    app.update();
    let news = received::<FortressNews>(&peer);
    let [FortressNews::List { fortresses, state: 6, applied: 0 }] = &news[..] else { panic!("{news:?}") };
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
pub(super) fn answer(app: &mut App, settled: Option<Settled>) {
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
pub(super) fn ask_and_answer(app: &mut App, player: Entity, action: Manage, settled: Option<Settled>) {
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

const OFFICIAL: u32 = 901;
const PULLEY: u32 = 902;

fn send(app: &mut App, player: Entity, npc: u32, action: Manage) {
    app.world_mut().write_message(PlayerInputEvent::new(player, ManageRequest { npc, action }));
    app.update();
}

/// Moves a player to an NPC with this menu.
fn stand_at(app: &mut App, player: Entity, npc: u32, model: u32, menu: u8, place: Position) {
    let desk = NPC { raw_heading: 0, menu: NpcMenu::Special, option_mask: 1 << menu, travel: None };
    let desk = app.world_mut().spawn((GameEntity { unique_id: npc, ref_id: model }, place, desk)).id();
    app.world_mut().entity_mut(player).insert((place, Target::for_test(desk)));
}

/// Stands at the official of the Bandit fortress in Jangan. 3 is the master.
fn applicant(app: &mut App, id: u32, guild: Option<u32>, grade: u8) -> (Entity, DetachedPeer) {
    let (entity, peer) = visitor(app, id, guild);
    stand_at(app, entity, OFFICIAL, 44021, NPC_MENU_BIT_OFFICIAL, inside(25256));
    app.world_mut().get_mut::<GoldPouch>(entity).unwrap().gain(3_000_000);
    let state = silkroad_protocol::local_guild::GuildState { guild: guild.unwrap_or(0), grade, ..default() };
    app.world_mut().resource_mut::<Queue>().remember(entity, state);
    (entity, peer)
}

fn set_clock(app: &mut App, day: u32, hour: u32, minute: u32) {
    app.world_mut().resource_mut::<war::Wars>().clock =
        chrono::NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(hour, minute, 0);
}

const SIEGE: Manage = Manage::Apply { fortress: 6, side: WarSide::Siege };

#[test]
fn only_fortresses_with_a_war_have_its_menus() {
    let settings = FortressConfig::default();
    assert_eq!(war_options(44021, "NPC_CH_FORTRESS_OFFICIAL2", &settings), 1 << 0x16);
    assert_eq!(war_options(19520, "NPC_CH_FORTRESS_OFFICIAL", &settings), 0);
    assert_eq!(war_options(24149, "STRUCTURE_GATE_PULLEY_BJ_01", &settings), 1 << 0x1d);
    assert_eq!(war_options(19566, "STRUCTURE_GATE_PULLEY_JA_01", &settings), 0);
    assert_eq!(war_options(1, "NPC_CH_SMITH", &settings), 0);
    let none = FortressConfig { fortresses: vec![], ..default() };
    assert_eq!(war_options(44021, "NPC_CH_FORTRESS_OFFICIAL2", &none), 0);
}

#[test]
fn the_official_shows_the_times() {
    let (mut app, _runtime) = game(true);
    let (player, peer) = applicant(&mut app, 1, None, 0);
    app.world_mut().resource_mut::<Fortresses>().applicants =
        vec![Applicant { guild: 9, fortress: 6, side: WarSide::Siege, alliance: 0 }];
    let time = |day, hour, minute| WarTime { month: 12, day, hour, minute };
    let shown = |applied| {
        vec![ManageReply::Applications {
            war: [time(27, 20, 0), time(27, 22, 0)],
            application: [time(20, 22, 0), time(27, 19, 30)],
            applied,
        }]
    };
    send(&mut app, player, OFFICIAL, Manage::Applications);
    assert_eq!(received::<ManageReply>(&peer), shown(None));
    app.world_mut().resource_mut::<Directory>().0.insert(player, (9, "Dusk".into()));
    send(&mut app, player, OFFICIAL, Manage::Applications);
    assert_eq!(received::<ManageReply>(&peer), shown(Some((6, WarSide::Siege))));
}

#[test]
fn an_application_needs_a_master_and_the_right_time() {
    let (mut app, _runtime) = game(true);
    let mut refusal = |guild, grade, day, hour, minute, action: Manage| {
        set_clock(&mut app, day, hour, minute);
        app.world_mut().insert_resource(Work::default());
        let kind = action.kind();
        let (player, peer) = applicant(&mut app, 1, guild, grade);
        send(&mut app, player, OFFICIAL, action);
        let replies = received::<ManageReply>(&peer);
        app.world_mut().despawn(player);
        let [ManageReply::Refused { kind: refused, error }] = replies[..] else { panic!("{replies:?}") };
        assert_eq!(refused, kind);
        error
    };
    assert_eq!(refusal(Some(9), 3, 27, 19, 30, SIEGE), codes::NOT_APPLICATION_PERIOD);
    assert_eq!(refusal(None, 0, 27, 19, 29, SIEGE), codes::NO_GUILD);
    assert_eq!(refusal(Some(9), 1, 27, 19, 29, SIEGE), codes::NOT_MASTER);
    let elsewhere = Manage::Apply { fortress: 1, side: WarSide::Siege };
    assert_eq!(refusal(Some(9), 3, 23, 12, 0, elsewhere), codes::WRONG_STATE, "another official");
    app.world_mut().resource_mut::<Queue>().start_war(9, 10);
    let (player, peer) = applicant(&mut app, 1, Some(9), 3);
    set_clock(&mut app, 23, 12, 0);
    send(&mut app, player, OFFICIAL, SIEGE);
    assert_eq!(received::<ManageReply>(&peer), refused(7, codes::WRONG_STATE), "a guild war");
}

const CANCEL: Manage = Manage::CancelApplication { fortress: 6, side: WarSide::Siege };

#[test]
fn a_guild_can_cancel_until_the_war_begins() {
    let (mut app, _runtime) = game(true);
    let (master, peer) = applicant(&mut app, 1, Some(9), 3);
    set_clock(&mut app, 27, 19, 59);
    send(&mut app, master, OFFICIAL, CANCEL);
    assert_eq!(app.world().resource::<Work>().jobs.len(), 1, "after the end of the period");
    run_until_idle(&mut app);
    received::<ManageReply>(&peer);
    app.world_mut().resource_mut::<war::Wars>().rage_for_test(6);
    send(&mut app, master, OFFICIAL, CANCEL);
    assert_eq!(received::<ManageReply>(&peer), refused(8, codes::NOT_APPLICATION_PERIOD));
}

#[test]
fn a_fortress_without_a_war_returns_the_fee() {
    for fortress in [FortressConfig { fortresses: vec![], ..default() }, FortressConfig { schedule: default(), ..default() }] {
        let (mut app, _runtime) = game(true);
        let (master, peer) = applicant(&mut app, 1, Some(9), 3);
        let (_, friend) = visitor(&mut app, 2, Some(9));
        app.update();
        let mine = Applicant { guild: 9, fortress: 6, side: WarSide::Siege, alliance: 0 };
        app.world_mut().resource_mut::<Fortresses>().applicants = vec![mine];
        app.update();
        assert!(app.world().resource::<Work>().jobs.is_empty(), "the war will come");
        app.world_mut().resource_mut::<GameConfig>().fortress = fortress;
        received::<FortressNews>(&peer);
        received::<FortressNews>(&friend);
        app.update();
        assert!(app.world().get::<PlayerInventory>(master).unwrap().busy());
        answer(&mut app, Some(Settled::Refunded { guild: 9, side: WarSide::Siege, fee: 2_500_000 }));
        app.update();
        assert_eq!(app.world().get::<GoldPouch>(master).unwrap().amount(), 5_501_000);
        assert!(!app.world().get::<PlayerInventory>(master).unwrap().busy());
        assert!(app.world().resource::<Fortresses>().applicants.is_empty());
        // Nobody asked, so there is no reply, only the news.
        for peer in [&peer, &friend] {
            let sent: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
            assert!(sent.iter().all(|packet| packet.as_packet::<ManageReply>().is_none()));
            let news: Vec<_> = sent.into_iter().filter_map(|packet| packet.into_packet::<FortressNews>().ok()).collect();
            assert_eq!(news, [FortressNews::ApplicationCancelled { fortress: 6, side: WarSide::Siege }]);
        }
    }
}

#[test]
fn the_fee_follows_the_commit_and_the_guild_hears_of_it() {
    let (mut app, _runtime) = game(true);
    let (master, peer) = applicant(&mut app, 1, Some(9), 3);
    let (_, friend) = visitor(&mut app, 2, Some(9));
    let (_, other) = visitor(&mut app, 3, Some(10));
    app.update();
    for peer in [&peer, &friend, &other] {
        received::<FortressNews>(peer);
    }
    let gold = |app: &App| app.world().get::<GoldPouch>(master).unwrap().amount();
    let locked = |app: &App| app.world().get::<PlayerInventory>(master).unwrap().busy();
    // Without a database nothing changes, and a second click does not count.
    send(&mut app, master, OFFICIAL, SIEGE);
    assert!(locked(&app));
    send(&mut app, master, OFFICIAL, SIEGE);
    assert_eq!(received::<ManageReply>(&peer), refused(7, codes::WRONG_STATE));
    run_until_idle(&mut app);
    assert_eq!(received::<ManageReply>(&peer), refused(7, codes::WRONG_STATE));
    assert_eq!((gold(&app), locked(&app)), (3_001_000, false));

    let mine = Applicant { guild: 9, fortress: 6, side: WarSide::Siege, alliance: 0 };
    send(&mut app, master, OFFICIAL, SIEGE);
    answer(&mut app, Some(Settled::Enrolled { applicant: mine, paid: 2_500_000 }));
    app.update();
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Applied { fortress: 6, side: WarSide::Siege }]);
    assert_eq!((gold(&app), locked(&app)), (501_000, false));
    assert_eq!(received::<FortressNews>(&friend), [FortressNews::Applied { fortress: 6, side: WarSide::Siege }]);
    assert!(received::<FortressNews>(&other).is_empty());
    assert_eq!(app.world().resource::<Fortresses>().applicants, [mine]);

    let cancel = Manage::CancelApplication { fortress: 6, side: WarSide::Siege };
    send(&mut app, master, OFFICIAL, cancel);
    answer(&mut app, Some(Settled::Withdrawn { guild: 9, side: WarSide::Siege }));
    app.update();
    let gone = ManageReply::ApplicationCancelled { fortress: 6, side: WarSide::Siege };
    assert_eq!(received::<ManageReply>(&peer), [gone]);
    assert_eq!(received::<FortressNews>(&friend), [FortressNews::ApplicationCancelled { fortress: 6, side: WarSide::Siege }]);
    assert_eq!(gold(&app), 501_000, "the fee is not returned");
    assert!(app.world().resource::<Fortresses>().applicants.is_empty());
}

#[test]
fn a_lost_answer_about_the_fee_ends_the_session() {
    let (mut app, _runtime) = game(true);
    let (master, peer) = applicant(&mut app, 1, Some(9), 3);
    send(&mut app, master, OFFICIAL, SIEGE);
    answer(&mut app, None);
    app.update();
    assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
    assert!(received::<ManageReply>(&peer).is_empty());
    assert!(app.world().get::<PlayerInventory>(master).unwrap().busy());
    // Leaving in the middle of a payment must not keep the job.
    app.world_mut().despawn(master);
    app.update();
    assert!(app.world().resource::<Work>().jobs.is_empty());
}

#[test]
fn defending_is_free() {
    let (mut app, _runtime) = game(true);
    let (master, _peer) = applicant(&mut app, 1, Some(9), 3);
    send(&mut app, master, OFFICIAL, Manage::Apply { fortress: 6, side: WarSide::Defence });
    assert!(!app.world().get::<PlayerInventory>(master).unwrap().busy());
    assert_eq!(app.world().resource::<Work>().jobs.len(), 1);
}

#[test]
fn the_manager_shows_the_schedule() {
    let (mut app, _runtime) = game(true);
    let (own, peer) = visitor(&mut app, 1, Some(7));
    send(&mut app, own, MANAGER, Manage::Schedule { fortress: 1 });
    let none = WarDay::default();
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Schedule { previous: none, next: none, applied: false }]);
    app.world_mut().resource_mut::<Fortresses>().owned.as_mut().unwrap().insert(6, holding(7, 0));
    app.world_mut().resource_mut::<Fortresses>().applicants =
        vec![Applicant { guild: 9, fortress: 6, side: WarSide::Siege, alliance: 0 }];
    stand_at(&mut app, own, 903, 22443, NPC_MENU_BIT_MANAGER, inside(17487));
    send(&mut app, own, 903, Manage::Schedule { fortress: 6 });
    let day = |day| WarDay { month: 12, day, weekday: 0, hour: 20, minute: 0 };
    let shown = ManageReply::Schedule { previous: day(20), next: day(27), applied: true };
    assert_eq!(received::<ManageReply>(&peer), [shown]);
}

#[test]
fn the_pulley_moves_the_nearest_gate_for_the_holder_only() {
    let (mut app, _runtime) = game(true);
    let pulley = LocalPosition(Region::new(17488), cgmath::Vector3::new(428.17, 1377.62, 254.09));
    let pulley = Position::new(pulley.to_global(), Heading(0.));
    app.world_mut().resource_mut::<Fortresses>().owned.as_mut().unwrap().insert(6, holding(7, 0));
    let mut people = Vec::new();
    for (id, guild, grade) in [(1, 7, 3), (2, 7, 1), (3, 9, 3)] {
        let (player, peer) = applicant(&mut app, id, Some(guild), grade);
        stand_at(&mut app, player, PULLEY, 24150, NPC_MENU_BIT_PULLEY, pulley);
        people.push((player, peer));
    }
    let pull = |state| Manage::Gate { fortress: 6, state };
    send(&mut app, people[0].0, PULLEY, pull(2));
    assert_eq!(received::<ManageReply>(&people[0].1), refused(0x15, codes::WRONG_STATE), "no war");
    app.world_mut().resource_mut::<war::Wars>().rage_for_test(6);
    for (player, _) in &people {
        app.world_mut().resource_mut::<war::Wars>().admit_for_test(6, *player);
    }
    let place = structures::places(6).find(|place| place.id == 141).unwrap();
    let gate = app.world_mut().spawn(structures::StructureBundle::new(place, place.ref_id, 77, Health::new(1_000))).id();
    for (_, peer) in &people {
        received::<FortressNews>(peer);
    }
    for (player, peer) in &people[1..] {
        send(&mut app, *player, PULLEY, pull(2));
        assert_eq!(received::<ManageReply>(peer), refused(0x15, codes::MAY_NOT_OPERATE));
    }
    let shown = |app: &mut App, place: &Position| {
        let mut state = bevy::ecs::system::SystemState::<Menus>::new(app.world_mut());
        state.get(app.world()).unwrap().gate_state(place)
    };
    assert_eq!(shown(&mut app, &pulley), 0);
    let opened = |news: Vec<FortressNews>| {
        news.into_iter().filter(|news| matches!(news, FortressNews::Structure { .. })).collect::<Vec<_>>()
    };
    for round in 0..2 {
        send(&mut app, people[0].0, PULLEY, pull(2));
        let done = ManageReply::Gate { fortress: 6, structure: 141, state: 2 };
        assert_eq!(received::<ManageReply>(&people[0].1), [done]);
        assert!(opened(received(&people[0].1)).is_empty());
        let news = FortressNews::Structure { fortress: 6, unique_id: 77, structure: 141, state: 2, guild: None };
        let told = if round == 0 { vec![news] } else { vec![] };
        assert_eq!(opened(received(&people[2].1)), told, "a second click changes nothing");
        assert_eq!(shown(&mut app, &pulley), 2);
    }
    app.world_mut().get_mut::<structures::Structure>(gate).unwrap().state = 1;
    assert_eq!(shown(&mut app, &pulley), 0, "a destroyed gate");
    assert_eq!(shown(&mut app, &inside(17990)), 0, "a fortress without gates");
    send(&mut app, people[0].0, PULLEY, pull(0));
    assert_eq!(received::<ManageReply>(&people[0].1), refused(0x15, codes::WRONG_STATE), "destroyed");
}

const AIDE: u32 = 903;

/// Stands in the Bandit fortress of guild 7, at the manager. 3 is the master.
fn resident(app: &mut App, id: u32, guild: u32, grade: u8) -> (Entity, DetachedPeer) {
    let (entity, peer) = applicant(app, id, Some(guild), grade);
    stand_at(app, entity, MANAGER, 44020, NPC_MENU_BIT_MANAGER, inside(17487));
    (entity, peer)
}

fn bandit() -> (App, Arc<Runtime>) {
    let (mut app, runtime) = game(true);
    app.world_mut().resource_mut::<Fortresses>().owned = Some([(6, holding(7, 0))].into());
    (app, runtime)
}

/// Moves a player to the battle aide, whose menu comes from the server alone.
fn meet_the_aide(app: &mut App, player: Entity) {
    stand_at(app, player, AIDE, 22444, NPC_MENU_BIT_SHOP, inside(17487));
    app.update();
}

fn bits(app: &mut App) -> u64 {
    let mut npcs = app.world_mut().query::<(&GameEntity, &NPC)>();
    npcs.iter(app.world()).find(|(model, _)| model.unique_id == AIDE).unwrap().1.option_mask
}

fn refresh_attempts(app: &mut App) {
    app.world_mut().resource_mut::<Work>().attempts = Throttle::new(5, Duration::from_secs(1));
}

#[test]
fn the_master_employs_the_aide() {
    let (mut app, _runtime) = bandit();
    let (own, peer) = resident(&mut app, 1, 7, 3);
    let (member, told) = resident(&mut app, 2, 7, 0);
    let (_, ally) = resident(&mut app, 3, 8, 3);
    meet_the_aide(&mut app, member);
    assert_eq!(bits(&mut app), 0, "nobody pays for the service yet");
    for peer in [&peer, &told, &ally] {
        received::<FortressNews>(peer);
    }
    let employ = |npc| Manage::Employ { fortress: 6, npc };
    for npc in [0, 4, 3] {
        refresh_attempts(&mut app);
        ask(&mut app, own, employ(npc));
        assert_eq!(received::<ManageReply>(&peer), refused(4, codes::WRONG_STATE), "{npc}");
    }
    let gold = |app: &App| app.world().get::<GoldPouch>(own).unwrap().amount();
    let before = gold(&app);
    refresh_attempts(&mut app);
    ask(&mut app, own, employ(1));
    let job = &app.world().resource::<Work>().jobs[0];
    assert!(matches!(job.result, Pending::Wallet(_)) && app.world().get::<PlayerInventory>(own).unwrap().busy());
    answer(&mut app, Some(Settled::Employed { guild: 7, mask: 1, paid: 30_000 }));
    app.update();
    assert_eq!(gold(&app), before - 30_000);
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Hired { mask: 1 }]);
    assert_eq!(received::<FortressNews>(&told), [FortressNews::Employed { fortress: 6, mask: 1 }]);
    assert!(received::<FortressNews>(&peer).is_empty() && received::<FortressNews>(&ally).is_empty());
    assert_eq!(app.world().resource::<Spent>().0, [7], "the guild sees its points");
    app.update();
    assert_eq!(bits(&mut app), 1 << NPC_MENU_BIT_AIDE | 1 << NPC_MENU_BIT_SHOP);
    refresh_attempts(&mut app);
    ask(&mut app, own, Manage::Employed { fortress: 6 });
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Employed { mask: 1 }]);

    // Refused by the database: nothing is paid.
    ask_and_answer(&mut app, own, employ(1), Some(Settled::Refused(codes::ALREADY_EMPLOYED)));
    assert_eq!(received::<ManageReply>(&peer), refused(4, codes::ALREADY_EMPLOYED));
    assert_eq!(gold(&app), before - 30_000);
    // In the war nobody is employed, and a new owner starts without anybody.
    app.world_mut().resource_mut::<war::Wars>().rage_for_test(6);
    refresh_attempts(&mut app);
    ask(&mut app, own, employ(1));
    assert_eq!(received::<ManageReply>(&peer), refused(4, codes::NOT_DURING_WAR));
    app.world_mut().resource_mut::<Fortresses>().owned = Some([(6, holding(9, 0))].into());
    app.update();
    assert_eq!(bits(&mut app), 0);
}

const SMITHY: u32 = 904;
const BOMB: u32 = 19233;

/// What the smith makes, for tests without game data.
pub(super) fn goods_item(id: u32) -> Option<&'static silkroad_data::itemdata::RefItemData> {
    static ITEMS: std::sync::Mutex<Vec<&silkroad_data::itemdata::RefItemData>> = std::sync::Mutex::new(Vec::new());
    let mut items = ITEMS.lock().unwrap();
    if let Some(known) = items.iter().find(|item| item.common.ref_id == id) {
        return Some(known);
    }
    // Ten fit on a stack.
    let item = crate::game::spend_item::ticket(id, "ITEM_FORT_TEST", 1).reference;
    items.push(item);
    Some(item)
}

/// The Bandit fortress with a smith, and its master there.
fn smithy(employed: u8) -> (App, Arc<Runtime>, Entity, DetachedPeer) {
    let (mut app, runtime) = bandit();
    app.world_mut().resource_mut::<Fortresses>().owned = Some([(6, Holding { employed, ..holding(7, 0) })].into());
    let (own, peer) = resident(&mut app, 1, 7, 3);
    app.world_mut().get_mut::<GoldPouch>(own).unwrap().gain(1_000_000);
    stand_at(&mut app, own, SMITHY, 22445, 0, inside(17487));
    app.update();
    (app, runtime, own, peer)
}

/// Asks the smith. The database is not there.
fn order(app: &mut App, player: Entity, action: Manage) {
    refresh_attempts(app);
    send(app, player, SMITHY, action);
}

fn hand_over(app: &mut App, outcome: Option<production::Handed>) {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<production::Deliveries>().answer_for_test(receiver);
    if let Some(outcome) = outcome {
        sender.send(outcome).unwrap();
    } else {
        drop(sender);
    }
    app.update();
}

#[test]
fn the_smith_works_for_the_owner() {
    let (mut app, _runtime, own, peer) = smithy(0);
    let (member, told) = resident(&mut app, 2, 7, 0);
    let (ally, friend) = resident(&mut app, 3, 8, 3);
    for player in [member, ally] {
        app.world_mut().entity_mut(player).insert(inside(17487));
    }
    let look = Manage::Goods { fortress: 6 };
    let produce = |count| Manage::Produce { fortress: 6, item: BOMB, count };
    order(&mut app, own, look.clone());
    assert_eq!(received::<ManageReply>(&peer), refused(0x0d, codes::WRONG_STATE), "nobody employs the smith");
    app.world_mut().resource_mut::<Fortresses>().owned.as_mut().unwrap().get_mut(&6).unwrap().employed = 2;
    app.update();
    let smith = app.world().get::<Target>(own).unwrap().entity();
    for player in [member, ally] {
        app.world_mut().entity_mut(player).insert(Target::for_test(smith));
    }
    // Everybody in the guild can look, but only two people give orders.
    order(&mut app, member, produce(1));
    order(&mut app, ally, look.clone());
    assert_eq!(received::<ManageReply>(&told), refused(0x0e, codes::NO_PERMISSION));
    assert_eq!(received::<ManageReply>(&friend), refused(0x0d, codes::NO_PERMISSION));
    order(&mut app, member, look.clone());
    let goods = Some(Goods { item: BOMB, count: 4, finished: false, remaining: 60 });
    answer(&mut app, Some(Settled::Goods(goods)));
    app.update();
    assert_eq!(received::<ManageReply>(&told), [ManageReply::Goods { fortress: 6, goods }]);

    let gold = |app: &App| app.world().get::<GoldPouch>(own).unwrap().amount();
    let before = gold(&app);
    order(&mut app, own, produce(10));
    assert!(matches!(app.world().resource::<Work>().jobs[0].result, Pending::Wallet(_)));
    order(&mut app, own, produce(10));
    assert_eq!(received::<ManageReply>(&peer), refused(0x0e, codes::WRONG_STATE), "one at a time");
    answer(&mut app, Some(Settled::Producing { guild: 7, item: BOMB, count: 10, paid: 100_000, seconds: 1_800 }));
    app.update();
    let started = ManageReply::ProductionStarted { fortress: 6, item: BOMB, count: 10, remaining: 1_800 };
    assert_eq!(received::<ManageReply>(&peer), [started]);
    assert_eq!((gold(&app), &app.world().resource::<Spent>().0[..]), (before - 100_000, &[7][..]));

    order(&mut app, own, Manage::StopProduction { fortress: 6, item: BOMB });
    answer(&mut app, Some(Settled::Stopped { item: BOMB }));
    app.update();
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::ProductionStopped { fortress: 6, item: BOMB }]);
    assert_eq!(gold(&app), before - 100_000, "nothing is given back");

    app.world_mut().resource_mut::<war::Wars>().rage_for_test(6);
    order(&mut app, own, look);
    assert_eq!(received::<ManageReply>(&peer), refused(0x0d, codes::NOT_DURING_WAR));
}

#[test]
fn goods_come_into_the_bag_once() {
    use silkroad_protocol::inventory::InventoryOperationResult;
    let (mut app, _runtime, own, peer) = smithy(2);
    let collect = |item, count| Manage::Collect { fortress: 6, item, count };
    let owned = |app: &App| app.world().get::<PlayerInventory>(own).unwrap().items().map(|(_, item)| u32::from(item.stack_size())).sum::<u32>();
    let busy = |app: &App| app.world().get::<PlayerInventory>(own).unwrap().busy();
    for (item, count, code) in [(1, 1, codes::NO_GOODS), (BOMB, 0, codes::TOO_MANY_COLLECTED), (BOMB, 11, codes::TOO_MANY_COLLECTED)] {
        order(&mut app, own, collect(item, count));
        assert_eq!(received::<ManageReply>(&peer), refused(0x10, code));
    }
    order(&mut app, own, collect(BOMB, 4));
    assert!(busy(&app) && owned(&app) == 0);
    order(&mut app, own, collect(BOMB, 4));
    assert_eq!(received::<ManageReply>(&peer), refused(0x10, codes::WRONG_STATE), "one at a time");
    hand_over(&mut app, Some(production::Handed::Done));
    let sent: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
    let bag = sent.iter().filter(|packet| packet.as_packet::<InventoryOperationResult>().is_some()).count();
    let replies: Vec<_> = sent.iter().filter_map(|packet| packet.as_packet::<ManageReply>()).collect();
    assert_eq!((bag, replies), (1, vec![&ManageReply::Collected { fortress: 6, item: BOMB, count: 4 }]));
    assert!(!busy(&app) && owned(&app) == 4);
    // More of them go on the same stack.
    order(&mut app, own, collect(BOMB, 6));
    hand_over(&mut app, Some(production::Handed::Done));
    assert_eq!((owned(&app), app.world().get::<PlayerInventory>(own).unwrap().items().count()), (10, 1));
    // The database refuses. Nothing comes, and the bag is free.
    order(&mut app, own, collect(BOMB, 1));
    received::<ManageReply>(&peer);
    hand_over(&mut app, Some(production::Handed::Refused(codes::GOODS_NOT_FINISHED)));
    assert_eq!(received::<ManageReply>(&peer), refused(0x10, codes::GOODS_NOT_FINISHED));
    assert!(!busy(&app) && owned(&app) == 10);
    // A full bag asks for nothing.
    let mut bag = app.world_mut().get_mut::<PlayerInventory>(own).unwrap();
    while let Some(slot) = bag.empty_slot() {
        bag.set_item(slot, crate::game::spend_item::ticket(5, "OTHER", 10)).unwrap();
    }
    order(&mut app, own, collect(BOMB, 1));
    assert_eq!(received::<ManageReply>(&peer), refused(0x10, codes::GOODS_BAG_FULL));
    assert!(!busy(&app));
    // An unknown end keeps the bag locked and asks for a new login.
    let (mut app, _runtime, own, peer) = smithy(2);
    order(&mut app, own, collect(BOMB, 1));
    hand_over(&mut app, None);
    assert!(app.world().get::<PlayerInventory>(own).unwrap().busy());
    assert!(received::<ManageReply>(&peer).is_empty());
    assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
}

#[test]
fn a_blessing_is_for_the_owner_and_its_allies() {
    const ABSORPTION: u32 = 32095;
    let (mut app, _runtime) = bandit();
    let (own, peer) = resident(&mut app, 1, 7, 3);
    let (member, told) = resident(&mut app, 2, 7, 0);
    let (ally, friend) = resident(&mut app, 3, 8, 3);
    let (stranger, _s) = resident(&mut app, 4, 9, 3);
    let (dead, _d) = resident(&mut app, 5, 7, 0);
    app.world_mut().entity_mut(dead).insert(Health::new(0));
    for player in [own, member, ally, stranger, dead] {
        app.world_mut().entity_mut(player).insert(ActiveStatusEffects::default());
    }
    let ask = |app: &mut App, player, buff| {
        refresh_attempts(app);
        send(app, player, MANAGER, Manage::Bless { fortress: 6, buff });
    };
    ask(&mut app, member, 4);
    assert_eq!(received::<ManageReply>(&told), refused(0x1c, codes::NOT_MASTER));
    ask(&mut app, ally, 4);
    assert!(matches!(received::<ManageReply>(&friend)[..], [ManageReply::Refused { kind: 0x1c, .. }]));
    // A blessing of Jangan.
    ask(&mut app, own, 1);
    assert_eq!(received::<ManageReply>(&peer), refused(0x1c, codes::NO_BLESSING));

    let before = app.world().get::<GoldPouch>(own).unwrap().amount();
    ask(&mut app, own, 4);
    ask(&mut app, own, 4);
    assert_eq!(received::<ManageReply>(&peer), refused(0x1c, codes::WRONG_STATE), "one at a time");
    let blessing = app.world().resource::<blessing::Blessings>().choose(6, 4, Duration::ZERO).unwrap();
    answer(&mut app, Some(Settled::Blessed { guild: 7, blessing, paid: 700_000 }));
    app.update();
    app.update();
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Blessed]);
    assert_eq!(app.world().get::<GoldPouch>(own).unwrap().amount(), before - 700_000);
    let has = |player| {
        let status = app.world().get::<ActiveStatusEffects>(player).unwrap();
        status.buffs.iter().filter(|buff| buff.skill_id == ABSORPTION).count()
    };
    assert_eq!([own, member, ally, stranger, dead].map(has), [1, 1, 1, 0, 0]);
    ask(&mut app, own, 4);
    assert_eq!(received::<ManageReply>(&peer), refused(0x1c, codes::BLESSING_TOO_EARLY));
    app.world_mut().resource_mut::<war::Wars>().rage_for_test(6);
    ask(&mut app, own, 5);
    assert_eq!(received::<ManageReply>(&peer), refused(0x1c, codes::NOT_DURING_WAR));
}

#[test]
fn the_aide_upgrades_and_repairs_for_the_builders() {
    let (mut app, _runtime) = bandit();
    app.world_mut().resource_mut::<Fortresses>().owned = Some([(6, Holding { employed: 1, ..holding(7, 0) })].into());
    let (own, peer) = resident(&mut app, 1, 7, 3);
    let (member, told) = resident(&mut app, 2, 7, 0);
    let (ally, friend) = resident(&mut app, 3, 8, 3);
    for player in [own, member, ally] {
        meet_the_aide(&mut app, player);
    }
    app.world_mut().entity_mut(own).insert(Leveled::new(40, 40));
    for peer in [&peer, &told, &friend] {
        received::<FortressNews>(peer);
    }
    let times = Manage::StructureTimes { fortress: 6 };
    for (player, peer) in [(member, &told), (ally, &friend)] {
        send(&mut app, player, AIDE, times.clone());
        assert_eq!(received::<ManageReply>(peer), refused(0x18, codes::NO_PERMISSION));
    }
    send(&mut app, own, AIDE, times.clone());
    let [FortressNews::Structures { fortress: 6, structures }] = &received::<FortressNews>(&peer)[..] else { panic!() };
    assert_eq!((structures.len(), structures[1].ref_id, structures[1].state), (5, 19536, 0));
    send(&mut app, own, AIDE, times.clone());
    let [ManageReply::StructureTimes { fortress: 6, times: rows }] = &received::<ManageReply>(&peer)[..] else { panic!() };
    assert_eq!(rows[..], [(137, 0), (138, 0), (139, 0), (140, 0), (141, 0)]);

    // A camp is no structure of the owner, and 7 does not exist.
    for structure in [172, 7] {
        send(&mut app, own, AIDE, Manage::Upgrade { fortress: 6, structure, branch: 0 });
        assert_eq!(received::<ManageReply>(&peer), refused(0x0b, codes::WRONG_STATE));
    }
    refresh_attempts(&mut app);
    let before = app.world().get::<GoldPouch>(own).unwrap().amount();
    send(&mut app, own, AIDE, Manage::Upgrade { fortress: 6, structure: 138, branch: 2 });
    send(&mut app, own, AIDE, Manage::Upgrade { fortress: 6, structure: 138, branch: 2 });
    assert_eq!(received::<ManageReply>(&peer), refused(0x0b, codes::WRONG_STATE), "one at a time");
    let ready_at = Some(app.world().resource::<war::Wars>().now() + chrono::Duration::minutes(10_080));
    let now = upgrades::Stored { ref_id: 19545, missing: 0, ready_at };
    answer(&mut app, Some(Settled::Improved { guild: 7, structure: 138, now, branch: Some(2), paid: 10_000 }));
    app.update();
    assert_eq!(app.world().get::<GoldPouch>(own).unwrap().amount(), before - 10_000);
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Upgraded { fortress: 6, structure: 138, branch: 2 }]);
    let [FortressNews::Structures { structures, .. }] = &received::<FortressNews>(&told)[..] else { panic!("not told") };
    assert_eq!(structures[1].ref_id, 19545);
    assert!(received::<FortressNews>(&friend).is_empty());
    send(&mut app, own, AIDE, times);
    let [ManageReply::StructureTimes { times: rows, .. }] = &received::<ManageReply>(&peer)[..] else { panic!() };
    assert_eq!(rows[1], (138, 10_080));

    // A repair costs no points of the guild.
    app.world_mut().resource_mut::<Spent>().0.clear();
    refresh_attempts(&mut app);
    let whole = upgrades::Stored { ref_id: 19536, missing: 0, ready_at: None };
    send(&mut app, own, AIDE, Manage::Repair { fortress: 6, structure: 139 });
    answer(&mut app, Some(Settled::Improved { guild: 7, structure: 139, now: whole, branch: None, paid: 500 }));
    app.update();
    let health = upgrades::form(19536).unwrap().health;
    assert_eq!(received::<ManageReply>(&peer), [ManageReply::Repaired { fortress: 6, structure: 139, health }]);
    assert_eq!(app.world().get::<GoldPouch>(own).unwrap().amount(), before - 10_500);
    assert!(app.world().resource::<Spent>().0.is_empty());

    app.world_mut().resource_mut::<war::Wars>().rage_for_test(6);
    // The bar of a guard has no NPC. Both come in one tick, because the war then moves people.
    let repair = ManageRequest { npc: AIDE, action: Manage::Repair { fortress: 6, structure: 139 } };
    app.world_mut().write_message(PlayerInputEvent::new(own, repair));
    send(&mut app, own, 77, Manage::Dismiss { fortress: 6 });
    let both = [refused(0x0c, codes::NOT_DURING_WAR), refused(0x16, codes::NOT_DURING_WAR)].concat();
    assert_eq!(received::<ManageReply>(&peer), both);
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn defence_transactions() -> Result<(), sqlx::Error> {
    use super::guards::{enlist, Hired, Post};
    use super::upgrades::{Remains, Stored};
    use crate::game::spend_item::{bag, ticket, Spend};
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA fortress_defence_test; SET LOCAL search_path TO fortress_defence_test;
         CREATE TABLE characters(id int PRIMARY KEY, user_id int, server_id int DEFAULT 1, charname varchar,
           deletion_end timestamptz, gold bigint DEFAULT 100000);
         INSERT INTO characters(id, user_id, charname) SELECT n, n, 'Player'||n FROM generate_series(1, 90) n;
         CREATE TABLE character_items(character_id int, slot smallint, item_obj_id int, amount smallint);",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
        include_str!("../../../../migrations/20261229000028_owner_rules.sql").split("-- Taxes that").nth(1).map(|sql| sql.split_once('\n').unwrap().1).unwrap(),
        "ALTER TABLE local_guild ADD COLUMN level smallint NOT NULL DEFAULT 1;
         ALTER TABLE local_guild ADD COLUMN IF NOT EXISTS points integer NOT NULL DEFAULT 0;
         ALTER TABLE local_guild_member ADD COLUMN IF NOT EXISTS role smallint NOT NULL DEFAULT 0;",
        include_str!("../../../../migrations/20261231030000_fortress_war.sql"),
        include_str!("../../../../migrations/20261231230500_fortress_defences.sql"),
        // Guild n has the members n*10 to n*10+6: the master, a battle administrator and others.
        "INSERT INTO local_guild(id, server_id, name, level, points) SELECT n, 1, 'Guild'||n, 3, 7500 FROM generate_series(1, 3) n;
         INSERT INTO local_guild_member(character_id, guild_id, grade, role)
           SELECT g * 10 + m, g, CASE m WHEN 0 THEN 3 ELSE 1 END, CASE m WHEN 1 THEN 4 WHEN 2 THEN 2 ELSE 0 END
           FROM generate_series(1, 3) g, generate_series(0, 6) m;
         INSERT INTO local_fortress(server_id, fortress_id, guild_id) VALUES (1, 6, 1);
         INSERT INTO character_items VALUES (11, 4, 8, 2);",
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    let refused = |code| Settled::Refused(code);
    let purse = |gold, account| Purse { gold, account };
    let hire = |gold, account| Order::Employ { npc: 1, gold: 30_000, points: 3_000, purse: purse(gold, account) };
    let gold = "SELECT gold FROM characters WHERE id = $1";
    let points = "SELECT points FROM local_guild WHERE id = $1";

    // Every refusal leaves everything as it was. The caller rolls back.
    for (who, order, expected) in [
        (11, hire(100_000, 11), refused(codes::NOT_MASTER)),
        (20, hire(100_000, 20), refused(codes::NOT_MASTER)),
        (10, hire(29_999, 10), refused(codes::GOLD)),
        (10, hire(99_999, 10), Settled::Unknown),
        (10, Order::Employ { npc: 1, gold: 1, points: 7_501, purse: purse(100_000, 10) }, refused(codes::GUILD_POINTS)),
    ] {
        let mut inner = sqlx::Connection::begin(&mut *tx).await?;
        assert_eq!(store::apply(&mut inner, 1, 6, who, &order).await?, expected, "{who} {order:?}");
        inner.rollback().await?;
    }
    let first = Stored { ref_id: 19536, missing: 0, ready_at: None };
    let time = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap().and_hms_opt(12, 0, 0).unwrap();
    let care = |structure, seen, care, gold, account| Order::Care { structure, seen, care, purse: purse(gold, account) };
    let up = |level| Care::Upgrade { branch: 1, level, now: time };
    let order = care(138, first, up(40), 100_000, 10);
    assert_eq!(store::apply(&mut tx, 1, 6, 10, &order).await?, refused(codes::WRONG_STATE), "without an aide");

    let hired = store::apply(&mut tx, 1, 6, 10, &hire(100_000, 10)).await?;
    assert_eq!(hired, Settled::Employed { guild: 1, mask: 1, paid: 30_000 });
    assert_eq!(store::apply(&mut tx, 1, 6, 10, &hire(70_000, 10)).await?, refused(codes::ALREADY_EMPLOYED));
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).bind(10).fetch_one(&mut *tx).await?, 70_000);
    assert_eq!(sqlx::query_scalar::<_, i32>(points).bind(1).fetch_one(&mut *tx).await?, 4_500);
    assert_eq!(store::load(&mut tx, 1).await?.owned[&6].employed, 1);

    // The master and the battle administrator press the button at the same time.
    for (who, order, code) in [
        (12, care(138, first, up(40), 100_000, 12), codes::NO_PERMISSION),
        (20, care(138, first, up(40), 100_000, 20), codes::NO_PERMISSION),
        (11, care(138, first, up(39), 100_000, 11), codes::UPGRADE_LEVEL),
        (11, care(138, first, up(40), 9_999, 11), codes::UPGRADE_COST),
        (11, care(138, first, Care::Repair, 100_000, 11), codes::WRONG_STATE),
        (11, care(172, first, up(40), 100_000, 11), codes::WRONG_STATE),
    ] {
        assert_eq!(store::apply(&mut tx, 1, 6, who, &order).await?, refused(code), "{who} {order:?}");
    }
    let second = Stored { ref_id: 19541, missing: 0, ready_at: Some(time + chrono::Duration::days(7)) };
    let done = store::apply(&mut tx, 1, 6, 11, &care(138, first, up(40), 100_000, 11)).await?;
    assert_eq!(done, Settled::Improved { guild: 1, structure: 138, now: second, branch: Some(1), paid: 10_000 });
    let late = store::apply(&mut tx, 1, 6, 10, &care(138, first, up(60), 70_000, 10)).await?;
    assert_eq!(late, refused(codes::WRONG_STATE), "nobody pays for another level than the one they saw");
    let soon = store::apply(&mut tx, 1, 6, 10, &care(138, second, up(60), 70_000, 10)).await?;
    assert_eq!(soon, refused(codes::UPGRADE_TOO_EARLY));
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).bind(11).fetch_one(&mut *tx).await?, 90_000);
    assert_eq!(sqlx::query_scalar::<_, i32>(points).bind(1).fetch_one(&mut *tx).await?, 3_500);
    let spent: Vec<(i32, i16)> =
        sqlx::query_as("SELECT points, kind FROM local_guild_spending ORDER BY id").fetch_all(&mut *tx).await?;
    assert_eq!(spent, [(3_000, 2), (1_000, 1)]);

    // Guards. The bag must be the one that the server knows, and the quota counts all.
    let post = Post { id: 0, fortress: 6, guild: 1, ref_id: 19334, region: 17487, place: [1., 2., 3.] };
    let scroll = |amount| Spend::at(&bag(&[(17, ticket(8, "SCROLL", amount))]), 17, |_| true).unwrap();
    assert_eq!(enlist(&mut tx, 1, 12, post, 2, scroll(2)).await?, Hired::Refused(codes::ITEM_NO_PERMISSION));
    assert_eq!(enlist(&mut tx, 1, 11, Post { guild: 2, ..post }, 2, scroll(2)).await?, Hired::Refused(codes::ITEM_NO_PERMISSION));
    assert_eq!(enlist(&mut tx, 1, 11, post, 2, scroll(3)).await?, Hired::Reload);
    sqlx::query("UPDATE character_items SET slot = $1").bind(i16::from(silkroad_agent_persistence::storage_slot(17))).execute(&mut *tx).await?;
    for amount in [2, 1] {
        assert!(matches!(enlist(&mut tx, 1, 11, post, 2, scroll(amount)).await?, Hired::Done(one) if one.id > 0));
    }
    assert_eq!(enlist(&mut tx, 1, 11, post, 2, scroll(1)).await?, Hired::Refused(codes::ITEM_QUOTA));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_items").fetch_one(&mut *tx).await?, 0);
    let known = store::load(&mut tx, 1).await?;
    assert_eq!(known.guards.iter().map(|one| Post { id: 0, ..*one }).collect::<Vec<_>>(), [post, post]);
    assert_eq!(known.works, [((6, 138), second)].into());

    // A war: a restart changes nothing, and nothing can be bought.
    let war = Opening { start: time, end: time + chrono::Duration::hours(2) };
    campaign::start(&mut tx, 1, &[6], war).await?;
    campaign::start(&mut tx, 1, &[6], war).await?;
    let during = store::load(&mut tx, 1).await?;
    assert_eq!((&during.guards, &during.works), (&known.guards, &known.works));
    let order = care(138, second, Care::Repair, 70_000, 10);
    assert_eq!(store::apply(&mut tx, 1, 6, 10, &order).await?, refused(codes::NOT_DURING_WAR));
    assert_eq!(store::apply(&mut tx, 1, 6, 10, &hire(70_000, 10)).await?, refused(codes::NOT_DURING_WAR));
    assert_eq!(enlist(&mut tx, 1, 11, post, 9, scroll(1)).await?, Hired::Refused(codes::ITEM_NOT_IN_WAR));

    // The owner holds it: the guards go, the forms stay and the damage waits.
    let mut held = sqlx::Connection::begin(&mut *tx).await?;
    campaign::close(&mut held, 1, 6).await?;
    let remains = [Remains { structure: 138, ref_id: 19541, missing: 700 }, Remains { structure: 139, ref_id: 19536, missing: 0 }];
    upgrades::keep(&mut held, 1, 6, &remains).await?;
    let after = store::load(&mut held, 1).await?;
    let hurt = Stored { missing: 700, ..second };
    assert_eq!((after.guards.len(), after.owned[&6].employed), (0, 1));
    assert_eq!(after.works, [((6, 138), hurt), ((6, 139), first)].into());
    let order = care(138, hurt, Care::Repair, 699, 10);
    assert_eq!(store::apply(&mut held, 1, 6, 10, &order).await?, refused(codes::REPAIR_GOLD));
    let order = care(138, hurt, Care::Repair, 70_000, 10);
    let whole = Settled::Improved { guild: 1, structure: 138, now: second, branch: None, paid: 700 };
    assert_eq!(store::apply(&mut held, 1, 6, 10, &order).await?, whole);
    assert_eq!(store::apply(&mut held, 1, 6, 10, &order).await?, refused(codes::WRONG_STATE), "once");
    // Disbanding takes everything along.
    sqlx::query("DELETE FROM local_guild WHERE id = 1").execute(&mut *held).await?;
    let gone = store::load(&mut held, 1).await?;
    assert!(gone.owned.is_empty() && gone.works.is_empty() && gone.guards.is_empty());
    held.rollback().await?;

    // Somebody takes it: no guards and first forms at once, and no aide after the war.
    sqlx::query("INSERT INTO local_fortress_applicant (guild_id, server_id, fortress_id, side, fee, war) VALUES (3, 1, 6, 0, 0, $1)")
        .bind(war.start)
        .execute(&mut *tx)
        .await?;
    assert_eq!(campaign::take(&mut tx, 1, 6, &[3]).await?, Some(3));
    let taken = store::load(&mut tx, 1).await?;
    assert!(taken.guards.is_empty() && taken.works.is_empty());
    campaign::close(&mut tx, 1, 6).await?;
    upgrades::keep(&mut tx, 1, 6, &[Remains { structure: 138, ref_id: 19536, missing: 5 }]).await?;
    let after = store::load(&mut tx, 1).await?;
    assert_eq!((after.owned[&6].guild, after.owned[&6].employed), (3, 0));
    assert_eq!(after.works, [((6, 138), Stored { missing: 5, ..first })].into());
    tx.rollback().await
}

/// Characters 10 to 16 are in guild 1, which owns the fortress: the master, a
/// battle and a production administrator and others.
#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn production_transactions() -> Result<(), sqlx::Error> {
    use super::production::release;
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA fortress_production_test; SET LOCAL search_path TO fortress_production_test;
         CREATE TABLE characters(id int PRIMARY KEY, user_id int, server_id int DEFAULT 1, charname varchar,
           deletion_end timestamptz, gold bigint DEFAULT 1000000);
         INSERT INTO characters(id, user_id, charname) SELECT n, n, 'Player'||n FROM generate_series(1, 90) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
        "ALTER TABLE local_guild ADD COLUMN level smallint NOT NULL DEFAULT 1;
         ALTER TABLE local_guild ADD COLUMN IF NOT EXISTS points integer NOT NULL DEFAULT 0;
         ALTER TABLE local_guild_member ADD COLUMN IF NOT EXISTS role smallint NOT NULL DEFAULT 0;",
        include_str!("../../../../migrations/20261231030000_fortress_war.sql"),
        include_str!("../../../../migrations/20261231230500_fortress_defences.sql"),
        include_str!("../../../../migrations/20261231238000_fortress_production.sql"),
        "INSERT INTO local_guild(id, server_id, name, level, points) SELECT n, 1, 'Guild'||n, 3, 7500 FROM generate_series(1, 3) n;
         INSERT INTO local_guild_member(character_id, guild_id, grade, role)
           SELECT g * 10 + m, g, CASE m WHEN 0 THEN 3 ELSE 1 END, CASE m WHEN 1 THEN 4 ELSE 0 END
           FROM generate_series(1, 3) g, generate_series(0, 6) m;
         INSERT INTO local_fortress(server_id, fortress_id, guild_id) VALUES (1, 6, 1);",
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap().and_hms_opt(12, 0, 0).unwrap();
    let after = |seconds| start + chrono::Duration::seconds(seconds);
    let make = |make, now, who: i32, gold| Order::Make { make, now, purse: Purse { gold, account: who } };
    let begin = |count| Make::Start { item: BOMB, count };
    let refused = |code| Settled::Refused(code);
    let claim = |character: u32, count, seconds| Claim { server: 1, fortress: 6, character, item: BOMB, count, now: after(seconds) };

    let order = make(begin(1), start, 10, 1_000_000);
    assert_eq!(store::apply(&mut tx, 1, 6, 10, &order).await?, refused(codes::WRONG_STATE), "without a smith");
    let hire = Order::Employ { npc: 2, gold: 0, points: 0, purse: Purse { gold: 1_000_000, account: 10 } };
    assert_eq!(store::apply(&mut tx, 1, 6, 10, &hire).await?, Settled::Employed { guild: 1, mask: 2, paid: 0 });
    for (who, what, gold, code) in [
        (11, begin(1), 1_000_000, codes::NO_PERMISSION),
        (20, begin(1), 1_000_000, codes::NO_PERMISSION),
        (20, Make::Look, 1_000_000, codes::NO_PERMISSION),
        (10, begin(0), 1_000_000, codes::WRONG_STATE),
        (10, begin(11), 1_000_000, codes::TOO_MANY_GOODS),
        // The Bandit fortress does not make this one.
        (10, Make::Start { item: 19610, count: 1 }, 1_000_000, codes::WRONG_STATE),
        (10, begin(10), 99_999, codes::GOLD),
        (10, Make::Start { item: 24764, count: 2 }, 5_000_000, codes::GUILD_POINTS),
        (10, Make::Stop { item: BOMB }, 1_000_000, codes::NO_GOODS),
    ] {
        let mut inner = sqlx::Connection::begin(&mut *tx).await?;
        assert_eq!(store::apply(&mut inner, 1, 6, who, &make(what, start, who, gold)).await?, refused(code), "{who} {what:?}");
        inner.rollback().await?;
    }
    assert_eq!(release(&mut tx, claim(10, 1, 0)).await?, Some(codes::NO_GOODS));
    assert_eq!(store::apply(&mut tx, 1, 6, 16, &make(Make::Look, start, 16, 0)).await?, Settled::Goods(None));

    // 3 minutes for each. The second order comes too late.
    let done = store::apply(&mut tx, 1, 6, 10, &make(begin(10), start, 10, 1_000_000)).await?;
    assert_eq!(done, Settled::Producing { guild: 1, item: BOMB, count: 10, paid: 100_000, seconds: 1_800 });
    let late = store::apply(&mut tx, 1, 6, 10, &make(begin(10), start, 10, 900_000)).await?;
    assert_eq!(late, refused(codes::ALREADY_PRODUCING));
    let (gold, points): (i64, i32) =
        sqlx::query_as("SELECT gold, points FROM characters, local_guild g WHERE characters.id = 10 AND g.id = 1")
            .fetch_one(&mut *tx)
            .await?;
    assert_eq!((gold, points), (900_000, 7_500 - 1_820));
    let spent: Vec<(i32, i16)> = sqlx::query_as("SELECT points, kind FROM local_guild_spending").fetch_all(&mut *tx).await?;
    assert_eq!(spent, [(1_820, 4)]);
    let goods = |count, finished, remaining| Settled::Goods(Some(Goods { item: BOMB, count, finished, remaining }));
    let look = |seconds| make(Make::Look, after(seconds), 16, 0);
    assert_eq!(store::apply(&mut tx, 1, 6, 16, &look(1_799)).await?, goods(10, false, 1));

    // Collected in two parts and never more than there are.
    for (claim, code) in [
        (claim(10, 4, 1_799), codes::GOODS_NOT_FINISHED),
        (claim(11, 4, 1_800), codes::NO_PERMISSION),
        (claim(20, 4, 1_800), codes::NO_PERMISSION),
        (claim(10, 0, 1_800), codes::TOO_MANY_COLLECTED),
        (claim(10, 11, 1_800), codes::TOO_MANY_COLLECTED),
        (Claim { item: 19234, ..claim(10, 1, 1_800) }, codes::NO_GOODS),
    ] {
        assert_eq!(release(&mut tx, claim).await?, Some(code), "{claim:?}");
    }
    assert_eq!(release(&mut tx, claim(10, 4, 1_800)).await?, None);
    assert_eq!(store::apply(&mut tx, 1, 6, 16, &look(1_800)).await?, goods(6, true, 0));
    assert_eq!(release(&mut tx, claim(10, 10, 1_800)).await?, Some(codes::TOO_MANY_COLLECTED), "a second time");
    let mut rest = sqlx::Connection::begin(&mut *tx).await?;
    assert_eq!(release(&mut rest, claim(10, 6, 1_800)).await?, None);
    assert_eq!(release(&mut rest, claim(10, 6, 1_800)).await?, Some(codes::NO_GOODS));
    rest.rollback().await?;

    // The administrator makes it cheaper, and nothing comes back after a stop.
    sqlx::query("UPDATE local_guild_member SET role = 8 WHERE character_id = 12").execute(&mut *tx).await?;
    let stop = make(Make::Stop { item: BOMB }, after(2_000), 12, 0);
    assert_eq!(store::apply(&mut tx, 1, 6, 12, &stop).await?, Settled::Stopped { item: BOMB });
    assert_eq!(store::apply(&mut tx, 1, 6, 12, &stop).await?, refused(codes::NO_GOODS));
    let done = store::apply(&mut tx, 1, 6, 12, &make(begin(10), start, 12, 1_000_000)).await?;
    assert_eq!(done, Settled::Producing { guild: 1, item: BOMB, count: 10, paid: 85_000, seconds: 1_530 });
    assert_eq!(store::apply(&mut tx, 1, 6, 16, &look(1_530)).await?, goods(10, true, 0));

    // A blessing costs gold of the master and points of the guild.
    let blessing = blessing::Blessings::default().choose(6, 5, Duration::ZERO).unwrap();
    let bless = |who: i32, gold| Order::Bless { blessing, purse: Purse { gold, account: who } };
    for (who, gold, code) in [(12, 1_000_000, codes::NOT_MASTER), (20, 1_000_000, codes::NOT_MASTER), (10, 119_999, codes::GOLD)] {
        let mut inner = sqlx::Connection::begin(&mut *tx).await?;
        assert_eq!(store::apply(&mut inner, 1, 6, who, &bless(who, gold)).await?, refused(code), "{who}");
        inner.rollback().await?;
    }
    let money = "SELECT gold, points FROM characters, local_guild g WHERE characters.id = 10 AND g.id = 1";
    let before: (i64, i32) = sqlx::query_as(money).fetch_one(&mut *tx).await?;
    let done = store::apply(&mut tx, 1, 6, 10, &bless(10, before.0 as u64)).await?;
    assert_eq!(done, Settled::Blessed { guild: 1, blessing, paid: 120_000 });
    let now: (i64, i32) = sqlx::query_as(money).fetch_one(&mut *tx).await?;
    assert_eq!(now, (before.0 - 120_000, before.1 - 800));

    // In the war nobody comes to the smith. A new owner finds neither goods nor smith.
    let war = Opening { start, end: start + chrono::Duration::hours(2) };
    let mut fight = sqlx::Connection::begin(&mut *tx).await?;
    campaign::start(&mut fight, 1, &[6], war).await?;
    assert_eq!(release(&mut fight, claim(12, 1, 1_530)).await?, Some(codes::NOT_DURING_WAR));
    fight.rollback().await?;
    sqlx::query("UPDATE local_fortress SET guild_id = 2").execute(&mut *tx).await?;
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM local_fortress_production").fetch_one(&mut *tx).await?;
    assert_eq!(left, 0);
    assert_eq!(store::load(&mut tx, 1).await?.owned[&6].employed, 0);
    tx.rollback().await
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
        include_str!("../../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
        "ALTER TABLE local_guild ADD COLUMN level smallint NOT NULL DEFAULT 1;",
        include_str!("../../../../migrations/20261231030000_fortress_war.sql"),
        include_str!("../../../../migrations/20261229000028_owner_rules.sql").split("-- Taxes that").nth(1).map(|sql| sql.split_once('\n').unwrap().1).unwrap(),
        include_str!("../../../../migrations/20261231230500_fortress_defences.sql"),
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
    let owned = store::load(&mut tx, 1).await?.owned;
    assert_eq!(owned.keys().copied().collect::<Vec<_>>(), [1]);
    assert_eq!((owned[&1].name.as_str(), owned[&1].master.as_str(), owned[&1].alliance), ("One", "Player1", 4));
    assert!(owned[&1].admits(2) && !owned[&1].admits(3));
    assert_eq!(store::load(&mut tx, 2).await?, Snapshot::default(), "another server");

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
    sqlx::raw_sql("INSERT INTO local_guild_spending (guild_id, name, points, kind) VALUES (1, 'Player1', 500, 6), (2, 'P', 9, 5)")
        .execute(&mut *tx)
        .await?;
    let Settled::Spending(spent) = store::apply(&mut tx, 1, 1, 1, &Order::Spending).await? else { panic!("no rows") };
    assert_eq!(spent.iter().map(|row| (row.name.as_str(), row.points, row.kind)).collect::<Vec<_>>(), [("Player1", 500, 6)]);
    assert_eq!(store::apply(&mut tx, 1, 1, 2, &Order::Spending).await?, denied);
    let text = Order::Introduction(Some("Hi".into()));
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &text).await?, Settled::IntroductionSaved("Hi".into()));
    let read = store::apply(&mut tx, 1, 1, 1, &Order::Introduction(None)).await?;
    assert_eq!(read, Settled::Introduction("Hi".into()));

    // The next owner starts without a rate, a text and the taxes of the guild that
    // is gone, whether they were counted or not. A late trade pays nobody.
    let late = Tax { server: 1, fortress: 1, guild: 1, amount: 7 };
    late.write(&mut tx).await?;
    sqlx::query("DELETE FROM local_guild WHERE id = 1").execute(&mut *tx).await?;
    assert!(store::load(&mut tx, 1).await?.owned.is_empty());
    late.write(&mut tx).await?;
    store::claim(&mut tx, 1, &owners("Two")).await?;
    late.write(&mut tx).await?;
    let owned = store::load(&mut tx, 1).await?.owned;
    assert_eq!((owned[&1].guild, owned[&1].rate, owned[&1].introduction.as_str()), (2, 0, ""));
    assert_eq!(store::apply(&mut tx, 1, 1, 10, &Order::Look).await?, taxes(0));
    Tax { server: 1, fortress: 1, guild: 2, amount: 3 }.write(&mut tx).await?;
    assert_eq!(store::apply(&mut tx, 1, 1, 10, &levy(1, 5)).await?, Settled::Unknown, "the wallet changed");
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn war_transactions() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA fortress_war_test; SET LOCAL search_path TO fortress_war_test;
         CREATE TABLE characters(id int PRIMARY KEY, user_id int, server_id int DEFAULT 1, charname varchar,
           deletion_end timestamptz, gold bigint DEFAULT 1000);
         INSERT INTO characters(id, user_id, charname) SELECT n, n, 'Player'||n FROM generate_series(1, 90) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
        include_str!("../../../../migrations/20261229000028_owner_rules.sql").split("-- Taxes that").nth(1).map(|sql| sql.split_once('\n').unwrap().1).unwrap(),
        "ALTER TABLE local_guild ADD COLUMN level smallint NOT NULL DEFAULT 1;",
        include_str!("../../../../migrations/20261231030000_fortress_war.sql"),
        include_str!("../../../../migrations/20261231230500_fortress_defences.sql"),
        // Guild n has the members n*10 to n*10+6. The first one is the master.
        "INSERT INTO local_guild(id, server_id, name, level) SELECT n, 1, 'Guild'||n, 3 FROM generate_series(1, 8) n;
         INSERT INTO local_guild_member(character_id, guild_id, grade)
           SELECT g * 10 + m, g, CASE m WHEN 0 THEN 3 ELSE 1 END FROM generate_series(1, 8) g, generate_series(0, 6) m;
         UPDATE local_guild SET level = 2 WHERE id = 4;
         DELETE FROM local_guild_member WHERE character_id = 56;
         INSERT INTO local_alliance(id, leader) VALUES (4, 1);
         INSERT INTO local_alliance_guild VALUES (1, 4), (2, 4);
         INSERT INTO local_fortress(server_id, fortress_id, guild_id, tax_rate, tax_income) VALUES (1, 6, 1, 9, 70);",
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    let siege = |master: i32, gold| Order::Enrol { side: WarSide::Siege, fee: 400, seats: 3, gold, account: master };
    let defence = |master: i32| Order::Enrol { side: WarSide::Defence, fee: 400, seats: 3, gold: 1_000, account: master };
    let refused = |code| Settled::Refused(code);
    for (master, order, code) in [
        (31, siege(31, 1_000), codes::NOT_MASTER),
        (40, siege(40, 1_000), codes::GUILD_LEVEL),
        (50, siege(50, 1_000), codes::TOO_FEW_MEMBERS),
        (10, siege(10, 1_000), codes::OWNS_FORTRESS),
        (20, siege(20, 1_000), codes::ALLIANCE),
        (30, defence(30), codes::ALLIANCE),
        (30, siege(30, 399), codes::GOLD),
        (30, Order::Withdraw { side: WarSide::Siege }, codes::NO_APPLICATION),
    ] {
        assert_eq!(store::apply(&mut tx, 1, 6, master, &order).await?, refused(code), "{master} {order:?}");
    }
    let one = |guild, side, alliance| Applicant { guild, fortress: 6, side, alliance };
    let paid = store::apply(&mut tx, 1, 6, 30, &siege(30, 1_000)).await?;
    assert_eq!(paid, Settled::Enrolled { applicant: one(3, WarSide::Siege, 0), paid: 400 });
    assert_eq!(store::apply(&mut tx, 1, 6, 30, &siege(30, 600)).await?, refused(codes::ALREADY_APPLIED));
    let gold = "SELECT gold FROM characters WHERE id = $1";
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).bind(30).fetch_one(&mut *tx).await?, 600);
    let free = store::apply(&mut tx, 1, 6, 20, &defence(20)).await?;
    assert_eq!(free, Settled::Enrolled { applicant: one(2, WarSide::Defence, 4), paid: 0 });
    // No refund, and the side has to fit.
    let withdraw = |side| Order::Withdraw { side };
    assert_eq!(store::apply(&mut tx, 1, 6, 30, &withdraw(WarSide::Defence)).await?, refused(codes::NO_APPLICATION));
    let gone = store::apply(&mut tx, 1, 6, 30, &withdraw(WarSide::Siege)).await?;
    assert_eq!(gone, Settled::Withdrawn { guild: 3, side: WarSide::Siege });
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).bind(30).fetch_one(&mut *tx).await?, 600);
    for (master, carried) in [(30, 600), (60, 1_000)] {
        assert!(matches!(store::apply(&mut tx, 1, 6, master, &siege(master, carried)).await?, Settled::Enrolled { .. }));
    }
    assert_eq!(store::apply(&mut tx, 1, 6, 70, &siege(70, 1_000)).await?, refused(codes::WRONG_STATE), "full");

    // The wrong guild first, then the war, a restart and the fall of the heart.
    let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap().and_hms_opt(20, 0, 0).unwrap();
    let week = |n| Opening {
        start: start + chrono::Duration::weeks(n),
        end: start + chrono::Duration::weeks(n) + chrono::Duration::hours(2),
    };
    campaign::start(&mut tx, 1, &[6], week(0)).await?;
    assert_eq!(campaign::take(&mut tx, 1, 6, &[7, 99]).await?, None, "nobody of this war");
    assert_eq!(campaign::take(&mut tx, 1, 6, &[99, 7, 3, 6]).await?, Some(3));
    assert_eq!(campaign::take(&mut tx, 1, 6, &[3, 6]).await?, Some(3), "asked again");
    campaign::start(&mut tx, 1, &[6], week(0)).await?;
    let during = store::load(&mut tx, 1).await?;
    assert_eq!((during.owned[&6].guild, during.owned[&6].rate, during.applicants.len()), (1, 9, 3));
    assert_eq!(during.taken[&6].as_ref().unwrap().guild, 3);
    campaign::close_past(&mut tx, 1, week(0).start).await?;
    assert_eq!(store::load(&mut tx, 1).await?, during, "not over");

    for _ in 0..2 {
        campaign::close_past(&mut tx, 1, week(0).end).await?;
        let after = store::load(&mut tx, 1).await?;
        assert_eq!((after.owned[&6].guild, after.owned[&6].rate), (3, 0));
        assert!(after.taken.is_empty() && after.applicants.is_empty());
    }
    assert_eq!(store::apply(&mut tx, 1, 6, 30, &Order::Look).await?, Settled::Taxes { rate: 0, income: 0 });

    // Nobody takes it: the owner and the taxes stay.
    Tax { server: 1, fortress: 6, guild: 3, amount: 5 }.write(&mut tx).await?;
    campaign::start(&mut tx, 1, &[6], week(1)).await?;
    campaign::close(&mut tx, 1, 6).await?;
    assert_eq!(store::apply(&mut tx, 1, 6, 30, &Order::Look).await?, Settled::Taxes { rate: 0, income: 5 });

    // The holder disbands in the war. Then the fortress belongs to nobody.
    assert!(matches!(store::apply(&mut tx, 1, 6, 60, &siege(60, 600)).await?, Settled::Enrolled { .. }));
    campaign::start(&mut tx, 1, &[6], week(2)).await?;
    assert_eq!(campaign::take(&mut tx, 1, 6, &[6]).await?, Some(6));
    sqlx::query("DELETE FROM local_guild WHERE id = 6").execute(&mut *tx).await?;
    let during = store::load(&mut tx, 1).await?;
    assert_eq!((during.taken.get(&6), during.applicants.len()), (Some(&None), 0));
    // The next war closes one that was forgotten.
    campaign::start(&mut tx, 1, &[6], week(3)).await?;
    let after = store::load(&mut tx, 1).await?;
    assert!(after.owned.is_empty() && after.taken.is_empty());
    assert_eq!(after.over, [(6, week(2).start)].into());
    // An application that is too late costs nothing, and nobody leaves now.
    let late = codes::NOT_APPLICATION_PERIOD;
    assert_eq!(store::apply(&mut tx, 1, 6, 70, &siege(70, 1_000)).await?, refused(late));
    assert_eq!(store::apply(&mut tx, 1, 6, 70, &withdraw(WarSide::Siege)).await?, refused(late));
    campaign::close(&mut tx, 1, 6).await?;

    // A war that was left behind takes only its own applications with it.
    let guilds = |snapshot: &Snapshot| snapshot.applicants.iter().map(|one| one.guild).collect::<Vec<_>>();
    for master in [70, 80] {
        assert!(matches!(store::apply(&mut tx, 1, 6, master, &siege(master, 1_000)).await?, Settled::Enrolled { .. }));
    }
    campaign::start(&mut tx, 1, &[6], week(4)).await?;
    sqlx::query("UPDATE local_fortress_applicant SET war = NULL WHERE guild_id = 8").execute(&mut *tx).await?;
    campaign::close_past(&mut tx, 1, week(5).start).await?;
    let after = store::load(&mut tx, 1).await?;
    assert_eq!((guilds(&after), after.over.clone()), (vec![8], [(6, week(4).start)].into()));

    // A war that is taken back leaves the applications and is not over.
    campaign::start(&mut tx, 1, &[6], week(5)).await?;
    campaign::release(&mut tx, 1, week(5).start, None).await?;
    assert_eq!(store::load(&mut tx, 1).await?, after);
    let wars = "SELECT count(*) FROM local_fortress_war";
    assert_eq!(sqlx::query_scalar::<_, i64>(wars).fetch_one(&mut *tx).await?, 0);

    // After a restart in the middle: the same war, a fortress that is not in the
    // list any more, and one that was taken before.
    let middle = week(5).start + chrono::Duration::hours(1);
    campaign::start(&mut tx, 1, &[6], week(5)).await?;
    campaign::tidy(&mut tx, 1, middle, &[6], Some(week(5))).await?;
    assert_eq!(sqlx::query_scalar::<_, i64>(wars).fetch_one(&mut *tx).await?, 1);
    campaign::tidy(&mut tx, 1, middle, &[1], Some(week(5))).await?;
    assert_eq!(sqlx::query_scalar::<_, i64>(wars).fetch_one(&mut *tx).await?, 0);
    assert_eq!(store::load(&mut tx, 1).await?, after);
    campaign::start(&mut tx, 1, &[1, 6], week(5)).await?;
    assert_eq!(campaign::take(&mut tx, 1, 6, &[8]).await?, Some(8));
    campaign::tidy(&mut tx, 1, middle, &[1], Some(week(5))).await?;
    let taken = store::load(&mut tx, 1).await?;
    assert_eq!((taken.owned[&6].guild, guilds(&taken)), (8, vec![]));
    assert_eq!(taken.over, [(6, week(5).start)].into(), "the other fortress still has this war");
    campaign::release(&mut tx, 1, week(5).start, None).await?;

    // The rows of two fortresses can be closed in any order. The clock went back
    // far for one war and only a little for the other.
    let hour = chrono::Duration::hours(1);
    let ahead = Opening { start: week(8).start + hour * 3, end: week(8).end + hour * 3 };
    let taken = "INSERT INTO local_fortress_war (server_id, fortress_id, starts_at, ends_at, taken, holder) VALUES (1, $1, $2, $3, true, $4)";
    for order in [[6, 1], [1, 6]] {
        let mut inner = sqlx::Connection::begin(&mut *tx).await?;
        assert!(matches!(store::apply(&mut inner, 1, 6, 70, &siege(70, 600)).await?, Settled::Enrolled { .. }));
        for fortress in order {
            let war = if fortress == 6 { ahead } else { week(8) };
            sqlx::query(taken).bind(fortress).bind(war.start).bind(war.end).bind(7).execute(&mut *inner).await?;
        }
        sqlx::query("UPDATE local_fortress_applicant SET war = $1").bind(ahead.start).execute(&mut *inner).await?;
        campaign::tidy(&mut inner, 1, week(8).start - hour, &[1, 6], None).await?;
        let after = store::load(&mut inner, 1).await?;
        // The war for fortress 6 is still to come, with its application.
        assert_eq!((after.owned[&6].guild, guilds(&after)), (8, vec![7]));
        assert_eq!(after.over, [(1, week(8).start), (6, week(5).start)].into());
        assert_eq!((after.owned[&1].guild, after.taken.len()), (7, 0));
        inner.rollback().await?;
    }

    // After a restart the war never went on. Only a conquest before it counts.
    for (ended, owner, waiting, over) in [(true, 7, vec![], 8), (false, 8, vec![7], 5)] {
        let mut inner = sqlx::Connection::begin(&mut *tx).await?;
        assert!(matches!(store::apply(&mut inner, 1, 6, 70, &siege(70, 600)).await?, Settled::Enrolled { .. }));
        campaign::start(&mut inner, 1, &[1, 6], week(8)).await?;
        assert_eq!(campaign::take(&mut inner, 1, 6, &[7]).await?, Some(7));
        campaign::settle(&mut inner, 1, week(8).start, ended).await?;
        let after = store::load(&mut inner, 1).await?;
        assert_eq!((after.owned[&6].guild, guilds(&after)), (owner, waiting));
        assert_eq!(after.over, [(6, week(over).start)].into(), "nobody took the other one");
        assert_eq!(sqlx::query_scalar::<_, i64>(wars).fetch_one(&mut *inner).await?, 0);
        inner.rollback().await?;
    }

    // The fee goes back only to the wallet that the server knows.
    assert!(matches!(store::apply(&mut tx, 1, 6, 70, &siege(70, 600)).await?, Settled::Enrolled { .. }));
    let refund = |gold| Order::Refund { side: WarSide::Siege, purse: Purse { gold, account: 70 } };
    let mut inner = sqlx::Connection::begin(&mut *tx).await?;
    assert_eq!(store::apply(&mut inner, 1, 6, 70, &refund(999)).await?, Settled::Unknown);
    inner.rollback().await?;
    let back = Settled::Refunded { guild: 7, side: WarSide::Siege, fee: 400 };
    assert_eq!(store::apply(&mut tx, 1, 6, 70, &refund(200)).await?, back);
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).bind(70).fetch_one(&mut *tx).await?, 600);
    assert_eq!(store::apply(&mut tx, 1, 6, 70, &refund(600)).await?, refused(codes::NO_APPLICATION), "once");

    // A guild owns one fortress at most, also through the configuration.
    assert!(matches!(store::apply(&mut tx, 1, 6, 70, &siege(70, 600)).await?, Settled::Enrolled { .. }));
    let owners = FortressOwners { jangan: Some("Guild7".into()), ..default() };
    store::claim(&mut tx, 1, &owners).await?;
    assert!(!store::load(&mut tx, 1).await?.owned.contains_key(&1));
    sqlx::query("UPDATE local_fortress SET guild_id = NULL WHERE fortress_id = 1").execute(&mut *tx).await?;
    sqlx::query("INSERT INTO local_fortress(server_id, fortress_id, guild_id) VALUES (1, 1, 7)").execute(&mut *tx).await?;
    campaign::start(&mut tx, 1, &[6], week(6)).await?;
    assert_eq!(campaign::take(&mut tx, 1, 6, &[7]).await?, None);
    assert_eq!(campaign::take(&mut tx, 1, 6, &[7, 8]).await?, Some(8));
    tx.rollback().await
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2, and run this test alone"]
fn the_shipped_files_know_every_structure() {
    use crate::world::WorldData;
    use silkroad_definitions::type_id::{ObjectEntity, ObjectNonPlayer, ObjectType};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let name = |id| WorldData::characters().find_id(id).unwrap().common.id.as_str();
    for fortress in &catalog::FORTRESSES {
        assert!(name(fortress.official).contains("_FORTRESS_OFFICIAL"), "{}", name(fortress.official));
        let mut kinds = [0; 5];
        for place in structures::places(fortress.id) {
            let model = WorldData::characters().find_id(place.ref_id).unwrap();
            // The shared crate writes these like structures.
            let kind = ObjectType::from_type_id(&model.common.type_id);
            let structure = matches!(
                kind,
                Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::FortificationStructure(_))))
            );
            assert!(structure && model.hp > 0, "{}", place.id);
            kinds[place.kind as usize] += 1;
        }
        assert!(kinds[0] == 1 && kinds[1..].iter().all(|count| *count >= 2), "{kinds:?}");
    }
    for (pulley, fortress) in [(19566, 1), (24149, 6), (24150, 6), (24151, 3), (40940, 4)] {
        assert_eq!(catalog::of_pulley(name(pulley)).map(|place| place.id), Some(fortress));
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2, and run this test alone"]
fn the_shipped_gates_lead_into_their_fortress() {
    use crate::world::WorldData;
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    catalog::load(&media).unwrap();
    use silkroad_protocol::world::{ROC_GATE_BUILDING, TEMPLE_GATES, TOMB_GATE_BUILDING};
    // `00DC6520` reads one more block for these before the menu. The server knows the two numbers of
    // the temple, the entries of the Pharaoh's Tomb and the levels of Mount Roc.
    let mut known_gates = Vec::new();
    for (gate, building, _) in WorldData::return_gates() {
        let name = building.common.id.as_str();
        let special = ["TOMB_GATE_IN", "DESERT_MERCHANT_HUNTER_GATE", "DESERT_THIEF_GATE", "SETH_TELEPORT", "TAHOMET_GATE"]
            .iter()
            .any(|special| name.contains(special));
        let known = TEMPLE_GATES.contains(&building.common.ref_id)
            || [ROC_GATE_BUILDING, TOMB_GATE_BUILDING].contains(&building.common.ref_id);
        assert_eq!(special, known, "{}", gate.code);
        assert_eq!(name.contains("TOMB_GATE_IN"), building.common.ref_id == TOMB_GATE_BUILDING, "{name}");
        known_gates.extend(known.then_some(building.common.ref_id));
    }
    known_gates.sort();
    assert_eq!(known_gates, [ROC_GATE_BUILDING, TOMB_GATE_BUILDING, TEMPLE_GATES[0], TEMPLE_GATES[1]]);
    for fortress in &catalog::FORTRESSES {
        for place in structures::places(fortress.id) {
            let there = catalog::at(place.stand().location().region());
            assert_eq!(there.map(|there| there.id), Some(fortress.id), "{}", place.id);
        }
    }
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
