use super::super::fixture::{join, received};
use super::*;
use store::Saved;
use crate::comp::npc::NpcMenu;
use crate::game::prompts::{Owner, Reply};
use crate::world::EntityLookup;
use silkroad_game_base::{GlobalPosition, Heading};
use silkroad_protocol::local_guild::GuildState;
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use skrillax_server::DetachedPeer;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::sync::Arc;
use std::time::Instant;
use tokio::runtime::Runtime;

pub(in crate::chat) const MANAGER: u32 = 77;

/// The pool points at a closed port, so every real query fails.
pub(in crate::chat) fn app(runtime: &Arc<Runtime>, on: bool) -> App {
    let _guard = runtime.enter();
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy_with(PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.guild_extras = on;
    let mut app = App::new();
    app.insert_resource(config)
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .init_resource::<Time>()
        .init_resource::<Queue>()
        .init_resource::<Directory>()
        .init_resource::<EntityLookup>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .init_resource::<crate::game::exchange::Exchanges>()
        .init_resource::<crate::game::revival::Offers>()
        .init_resource::<crate::game::party::Parties>()
        .add_message::<ClientDisconnectedEvent>()
        .add_message::<Reply>();
    install(&mut app);
    app
}

pub(in crate::chat) fn place(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 2000.0)), Heading(0.0))
}

/// A guild master with 100 skill points who selected the guild manager.
pub(in crate::chat) fn master(app: &mut App, id: u32, guild: u32, x: f32) -> (Entity, DetachedPeer) {
    let npc = NPC { raw_heading: 0, menu: NpcMenu::Special, option_mask: CREATE_MASK, travel: None };
    let manager = app.world_mut().spawn((GameEntity { unique_id: MANAGER, ref_id: 2021 }, place(x), npc)).id();
    let name = format!("P{id}");
    let (entity, peer) = join(app, id, &name);
    app.world_mut().entity_mut(entity).insert((
        Health::new(100),
        place(x),
        SP::new(100),
        GoldPouch::new(5_000_000),
        PlayerInventory::for_test(49),
        Target::for_test(manager),
        GameEntity { unique_id: id, ref_id: 1907 },
    ));
    app.world_mut().resource_mut::<EntityLookup>().add_player(name, entity, id);
    app.world_mut().resource_mut::<Directory>().0.insert(entity, (guild, "Dawn".into()));
    app.world_mut()
        .resource_mut::<Queue>()
        .remember(entity, GuildState { guild, grade: 3, ..default() });
    (entity, peer)
}

pub(in crate::chat) fn ask<T: Send + Sync + 'static>(app: &mut App, player: Entity, input: T) {
    app.world_mut().write_message(PlayerInputEvent::new(player, input));
    app.update();
}

pub(in crate::chat) fn run_until(app: &mut App, done: impl Fn(&App) -> bool) {
    let started = Instant::now();
    while !done(app) {
        assert!(started.elapsed() < Duration::from_secs(20), "never settled");
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
}

fn idle(app: &App) -> bool {
    let work = app.world().resource::<Work>();
    work.jobs.is_empty() && work.raises.is_empty()
}

fn points(app: &App, player: Entity) -> u32 {
    app.world().get::<SP>(player).unwrap().current()
}

fn held(app: &App, player: Entity) -> bool {
    app.world().entity(player).contains::<ProgressHold>()
}

fn gold(app: &App, player: Entity) -> u64 {
    app.world().get::<GoldPouch>(player).unwrap().amount()
}

/// Replaces the answer of the database.
fn answer(app: &mut App, settled: Option<Settled>) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<Work>().jobs[0].result = rx;
    match settled {
        Some(settled) => drop(tx.send(settled)),
        None => drop(tx),
    }
    app.update();
}

fn disconnects(app: &App) -> usize {
    app.world().resource::<Messages<ClientDisconnectedEvent>>().len()
}

fn error(result: &GuildAck) -> u16 {
    match result {
        GuildAck::Failure { error } => *error,
        GuildAck::Success => 0,
    }
}

#[test]
fn mercenary_ability_requests_never_spend_or_queue_a_guild_mutation() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    let initial = gold(&app, player);
    for ability in [1, 2, 4, 8, 16, 0, 0, 3, 255] {
        ask(&mut app, player, MercenaryAbilityRequest { npc: MANAGER, ability });
        assert_eq!(received::<MercenaryAbilityReply>(&peer), [MercenaryAbilityReply::Failure { error: 0x4c52 }]);
    }
    ask(&mut app, player, MercenaryAbilityRequest { npc: MANAGER + 1, ability: 1 });
    assert_eq!(received::<MercenaryAbilityReply>(&peer), [MercenaryAbilityReply::Failure { error: TOO_FAR }]);
    app.world_mut().resource_mut::<Directory>().0.remove(&player);
    ask(&mut app, player, MercenaryAbilityRequest { npc: MANAGER, ability: 1 });
    assert_eq!(received::<MercenaryAbilityReply>(&peer), [MercenaryAbilityReply::Failure { error: NO_GUILD }]);
    assert_eq!(gold(&app, player), initial);
    assert!(idle(&app) && !held(&app, player));
}

#[test]
fn while_the_switch_is_off_requests_are_ignored() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, false);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    ask(&mut app, player, MercenaryAbilityRequest { npc: MANAGER, ability: 1 });
    assert!(received::<MercenaryAbilityReply>(&peer).is_empty());
    ask(&mut app, player, ContributeRequest { amount: 50 });
    ask(&mut app, player, NoticeRequest { title: "a".into(), text: "b".into() });
    ask(&mut app, player, LevelUpRequest { npc: MANAGER });
    ask(&mut app, player, AllianceInvite { target: 1 });
    ask(&mut app, player, HistoryRequest { npc: MANAGER });
    ask(&mut app, player, ElectionRequest { npc: MANAGER });
    ask(&mut app, player, BallotRequest { key: 1 });
    ask(&mut app, player, VoteRequest { npc: MANAGER, key: 1, candidate: 0 });
    ask(&mut app, player, RecallAnswer { job: 1, sender: 1, accept: 1 });
    assert!(app.world().resource::<Plates>().shown.is_empty());
    assert!(peer.sent().is_none() && idle(&app));
    assert_eq!(points(&app, player), 100);
}

#[test]
fn a_contribution_holds_the_points_and_a_refused_one_costs_nothing() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    for amount in [0, 101, u32::MAX] {
        ask(&mut app, player, ContributeRequest { amount });
        assert_eq!(received::<ContributeReply>(&peer), [ContributeReply::Failure { error: NOT_DONE }]);
    }
    assert!(idle(&app));
    ask(&mut app, player, ContributeRequest { amount: 60 });
    // The balance stays complete, but no save writes it and nothing else can spend it.
    assert_eq!((points(&app, player), held(&app, player)), (100, true));
    // A second one while the first is open cannot start.
    ask(&mut app, player, ContributeRequest { amount: 40 });
    assert_eq!(received::<ContributeReply>(&peer), [ContributeReply::Failure { error: BUSY }]);
    answer(&mut app, Some(Settled::Refused(NOT_DONE)));
    assert_eq!((points(&app, player), held(&app, player)), (100, false));
    assert_eq!(received::<ContributeReply>(&peer), [ContributeReply::Failure { error: NOT_DONE }]);
    assert_eq!(disconnects(&app), 0);
}

#[test]
fn contributing_and_withdrawing_skills_exclude_each_other() {
    use crate::comp::mastery::MasteryKnowledge;
    use crate::comp::skill::SkillBook;
    use crate::persistence::PersistenceCollection;
    use silkroad_protocol::withdrawal::{WithdrawSkillReply, WithdrawSkillRequest};
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    app.world_mut().resource_mut::<GameConfig>().systems.item_extras = true;
    app.init_resource::<crate::game::inventory::checkout::Pending>().init_resource::<Time<bevy::time::Real>>();
    crate::game::withdrawal::install(&mut app);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    app.world_mut().entity_mut(player).insert((
        SkillBook::new(&[]),
        MasteryKnowledge::new(&[]),
        PersistenceCollection::<SkillBook>::default(),
    ));
    let withdraw = WithdrawSkillRequest { skill: 3, keep: 0, potion: 3828 };
    ask(&mut app, player, ContributeRequest { amount: 60 });
    // Without the guard this would look up the skill, which the test has no data for.
    ask(&mut app, player, withdraw);
    assert_eq!(received::<WithdrawSkillReply>(&peer).len(), 1);
    assert_eq!((points(&app, player), held(&app, player)), (100, true));
    answer(&mut app, Some(Settled::Refused(NOT_DONE)));
    assert_eq!((points(&app, player), held(&app, player)), (100, false));
    // The other way round the bag is locked until the withdrawal is stored.
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(5));
    app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
    received::<ContributeReply>(&peer);
    ask(&mut app, player, ContributeRequest { amount: 60 });
    assert_eq!(received::<ContributeReply>(&peer), [ContributeReply::Failure { error: BUSY }]);
    assert!(idle(&app) && points(&app, player) == 100);
}

#[test]
fn a_stored_contribution_is_paid_once_and_an_unknown_one_keeps_the_hold() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    ask(&mut app, player, ContributeRequest { amount: 60 });
    // Points gained meanwhile stay.
    app.world_mut().get_mut::<SP>(player).unwrap().gain(7);
    answer(&mut app, Some(Settled::Saved(Saved::sync(vec![9]))));
    assert_eq!(received::<ContributeReply>(&peer), [ContributeReply::Success { amount: 60 }]);
    assert_eq!((points(&app, player), disconnects(&app), held(&app, player)), (47, 0, false));
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(5));
    ask(&mut app, player, ContributeRequest { amount: 10 });
    answer(&mut app, None);
    // The last save must not write a balance. The next login reads the stored one.
    assert_eq!((points(&app, player), disconnects(&app), held(&app, player)), (47, 1, true));
    ask(&mut app, player, ContributeRequest { amount: 10 });
    assert_eq!(received::<ContributeReply>(&peer), [ContributeReply::Failure { error: BUSY }]);
    assert!(received::<ContributeReply>(&peer).is_empty());
}

#[test]
fn raising_the_level_needs_the_manager_and_locks_the_wallet() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    ask(&mut app, player, LevelUpRequest { npc: MANAGER + 1 });
    assert_eq!(error(&received::<LevelUpReply>(&peer)[0].result), TOO_FAR);
    ask(&mut app, player, LevelUpRequest { npc: MANAGER });
    let busy = |app: &App| app.world().get::<PlayerInventory>(player).unwrap().busy();
    assert!(busy(&app));
    ask(&mut app, player, LevelUpRequest { npc: MANAGER });
    assert_eq!(error(&received::<LevelUpReply>(&peer)[0].result), BUSY);
    run_until(&mut app, idle);
    assert_eq!(error(&received::<LevelUpReply>(&peer)[0].result), NOT_DONE);
    assert_eq!(gold(&app, player), 5_000_000);
    assert!(!busy(&app));

    // Gold leaves the live wallet only with a stored level.
    for (outcome, left, gone) in [(Raised::Saved { cost: 3_000_000 }, 2_000_000, 0), (Raised::Reload, 2_000_000, 1)] {
        app.world_mut().resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
            let tasks = world.resource::<TaskCreator>().clone();
            let mut vitals = world.resource_mut::<VitalWrites>();
            let write = writes.enqueue_wallet(&mut vitals, &tasks, 1, 1, async move { outcome }).unwrap();
            let raise = Raise { player, character: 1, guild: 9, write, discarding: false };
            world.resource_mut::<Work>().raises.push(raise);
        });
        run_until(&mut app, |app| {
            app.world().resource::<Work>().raises.iter().all(|raise| raise.discarding)
        });
        assert_eq!((gold(&app, player), disconnects(&app)), (left, gone));
    }
    assert_eq!(received::<LevelUpReply>(&peer).len(), 1, "the unknown result has no reply");
}

#[test]
fn notices_and_titles_are_checked_before_the_database() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    ask(&mut app, player, NoticeRequest { title: String::new(), text: "b".into() });
    assert_eq!(error(&received::<NoticeReply>(&peer)[0].result), NO_TITLE);
    ask(&mut app, player, TitleRequest { member: 2, title: "%s".into() });
    assert_eq!(received::<TitleReply>(&peer), [TitleReply::Failure { error: BAD_LETTERS }]);
    ask(&mut app, player, TitleRequest { member: 2, title: "Ace".into() });
    answer(&mut app, Some(Settled::Saved(Saved::sync(vec![9]))));
    assert_eq!(received::<TitleReply>(&peer), [TitleReply::Success { guild: 9, member: 2, title: "Ace".into() }]);
    app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0;
    ask(&mut app, player, NoticeRequest { title: "a".into(), text: "b".into() });
    assert_eq!(error(&received::<NoticeReply>(&peer)[0].result), DEAD);
    app.world_mut().resource_mut::<Directory>().0.clear();
    app.world_mut().get_mut::<Health>(player).unwrap().current_health = 1;
    ask(&mut app, player, NoticeRequest { title: "a".into(), text: "b".into() });
    assert_eq!(error(&received::<NoticeReply>(&peer)[0].result), DENIED);
}

fn reply(app: &mut App, player: Entity, answer: u8) {
    let input = InvitationAnswer::Accept { answer };
    app.world_mut().write_message(Reply { player, owner: Owner::Guild, input });
    app.update();
}

#[test]
fn alliance_departure_only_reaches_clients_with_the_old_roster_after_commit() {
    use silkroad_protocol::local_guild::GuildChange;
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (leader, first) = master(&mut app, 1, 9, 0.0);
    let (ally, second) = master(&mut app, 2, 10, 0.0);
    let (third, other) = master(&mut app, 3, 11, 0.0);
    let (stale, missing) = master(&mut app, 4, 9, 0.0);
    let (private, local) = master(&mut app, 5, 9, 0.0);
    let (_, new) = master(&mut app, 6, 9, 0.0);
    let (outsider, foreign) = master(&mut app, 7, 12, 0.0);
    let (loading, in_transit) = master(&mut app, 8, 9, 0.0);
    let roster = |guild, count: u32| sheet::Sheet {
        guild,
        alliance: Some(AllianceInfo {
            id: 8,
            leader: 9,
            emblem: 0,
            guilds: (9..9 + count)
                .map(|id| AllianceGuild {
                    id, name: format!("G{id}"), level: 2, master: "Master".into(), model: 1907, members: 1,
                })
                .collect(),
        }),
        ..default()
    };
    let mut queue = app.world_mut().resource_mut::<Queue>();
    for (entity, guild) in [(leader, 9), (ally, 10), (third, 11), (private, 9), (outsider, 12)] {
        queue.remember_sheet(entity, roster(guild, 3));
    }
    queue.remember_sheet(stale, roster(9, 2));
    queue.remember_sheet(loading, roster(9, 3));
    queue.subscribe_local(private);
    let saved = |change| Some(Settled::Saved(Saved { guilds: vec![9, 10, 11], departure: Some((8, change)) }));
    let changes = |peer: &DetachedPeer| received::<GuildChange>(peer);
    ask(&mut app, leader, AllianceExpel { guild: 11 });
    answer(&mut app, Some(Settled::Refused(DENIED)));
    assert_eq!(error(&received::<AllianceExpelReply>(&first)[0].result), DENIED);
    assert!(changes(&second).is_empty() && changes(&other).is_empty());
    ask(&mut app, leader, AllianceExpel { guild: 11 });
    assert!(changes(&first).is_empty());
    app.world_mut().get_mut::<Player>(loading).unwrap().character.state = SpawningState::Loading;
    answer(&mut app, saved(AllianceDeparture::Expelled { guild: 11 }));
    for peer in [&first, &second, &other] {
        assert!(matches!(changes(peer)[..], [GuildChange::Alliance { change: AllianceDeparture::Expelled { guild: 11 } }]));
    }
    for peer in [&missing, &local, &new, &foreign, &in_transit] {
        assert!(changes(peer).is_empty());
    }
    app.update();
    assert!(changes(&second).is_empty(), "do not repeat the notice on another tick");

    // The leader dissolves the alliance. No guild ID is required for this form.
    ask(&mut app, leader, AllianceLeave);
    answer(&mut app, saved(AllianceDeparture::Breakup));
    assert!(changes(&in_transit).is_empty());
    assert!(matches!(changes(&second)[..], [GuildChange::Alliance { change: AllianceDeparture::Breakup }]));
    assert!(app.world().resource::<Queue>().sheet(ally).unwrap().alliance.is_none());
}

#[test]
fn an_alliance_needs_two_masters_who_stand_together_and_agree() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, one_peer) = master(&mut app, 1, 9, 0.0);
    let (two, two_peer) = master(&mut app, 2, 10, 100.0);
    let (_, _far) = master(&mut app, 3, 11, 9000.0);
    let (_, _same) = master(&mut app, 4, 9, 0.0);
    let next = |app: &mut App| app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(5));
    for (target, code) in [(50, NO_MEMBER), (3, TOO_FAR), (4, OWN_GUILD), (1, OWN_GUILD)] {
        ask(&mut app, one, AllianceInvite { target });
        assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), code);
    }
    // A hidden master is not there for somebody who cannot see them.
    app.world_mut().entity_mut(two).insert(crate::game::stealth::Hidden::for_test());
    ask(&mut app, one, AllianceInvite { target: 2 });
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), NO_MEMBER);
    app.world_mut().entity_mut(two).remove::<crate::game::stealth::Hidden>();
    let rank = |app: &mut App, grade| {
        let state = GuildState { guild: 10, grade, ..default() };
        app.world_mut().resource_mut::<Queue>().remember(two, state);
    };
    rank(&mut app, 2);
    ask(&mut app, one, AllianceInvite { target: 2 });
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), TARGET_DENIED);
    rank(&mut app, 3);

    // Refused, then unanswered. An answer without a prompt does nothing.
    next(&mut app);
    ask(&mut app, one, AllianceInvite { target: 2 });
    assert!(matches!(received::<PartyInvitation>(&two_peer)[..], [PartyInvitation::Alliance { uid: 1 }]));
    assert!(app.world().resource::<Directory>().has_prompt(two));
    reply(&mut app, two, 0);
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), REFUSED);
    reply(&mut app, two, 1);
    assert!(idle(&app));
    next(&mut app);
    ask(&mut app, one, AllianceInvite { target: 2 });
    app.world_mut().resource_mut::<Time>().advance_by(PROMPT_TIMEOUT);
    app.update();
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), REFUSED);
    assert!(!app.world().resource::<Directory>().has_prompt(two));

    // A master who was replaced meanwhile cannot accept.
    ask(&mut app, one, AllianceInvite { target: 2 });
    rank(&mut app, 1);
    reply(&mut app, two, 1);
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), NOT_DONE);
    rank(&mut app, 3);
    next(&mut app);
    ask(&mut app, one, AllianceInvite { target: 2 });
    reply(&mut app, two, 1);
    assert!(!idle(&app));
    answer(&mut app, Some(Settled::Saved(Saved::sync(vec![9, 10]))));
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), 0);
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn guild_transactions() -> Result<(), sqlx::Error> {
    use super::guard::{refusal, ALLIED, STORAGE_FILLED, STORAGE_IN_USE};
    use silkroad_protocol::local_guild::{GuildRequest, ACCEPT, DISBAND, LEAVE, PERMISSIONS};
    use store::{apply, try_raise};

    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA guild_extras_test; SET LOCAL search_path TO guild_extras_test;
         CREATE TABLE characters(id int PRIMARY KEY,user_id int,server_id int DEFAULT 1,charname varchar,
           deletion_end timestamptz,level smallint DEFAULT 20,gold bigint DEFAULT 5000000,sp int DEFAULT 6000,
           character_type int DEFAULT 1907,region smallint DEFAULT 25255,last_logout timestamptz);
         INSERT INTO characters(id,user_id,charname) SELECT n,n,'Player'||n FROM generate_series(1,40) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../../migrations/20261219000002_guild_rights.sql"),
        include_str!("../../../../migrations/20261227000009_guild_extras.sql"),
        include_str!("../../../../migrations/20261227000010_guild_storage.sql"),
        include_str!("../../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../../migrations/20261227000018_guild_election_winner.sql"),
        include_str!("../../../../migrations/20261229000014_guild_roles.sql"),
        include_str!("../../../../migrations/20261229000015_guild_crests.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    sqlx::raw_sql(
        "INSERT INTO local_guild(id,server_id,name) VALUES (1,1,'One'),(2,1,'Two'),(3,1,'Three');
         INSERT INTO local_guild_member VALUES (1,1,3,31),(2,1,1,0),(3,1,2,16),(10,2,3,31),(20,3,3,31);",
    )
    .execute(&mut *tx)
    .await?;

    let notice = Change::Notice(Notice { title: "Hi".into(), text: "가".into() });
    assert_eq!(apply(&mut tx, 2, 1, &notice).await?, Err(DENIED));
    assert_eq!(apply(&mut tx, 3, 2, &notice).await?, Err(DENIED), "not their guild");
    assert_eq!(apply(&mut tx, 3, 1, &notice).await?, Ok(Saved::sync(vec![1])));
    // Guildless, stale and zero awards must not enter either balance.
    assert_eq!(apply(&mut tx, 9, 1, &Change::Hunt(5)).await?, Err(DENIED));
    assert_eq!(apply(&mut tx, 2, 2, &Change::Hunt(5)).await?, Err(DENIED));
    assert_eq!(apply(&mut tx, 2, 1, &Change::Hunt(0)).await?, Err(NOT_DONE));
    sqlx::query("SAVEPOINT hunting").execute(&mut *tx).await?;
    for earned in [1, 7] {
        assert_eq!(apply(&mut tx, 2, 1, &Change::Hunt(earned)).await?, Ok(Saved::sync(vec![1])));
    }
    let totals = "SELECT g.points, m.contribution, c.sp FROM local_guild g JOIN local_guild_member m
                  ON g.id=m.guild_id JOIN characters c ON c.id=m.character_id WHERE c.id=2";
    assert_eq!(sqlx::query_as::<_, (i32,i32,i32)>(totals).fetch_one(&mut *tx).await?, (8, 8, 6000));
    sqlx::query("UPDATE local_guild SET points = 999999999 WHERE id=1").execute(&mut *tx).await?;
    assert_eq!(apply(&mut tx, 2, 1, &Change::Hunt(7)).await?, Ok(Saved::sync(vec![1])));
    assert_eq!(sqlx::query_as::<_, (i32,i32,i32)>(totals).fetch_one(&mut *tx).await?, (MAX_POINTS, 9, 6000));
    sqlx::query("ROLLBACK TO hunting").execute(&mut *tx).await?;
    let give = Change::Contribute { amount: 5_500, left: 500 };
    assert_eq!(apply(&mut tx, 2, 1, &give).await?, Ok(Saved::sync(vec![1])));

    // Level 1 to 2 costs 5,400 points and 3,000,000 gold.
    assert_eq!(try_raise(&mut tx, 3, 3, 1, 5_000_000).await?, Raised::Refused(DENIED));
    assert_eq!(try_raise(&mut tx, 1, 1, 1, 2_999_999).await?, Raised::Refused(FEW_GOLD));
    assert_eq!(try_raise(&mut tx, 1, 1, 1, 4_999_999).await?, Raised::Reload);
    assert_eq!(try_raise(&mut tx, 1, 1, 1, 5_000_000).await?, Raised::Saved { cost: 3_000_000 });
    assert_eq!(try_raise(&mut tx, 1, 1, 1, 2_000_000).await?, Raised::Refused(FEW_POINTS));
    // Only the raise is in the list, and only members can read it.
    let spent = history::read(&mut tx, 1, 2).await?;
    assert_eq!(spent.len(), 1);
    assert_eq!((spent[0].name.as_str(), spent[0].points, spent[0].kind), ("Player1", 5_400, SPENT_ON_LEVEL));
    assert!(spent[0].time > 1_700_000_000);
    assert!(history::read(&mut tx, 1, 10).await?.is_empty());
    let bill = |points| Bill { guild: 1, points };
    assert!(!spend(&mut tx, bill(60), 1).await?, "guild store needs level 3");
    sqlx::query("UPDATE local_guild SET level = 3 WHERE id = 1").execute(&mut *tx).await?;
    assert!(!spend(&mut tx, bill(100), 2).await?, "not the master");
    assert!(!spend(&mut tx, bill(101), 1).await?, "too few points");
    assert!(spend(&mut tx, bill(60), 1).await?);
    assert_eq!(history::read(&mut tx, 1, 2).await?[0].kind, SPENT_ON_ITEM);
    sqlx::query("UPDATE local_guild SET level = 2, points = 100 WHERE id = 1").execute(&mut *tx).await?;
    let sheets = sheet::load(&mut tx, &[1]).await?;
    assert_eq!((sheets[&1].level, sheets[&1].points, sheets[&1].notice.text.as_str()), (2, 100, "가"));
    let stored: (i32, i32, i64) = sqlx::query_as(
        "SELECT a.sp, m.contribution, b.gold FROM characters a, characters b, local_guild_member m
         WHERE a.id=2 AND b.id=1 AND m.character_id=2",
    )
    .fetch_one(&mut *tx)
    .await?;
    assert_eq!(stored, (500, 5_500, 2_000_000));

    let title = |member, title: &str| Change::Title { member, title: title.into() };
    assert_eq!(apply(&mut tx, 1, 1, &title(2, "Ace")).await?, Err(DENIED), "guild level 4");
    sqlx::query("UPDATE local_guild SET level=4").execute(&mut *tx).await?;
    assert_eq!(apply(&mut tx, 1, 1, &title(10, "Ace")).await?, Err(NO_MEMBER));
    assert_eq!(apply(&mut tx, 1, 1, &title(2, "Ace")).await?, Ok(Saved::sync(vec![1])));

    let role = |member, role| Change::Role { member, role };
    assert_eq!(apply(&mut tx, 2, 1, &role(3, 1)).await?, Err(DENIED));
    assert_eq!(apply(&mut tx, 1, 1, &role(1, 1)).await?, Err(ROLE_OF_MASTER));
    assert_eq!(apply(&mut tx, 1, 1, &role(10, 1)).await?, Err(NO_MEMBER));
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 0)).await?, Err(NO_ROLE));
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 3)).await?, Err(NOT_DONE));
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 4)).await?, Err(NO_FORTRESS));
    let own = "INSERT INTO local_fortress(server_id,fortress_id,guild_id) VALUES (1,1,2),(1,3,NULL)";
    sqlx::query(own).execute(&mut *tx).await?;
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 4)).await?, Err(NO_FORTRESS), "another guild owns it");
    sqlx::query("UPDATE local_fortress SET guild_id=1 WHERE fortress_id=3").execute(&mut *tx).await?;
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 4)).await?, Ok(Saved::sync(vec![1])));
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 0)).await?, Ok(Saved::sync(vec![1])));
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 1)).await?, Ok(Saved::sync(vec![1])));
    assert_eq!(apply(&mut tx, 1, 1, &role(2, 2)).await?, Err(HAS_ROLE));
    assert_eq!(apply(&mut tx, 1, 1, &role(3, 1)).await?, Err(ROLE_TAKEN));
    assert_eq!(apply(&mut tx, 1, 1, &role(3, 2)).await?, Ok(Saved::sync(vec![1])));
    assert_eq!(apply(&mut tx, 1, 1, &role(3, 0)).await?, Ok(Saved::sync(vec![1])));

    // One guild asks two others. Only the first one can expel.
    let ally = |master, guild| Change::Ally { master, guild };
    assert_eq!(apply(&mut tx, 3, 1, &ally(10, 2)).await?, Err(DENIED));
    assert_eq!(apply(&mut tx, 1, 1, &ally(2, 1)).await?, Err(OWN_GUILD));
    assert_eq!(apply(&mut tx, 1, 1, &ally(10, 2)).await?, Ok(Saved::sync(vec![1, 2])));
    assert_eq!(apply(&mut tx, 1, 1, &ally(10, 2)).await?, Err(ALLIED_ALREADY));
    assert_eq!(apply(&mut tx, 10, 2, &ally(20, 3)).await?, Err(DENIED));
    assert_eq!(apply(&mut tx, 20, 3, &ally(10, 2)).await?, Err(TARGET_ALLIED));
    assert_eq!(apply(&mut tx, 1, 1, &ally(20, 3)).await?, Ok(Saved::sync(vec![1, 2, 3])));
    assert_eq!(apply(&mut tx, 10, 2, &Change::ExpelAlly { guild: 3 }).await?, Err(DENIED));
    let mut allies = sheet::with_allies(&mut tx, vec![2]).await?;
    allies.sort_unstable();
    assert_eq!(allies, [1, 2, 3]);
    let sheets = sheet::load(&mut tx, &[2]).await?;
    let info = sheets[&2].alliance.as_ref().unwrap();
    assert_eq!((info.leader, info.guilds.len(), info.guilds[0].master.as_str()), (1, 3, "Player1"));
    let departed = |change| Ok(Saved { guilds: vec![1, 2, 3], departure: Some((info.id, change)) });
    sqlx::query("SAVEPOINT departures").execute(&mut *tx).await?;
    assert_eq!(apply(&mut tx, 20, 3, &Change::LeaveAlliance).await?, departed(AllianceDeparture::Left { guild: 3 }));
    sqlx::query("ROLLBACK TO departures").execute(&mut *tx).await?;
    assert_eq!(apply(&mut tx, 1, 1, &Change::LeaveAlliance).await?, departed(AllianceDeparture::Breakup));
    sqlx::query("ROLLBACK TO departures").execute(&mut *tx).await?;
    assert_eq!(
        apply(&mut tx, 1, 1, &Change::ExpelAlly { guild: 3 }).await?,
        departed(AllianceDeparture::Expelled { guild: 3 })
    );

    let ask = |op, argument: &str| GuildRequest { op, guild: 1, argument: argument.into() };
    assert_eq!(refusal(&mut tx, 1, &ask(DISBAND, ""), true).await?, Some(ALLIED));
    assert_eq!(
        apply(&mut tx, 10, 2, &Change::LeaveAlliance).await?,
        Ok(Saved { guilds: vec![1, 2], departure: Some((info.id, AllianceDeparture::Breakup)) })
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM local_alliance").fetch_one(&mut *tx).await?;
    assert_eq!(left, 0);
    assert_eq!(refusal(&mut tx, 1, &ask(DISBAND, ""), true).await?, None);

    // An open storage keeps its user in the guild. A filled one keeps the guild.
    sqlx::raw_sql(
        "INSERT INTO local_guild_storage(guild_id,gold,holder,held_until) VALUES (1,5,3,now()+interval '1 minute')",
    )
    .execute(&mut *tx)
    .await?;
    assert_eq!(refusal(&mut tx, 3, &ask(LEAVE, ""), false).await?, Some(STORAGE_IN_USE));
    assert_eq!(refusal(&mut tx, 2, &ask(LEAVE, ""), false).await?, None);
    assert_eq!(refusal(&mut tx, 1, &ask(PERMISSIONS, "2:1,3:0"), false).await?, Some(STORAGE_IN_USE));
    sqlx::query("UPDATE local_guild_storage SET held_until=now()").execute(&mut *tx).await?;
    assert_eq!(refusal(&mut tx, 3, &ask(LEAVE, ""), false).await?, None);
    assert_eq!(refusal(&mut tx, 1, &ask(DISBAND, ""), false).await?, Some(STORAGE_FILLED));

    // A vote needs a member and a master who was away for 45 days.
    assert_eq!(election::open(&mut tx, 1, 10, &[10]).await?, Err(DENIED));
    assert_eq!(election::open(&mut tx, 1, 2, &[2]).await?, Err(NO_ELECTION), "nothing known about the master");
    let away = |id: i32, days: i32| {
        sqlx::query("UPDATE characters SET last_logout = now() - make_interval(days => $2) WHERE id = $1").bind(id).bind(days)
    };
    away(1, 44).execute(&mut *tx).await?;
    assert_eq!(election::open(&mut tx, 1, 2, &[2]).await?, Err(NO_ELECTION));
    away(1, 45).execute(&mut *tx).await?;
    assert_eq!(election::open(&mut tx, 1, 2, &[1, 2]).await?, Err(NO_ELECTION), "the master is here");
    away(2, 60).execute(&mut *tx).await?;
    for (days, seats, voters) in [(2, vec![3, 2], vec![3, 2]), (3, vec![3, 2], vec![2]), (15, vec![2], vec![2])] {
        away(3, days).execute(&mut *tx).await?;
        let roll = election::Roll { people: vec![1, 3, 2], seats, voters, master: Some(1) };
        assert_eq!(election::open(&mut tx, 1, 2, &[2]).await?, Ok(roll), "{days}");
    }
    use election::{crown, decided, Crowned};
    assert_eq!(crown(&mut tx, 1, 10).await?, Crowned::Refused, "no member");
    assert_eq!(crown(&mut tx, 1, 1).await?, Crowned::Done, "stays master");
    // The old master holds the storage open. The result is kept for a restart.
    sqlx::query("UPDATE local_guild_storage SET holder=1,held_until=now()+interval '1 minute'").execute(&mut *tx).await?;
    assert_eq!(crown(&mut tx, 1, 2).await?, Crowned::Waiting);
    let votes = decided(&mut tx).await?;
    assert_eq!((votes.len(), votes[0].0, votes[0].1, votes[0].2.len()), (1, 1, 2, 3));
    assert_eq!(refusal(&mut tx, 1, &ask(silkroad_protocol::local_guild::TRANSFER, "3"), true).await?, Some(super::guard::ELECTION));
    // Asking for the deletion of the character does not help either.
    sqlx::query("UPDATE characters SET deletion_end=now()+interval '7 days' WHERE id=1").execute(&mut *tx).await?;
    sqlx::query("UPDATE local_guild_storage SET held_until=now()").execute(&mut *tx).await?;
    assert_eq!(crown(&mut tx, 1, 2).await?, Crowned::Done);
    assert_eq!(crown(&mut tx, 1, 2).await?, Crowned::Done, "safe to repeat");
    assert!(decided(&mut tx).await?.is_empty());
    sqlx::query("UPDATE characters SET deletion_end=NULL WHERE id=1").execute(&mut *tx).await?;
    let master: i32 =
        sqlx::query_scalar("SELECT character_id FROM local_guild_member WHERE guild_id = 1 AND grade = 3")
            .fetch_one(&mut *tx)
            .await?;
    assert_eq!(master, 2);
    let role: i16 = sqlx::query_scalar("SELECT role FROM local_guild_member WHERE character_id = 2")
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(role, 0, "a master has no role");
    // Two wars of this guild, and one for another guild before.
    sqlx::raw_sql(
        "CREATE TEMP TABLE local_guild_war_member (character_id integer, guild_id integer, war_id integer,
           points integer, kills integer, deaths integer);
         INSERT INTO local_guild_war_member VALUES (2, 1, 5, 400, 2, 1), (2, 1, 6, 200, 1, 0), (2, 8, 4, 900, 9, 9);",
    )
    .execute(&mut *tx)
    .await?;
    // The client needs one from the roster, and only for the present master.
    let states = crate::chat::guild::load(&mut tx, vec![1], true).await?;
    let (_, roster, sheet) = &states[&1];
    let shown: Vec<_> = roster.iter().filter(|row| row.siege != 0).map(|row| (row.id, row.siege)).collect();
    assert_eq!((shown, sheet.people[&2].role, sheet.people[&1].role), (vec![(2, 1)], 1, 0));
    let mut war: Vec<_> =
        roster.iter().map(|row| (row.id, row.war_contribution, row.war_kills, row.war_deaths)).collect();
    war.sort_unstable();
    assert_eq!(war, [(1, 0, 0, 0), (2, 600, 3, 1), (3, 0, 0, 0)]);

    // Level 1 holds 15 members.
    sqlx::raw_sql(
        "UPDATE local_guild SET level=1; INSERT INTO local_guild_member SELECT n,1,1,0 FROM generate_series(21,32) n;",
    )
    .execute(&mut *tx)
    .await?;
    assert_eq!(refusal(&mut tx, 33, &ask(ACCEPT, ""), true).await?, Some("Guild is full"));
    assert_eq!(refusal(&mut tx, 33, &ask(ACCEPT, ""), false).await?, None);
    tx.rollback().await
}

#[test]
fn a_name_follows_the_guild_of_a_visible_character() {
    use crate::comp::visibility::Visibility;
    use crate::comp::EntityReference;
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, one_peer) = master(&mut app, 1, 9, 0.0);
    let (two, two_peer) = join(&mut app, 2, "P2");
    let (three, three_peer) = join(&mut app, 3, "P3");
    let seen = EntityReference(one, GameEntity { unique_id: 1, ref_id: 1907 });
    app.world_mut().entity_mut(one).insert(Visibility::with_radius(500.0));
    for (entity, new) in [(two, false), (three, true)] {
        let mut view = Visibility::with_radius(500.0);
        view.entities_in_radius.insert(seen);
        if new {
            view.added_entities.push(seen);
        }
        app.world_mut().entity_mut(entity).insert(view);
    }
    app.update();
    let plate = |title: &str| GuildPlate::new(1, 9, "Dawn".into(), title.into(), 0);
    assert_eq!(received::<GuildPlate>(&two_peer), [plate("")]);
    // The spawn message of this client is still to come and has the name.
    assert!(three_peer.sent().is_none());
    let information = app.world().resource::<Plates>().shown[&one].information();
    assert_eq!((information.id, information.name.as_str()), (9, ""));
    app.update();
    assert!(two_peer.sent().is_none(), "nothing changed");

    let person = sheet::Person { name: "P1".into(), contribution: 0, title: "Ace".into(), role: 0 };
    let sheet = sheet::Sheet { guild: 9, people: [(1, person)].into(), ..default() };
    app.world_mut().resource_mut::<Queue>().remember_sheet(one, sheet);
    app.update();
    assert_eq!(received::<GuildPlate>(&two_peer), [plate("Ace")]);
    // A renamed guild shows its new name without a new spawn message.
    app.world_mut().resource_mut::<Directory>().0.insert(one, (9, "Dusk".into()));
    app.update();
    assert_eq!(received::<GuildPlate>(&two_peer), [GuildPlate::new(1, 9, "Dusk".into(), "Ace".into(), 0)]);
    // A job outfit hides the guild from everybody.
    crate::game::jobs::dress_for_test(app.world_mut(), one, 2);
    app.world_mut().resource_mut::<Directory>().0.insert(one, (9, "Dawn".into()));
    app.update();
    assert!(two_peer.sent().is_none());
    app.world_mut().entity_mut(one).remove::<crate::game::jobs::Career>();
    app.world_mut().resource_mut::<Directory>().0.remove(&one);
    app.update();
    assert_eq!(received::<GuildPlateGone>(&two_peer), [GuildPlateGone { uid: 1 }]);
    // Nothing else takes the name from above the own character.
    let own: Vec<_> = std::iter::from_fn(|| one_peer.sent()).map(|packet| packet.opcode()).collect();
    assert_eq!(own.iter().filter(|&&opcode| matches!(opcode, 0x30ff | 0x3100)).collect::<Vec<_>>(), [&0x3100]);
}

/// The roster handler of the client (00DC7CB0) only writes a title or a role
/// over the own head when there is one, so nothing else takes them away.
#[test]
fn the_own_plate_loses_a_title_or_role_that_ended() {
    use crate::comp::visibility::Visibility;
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, one_peer) = master(&mut app, 1, 9, 0.0);
    let (two, two_peer) = join(&mut app, 2, "P2");
    for entity in [one, two] {
        app.world_mut().entity_mut(entity).insert(Visibility::with_radius(500.0));
    }
    let mut become_ = |title: &str, role| {
        let person = sheet::Person { name: "P1".into(), contribution: 0, title: title.into(), role };
        let sheet = sheet::Sheet { guild: 9, people: [(1, person)].into(), ..default() };
        app.world_mut().resource_mut::<Queue>().remember_sheet(one, sheet);
        app.update();
        received::<GuildPlate>(&one_peer)
    };
    let plate = |title: &str, role| GuildPlate::new(1, 9, "Dawn".into(), title.into(), 0).with_role(role);
    assert!(become_("Officer", 2).is_empty(), "the roster shows these");
    assert_eq!(become_("Officer", 0), [plate("Officer", 0)]);
    assert_eq!(become_("", 0), [plate("", 0)], "the new master has no title");
    assert!(become_("", 0).is_empty(), "once");
    assert!(become_("Ace", 0).is_empty());
    assert!(become_("King", 0).is_empty());
    assert!(two_peer.sent().is_none(), "nobody is in view");
}

#[test]
fn local_guild_subscriber_gets_own_plate_on_subscribe_and_change_only() {
    use crate::comp::visibility::Visibility;
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, peer) = master(&mut app, 1, 9, 0.0);
    app.world_mut().entity_mut(one).insert(Visibility::with_radius(500.0));
    let person = sheet::Person { name: "P1".into(), contribution: 0, title: "Ace".into(), role: 2 };
    let sheet = sheet::Sheet { guild: 9, people: [(1, person)].into(), ..default() };
    app.world_mut().resource_mut::<Queue>().remember_sheet(one, sheet);
    app.update();
    assert!(received::<GuildPlate>(&peer).is_empty());
    app.world_mut().resource_mut::<Queue>().subscribe_local(one);
    app.update();
    assert_eq!(received::<GuildPlate>(&peer), [GuildPlate::new(1, 9, "Dawn".into(), "Ace".into(), 0).with_role(2)]);
    app.update();
    assert!(received::<GuildPlate>(&peer).is_empty());
    app.world_mut().resource_mut::<Directory>().0.remove(&one);
    app.update();
    assert_eq!(received::<GuildPlateGone>(&peer), [GuildPlateGone { uid: 1 }]);
}

#[test]
fn the_history_needs_a_member_at_the_manager() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    let error = |peer: &DetachedPeer| match &received::<HistoryReply>(peer)[..] {
        [HistoryReply::Failure { error }] => *error,
        other => panic!("{other:?}"),
    };
    ask(&mut app, player, HistoryRequest { npc: MANAGER + 1 });
    assert_eq!(error(&peer), TOO_FAR);
    ask(&mut app, player, HistoryRequest { npc: MANAGER });
    ask(&mut app, player, HistoryRequest { npc: MANAGER });
    assert_eq!(error(&peer), BUSY, "one at a time");
    // The database cannot be reached.
    let started = Instant::now();
    let reply = loop {
        app.update();
        if let Some(reply) = received::<HistoryReply>(&peer).pop() {
            break reply;
        }
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(reply, HistoryReply::Failure { error: NOT_DONE });
    app.world_mut().resource_mut::<Directory>().0.clear();
    ask(&mut app, player, HistoryRequest { npc: MANAGER });
    assert_eq!(error(&peer), DENIED);
}

#[test]
fn guild_points_need_a_guild_and_a_price_that_fits() {
    let charge = |guild, points, amount| history::charge(guild, points, amount).map_err(drop);
    assert_eq!(charge(Some(9), 1_000, 2), Ok(Some(Bill { guild: 9, points: 2_000 })));
    assert_eq!(charge(None, 0, 1), Ok(None), "ordinary goods");
    assert_eq!(charge(None, 1_000, 1), Err(()), "no guild, or the switch is off");
    assert_eq!(charge(Some(9), 1_000_000, 60_000), Err(()));
}

#[test]
fn a_role_reaches_the_master_once() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    let person = |name: &str| sheet::Person { name: name.into(), contribution: 0, title: String::new(), role: 0 };
    let sheet = sheet::Sheet { guild: 9, people: [(1, person("P1")), (2, person("P2"))].into(), ..default() };
    app.world_mut().resource_mut::<Queue>().remember_sheet(player, sheet);
    app.world_mut().resource_mut::<GameConfig>().systems.guild_roles = false;
    ask(&mut app, player, RoleRequest { member: 2, role: 2 });
    assert!(peer.sent().is_none() && idle(&app));
    app.world_mut().resource_mut::<GameConfig>().systems.guild_roles = true;
    ask(&mut app, player, RoleRequest { member: u32::MAX, role: 2 });
    assert_eq!(received::<RoleReply>(&peer), [RoleReply::Failure { error: NO_MEMBER }]);
    ask(&mut app, player, RoleRequest { member: 2, role: 2 });
    answer(&mut app, Some(Settled::Refused(ROLE_TAKEN)));
    assert_eq!(received::<RoleReply>(&peer), [RoleReply::Failure { error: ROLE_TAKEN }]);
    ask(&mut app, player, RoleRequest { member: 2, role: 2 });
    answer(&mut app, Some(Settled::Saved(Saved::sync(vec![9]))));
    assert_eq!(received::<RoleReply>(&peer), [RoleReply::Success { guild: 9, member: 2, role: 2 }]);
    // The next read finds no difference for this client, but does for the others.
    assert_eq!(app.world().resource::<Queue>().sheet(player).unwrap().people[&2].role, 2);
}

#[test]
fn an_alliance_with_an_enemy_is_refused() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, one_peer) = master(&mut app, 1, 9, 0.0);
    let (two, two_peer) = master(&mut app, 2, 10, 5.0);
    ask(&mut app, one, AllianceInvite { target: 2 });
    assert_eq!(received::<PartyInvitation>(&two_peer).len(), 1);
    // The war began while the prompt was open.
    app.world_mut().resource_mut::<Queue>().hostile.insert((10, 9));
    reply(&mut app, two, 1);
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), NOT_DONE);
    ask(&mut app, one, AllianceInvite { target: 2 });
    assert_eq!(error(&received::<AllianceInviteReply>(&one_peer)[0].result), HOSTILE);
}
