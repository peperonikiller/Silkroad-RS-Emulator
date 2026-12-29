use super::super::fixture::received;
use super::super::guild_extras::sheet::Sheet;
use super::super::guild_extras::tests::{app as base, ask, master, MANAGER};
use super::store::Figures;
use super::*;
use crate::comp::EntityReference;
use silkroad_protocol::guild_extras::{AllianceGuild, AllianceInfo};
use silkroad_protocol::local_guild::{GuildState, Member};
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

const FREE: WarTerms = WarTerms { kind: 0, period: UNLIMITED, victory: 1, gold: 0 };

fn app(runtime: &Arc<Runtime>, on: bool) -> App {
    let mut app = base(runtime, true);
    app.world_mut().resource_mut::<GameConfig>().systems.guild_wars = on;
    install(&mut app);
    // As if the stored wars had been read.
    app.world_mut().resource_mut::<Wars>().loaded = true;
    app
}

/// A master whose client has the roster of the guild.
fn leader(app: &mut App, id: u32, guild: u32, name: &str) -> (Entity, DetachedPeer) {
    let (entity, peer) = master(app, id, guild, 0.0);
    app.world_mut().entity_mut(entity).insert(Leveled::new(20, 20));
    app.world_mut().resource_mut::<Directory>().0.insert(entity, (guild, name.into()));
    let member = Member { id, rights: 31, name: format!("P{id}"), grade: 3, level: 20 };
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.remember(entity, GuildState { guild, grade: 3, members: vec![member], ..default() });
    queue.remember_sheet(entity, Sheet { guild, ..default() });
    queue.rosters.push(entity);
    app.update();
    (entity, peer)
}

type Two = [(Entity, DetachedPeer); 2];

fn two(app: &mut App) -> Two {
    [leader(app, 1, 9, "Dawn"), leader(app, 2, 10, "Dusk")]
}

fn advance(app: &mut App, seconds: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
    app.update();
}

fn answer(app: &mut App, player: Entity, accept: bool) {
    let input = if accept { InvitationAnswer::Accept { answer: 1 } } else { InvitationAnswer::Accept { answer: 0 } };
    app.world_mut().write_message(Reply { player, owner: Owner::Guild, input });
    app.update();
}

fn declare_on(app: &mut App, player: Entity, guild: &str, terms: WarTerms) {
    ask(app, player, WarRequest { guild: guild.into(), terms });
}

fn reply(peer: &DetachedPeer) -> u16 {
    match received::<WarReply>(peer).pop().expect("no answer").result {
        GuildAck::Success => 0,
        GuildAck::Failure { error } => error,
    }
}

fn changes(peer: &DetachedPeer) -> Vec<GuildChange> {
    received(peer)
}

/// Replaces the answer of the database to an agreement.
fn begun(app: &mut App, begun: Begun) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<Wars>().beginning[0].3 = rx;
    tx.send(begun).unwrap();
    app.update();
}

fn at_war(app: &mut App, players: &Two, terms: WarTerms) {
    declare_on(app, players[0].0, "Dusk", terms);
    answer(app, players[1].0, true);
    begun(app, Begun::Stored(5));
}

fn opposed(app: &App, players: &Two) -> bool {
    let contests = |i: usize| app.world().get::<Contests>(players[i].0).unwrap();
    contests(0).opposes(contests(1))
}

fn kill(app: &mut App, killer: Entity, died: Entity) {
    let reference = |app: &App, entity| EntityReference(entity, *app.world().get::<GameEntity>(entity).unwrap());
    let death = EntityDeath { died: reference(app, died), killer: Some(reference(app, killer)) };
    app.world_mut().write_message(death);
    app.update();
}

#[test]
fn while_the_switch_is_off_nothing_is_answered() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, false);
    let players = two(&mut app);
    declare_on(&mut app, players[0].0, "Dusk", FREE);
    ask(&mut app, players[0].0, WarEndRequest { war: 1 });
    ask(&mut app, players[0].0, WarRewardRequest { npc: MANAGER });
    ask(&mut app, players[0].0, WarRewardQuestion { npc: MANAGER });
    assert!(players.iter().all(|(_, peer)| peer.sent().is_none()));
    assert!(app.world().resource::<Directory>().4.is_empty());
}

#[test]
fn both_masters_agree_and_only_then_the_guilds_fight() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    let [(asker, asker_peer), (other, other_peer)] = &players;
    declare_on(&mut app, *asker, "dusk", FREE);
    assert_eq!(reply(asker_peer), 0);
    let prompts = received::<PartyInvitation>(other_peer);
    assert!(matches!(&prompts[..], [PartyInvitation::War { uid: 1, guild, terms: FREE }] if guild == "Dawn"));
    assert!(!opposed(&app, &players));
    answer(&mut app, *other, true);
    assert!(!opposed(&app, &players), "not before it is stored");
    assert!(app.world().resource::<Queue>().at_war(10, 9), "no alliance and no disbanding meanwhile");
    begun(&mut app, Begun::Stored(5));
    assert!(opposed(&app, &players));
    for ((_, peer), enemy) in players.iter().zip(["Dusk", "Dawn"]) {
        let started = changes(peer);
        let [GuildChange::WarStarted { entry }] = &started[..] else { panic!("{started:?}") };
        assert_eq!((entry.enemy.as_str(), entry.war.id, entry.war.guilds), (enemy, 5, [9, 10]));
        assert_eq!((entry.war.remaining_secs, entry.war.gold, entry.war.points), (LONGEST, 0, [0; 2]));
    }
    // Neither side can ask again.
    declare_on(&mut app, *other, "Dawn", FREE);
    assert_eq!(reply(other_peer), HOSTILE);
}

#[test]
fn a_refusal_or_no_answer_reaches_the_asking_master() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    let refusal = |peer| match changes(peer).pop() {
        Some(GuildChange::WarRefused { answer }) => answer,
        other => panic!("{other:?}"),
    };
    declare_on(&mut app, players[0].0, "Dusk", FREE);
    answer(&mut app, players[1].0, false);
    assert_eq!(refusal(&players[0].1), WarRefusal::Refused { guild: "Dusk".into() });
    declare_on(&mut app, players[0].0, "Dusk", FREE);
    advance(&mut app, 31);
    assert_eq!(refusal(&players[0].1), WarRefusal::NoAnswer { guild: "Dusk".into() });
    // A late yes has no question any more.
    answer(&mut app, players[1].0, true);
    let wars = app.world().resource::<Wars>();
    assert!(wars.beginning.is_empty() && wars.open.is_empty());
}

/// An old dialog must not agree to a war, whichever system asked.
#[test]
fn an_unanswered_question_keeps_war_questions_away() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    let ((asker, peer), other) = (&players[0], players[1].0);
    let declared = |app: &mut App| {
        declare_on(app, *asker, "Dusk", FREE);
        reply(peer)
    };
    // A war question that expired. The refusal costs no attempt.
    assert_eq!(declared(&mut app), 0);
    advance(&mut app, PROMPT_TIMEOUT.as_secs());
    assert_eq!(declared(&mut app), BUSY, "just expired");
    advance(&mut app, stale::QUIET.as_secs() - 1);
    assert_eq!(declared(&mut app), BUSY);
    advance(&mut app, 1);
    assert_eq!(declared(&mut app), 0);
    // An answer closes the dialog, so the next question can follow at once.
    answer(&mut app, other, false);
    assert_eq!(declared(&mut app), 0);
    answer(&mut app, other, false);
    advance(&mut app, 60);
    // The question of another system, which disappears without an answer.
    app.world_mut().resource_mut::<crate::game::party::Parties>().ask_for_test(other, true);
    assert_eq!(declared(&mut app), BUSY, "still open");
    app.world_mut().resource_mut::<crate::game::party::Parties>().ask_for_test(other, false);
    assert_eq!(declared(&mut app), BUSY, "just gone");
    advance(&mut app, stale::QUIET.as_secs());
    assert_eq!(declared(&mut app), 0);
}

#[test]
fn bad_declarations_are_refused() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    let (asker, peer) = (players[0].0, &players[0].1);
    let refused = |app: &mut App, guild: &str, terms: WarTerms| {
        declare_on(app, asker, guild, terms);
        reply(peer)
    };
    assert_eq!(refused(&mut app, "Nobody", FREE), NO_GUILD);
    assert_eq!(refused(&mut app, "Dawn", FREE), NO_GUILD);
    for terms in [
        WarTerms { gold: 1, ..FREE },
        WarTerms { gold: u32::MAX, ..FREE },
        WarTerms { victory: 8, ..FREE },
        WarTerms { period: 0, ..FREE },
        WarTerms { period: 1, ..FREE },
        WarTerms { kind: 1, ..FREE },
    ] {
        assert_eq!(refused(&mut app, "Dusk", terms), NOT_DONE);
    }
    let ally = |id| AllianceGuild { id, name: "x".into(), level: 2, master: "x".into(), model: 1907, members: 1 };
    let alliance = AllianceInfo { id: 1, emblem: 0, leader: 9, guilds: vec![ally(9), ally(10)] };
    let sheet = |alliance| Sheet { guild: 9, alliance, ..default() };
    app.world_mut().resource_mut::<Queue>().remember_sheet(asker, sheet(Some(alliance)));
    assert_eq!(refused(&mut app, "Dusk", FREE), ALLY);
    app.world_mut().resource_mut::<Queue>().remember_sheet(asker, sheet(None));
    // The other master is not here, but a member is.
    app.world_mut().resource_mut::<Queue>().remember(players[1].0, GuildState { guild: 10, grade: 1, ..default() });
    assert_eq!(refused(&mut app, "Dusk", FREE), MASTER_AWAY);
    app.world_mut().resource_mut::<Queue>().remember(asker, GuildState { guild: 9, grade: 2, ..default() });
    assert_eq!(refused(&mut app, "Dusk", FREE), DENIED);
    assert!(received::<PartyInvitation>(&players[1].1).is_empty());
}

#[test]
fn a_master_who_lost_the_rank_cannot_agree() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    declare_on(&mut app, players[0].0, "Dusk", FREE);
    reply(&players[0].1);
    app.world_mut().resource_mut::<Queue>().remember(players[0].0, GuildState { guild: 9, grade: 1, ..default() });
    answer(&mut app, players[1].0, true);
    assert_eq!(reply(&players[0].1), NOT_DONE);
    assert!(app.world().resource::<Wars>().beginning.is_empty());
}

#[test]
fn kills_score_and_the_points_end_the_war() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    players.iter().for_each(|(_, peer)| drop(changes(peer)));
    kill(&mut app, players[0].0, players[1].0);
    let kill_of = |scorer, member, name: &str| {
        vec![GuildChange::WarKill { scorer, war: 5, points: 200, member, name: name.into() }]
    };
    let text = |changes: Vec<GuildChange>| format!("{changes:?}");
    assert_eq!(text(changes(&players[0].1)), text(kill_of(WarScorer::Own, 1, "P2")));
    assert_eq!(text(changes(&players[1].1)), text(kill_of(WarScorer::Enemy, 2, "P1")));
    app.world_mut().resource_mut::<Wars>().open[0].points[1] = 4_900;
    kill(&mut app, players[1].0, players[0].0);
    for (_, peer) in &players {
        assert!(matches!(changes(peer)[..], [GuildChange::WarKill { .. }, GuildChange::WarOver { war: 5, winner: 10 }]));
    }
    assert!(!opposed(&app, &players));
    kill(&mut app, players[1].0, players[0].0);
    assert!(changes(&players[1].1).is_empty(), "the war is over");
}

#[test]
fn who_falls_for_a_fortress_scores_nothing() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    players.iter().for_each(|(_, peer)| drop(changes(peer)));
    for (side, (player, _)) in players.iter().enumerate() {
        let side = Side { kind: ContestKind::Fortress, id: 6, side: side as u64 };
        app.world_mut().get_mut::<Contests>(*player).unwrap().join(side);
    }
    kill(&mut app, players[0].0, players[1].0);
    assert!(changes(&players[0].1).is_empty() && app.world().resource::<Wars>().open[0].points == [0, 0]);
    app.world_mut().get_mut::<Contests>(players[1].0).unwrap().leave_all(ContestKind::Fortress);
    kill(&mut app, players[0].0, players[1].0);
    assert_eq!(changes(&players[0].1).len(), 1);
}

#[test]
fn giving_up_ends_the_war_after_a_minute() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    players.iter().for_each(|(_, peer)| drop(changes(peer)));
    let ended = |peer| matches!(received::<WarEndReply>(peer)[..], [WarEndReply { result: GuildAck::Success }]);
    ask(&mut app, players[0].0, WarEndRequest { war: 6 });
    assert!(!ended(&players[0].1), "another war");
    ask(&mut app, players[0].0, WarEndRequest { war: 5 });
    assert!(matches!(changes(&players[1].1)[..], [GuildChange::WarClosing { war: 5 }]));
    assert!(opposed(&app, &players));
    // The other master cannot turn it around.
    ask(&mut app, players[1].0, WarEndRequest { war: 5 });
    assert!(!ended(&players[1].1));
    advance(&mut app, 61);
    for (_, peer) in &players {
        assert!(matches!(changes(peer).last(), Some(GuildChange::WarOver { war: 5, winner: 10 })));
    }
    assert!(!opposed(&app, &players));
}

#[test]
fn the_time_ends_the_war_with_the_higher_score() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    // Ten minutes.
    at_war(&mut app, &players, WarTerms { period: 10 << 20, ..FREE });
    let started = changes(&players[0].1);
    assert!(matches!(&started[..], [GuildChange::WarStarted { entry }] if entry.war.remaining_secs == 600));
    kill(&mut app, players[0].0, players[1].0);
    changes(&players[0].1);
    advance(&mut app, 530);
    assert!(changes(&players[0].1).is_empty());
    advance(&mut app, 15);
    assert!(matches!(changes(&players[0].1)[..], [GuildChange::WarClosing { war: 5 }]));
    advance(&mut app, 60);
    assert!(matches!(changes(&players[0].1)[..], [GuildChange::WarOver { war: 5, winner: 9 }]));
}

#[test]
fn a_new_roster_is_followed_by_the_wars_once() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    kill(&mut app, players[0].0, players[1].0);
    while players[0].1.sent().is_some() {}
    app.world_mut().resource_mut::<Queue>().rosters.push(players[0].0);
    // Its score is in the list, so this kill is not told again.
    kill(&mut app, players[0].0, players[1].0);
    app.update();
    let packets: Vec<_> = std::iter::from_fn(|| players[0].1.sent()).collect();
    assert_eq!(packets.iter().map(|packet| packet.opcode()).collect::<Vec<_>>(), [0x3109]);
    let mut lists: Vec<WarList> = packets.into_iter().filter_map(|packet| packet.into_packet().ok()).collect();
    let entry = lists.pop().unwrap().wars.pop().unwrap();
    assert_eq!((entry.enemy.as_str(), entry.war.points), ("Dusk", [400, 0]));
    // Without a roster the client would crash on a war message.
    let (late, late_peer) = master(&mut app, 3, 9, 0.0);
    app.update();
    assert!(late_peer.sent().is_none());
    assert!(app.world().get::<Contests>(late).unwrap().opposes(app.world().get::<Contests>(players[1].0).unwrap()));
}

#[test]
fn whoever_leaves_or_reloads_stops_fighting() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    app.world_mut().get_mut::<Player>(players[1].0).unwrap().character.state = SpawningState::Loading;
    app.update();
    assert!(!opposed(&app, &players));
    app.world_mut().get_mut::<Player>(players[1].0).unwrap().character.state = SpawningState::Finished;
    app.update();
    assert!(opposed(&app, &players));
    app.world_mut().resource_mut::<Directory>().0.remove(&players[1].0);
    app.update();
    assert!(!opposed(&app, &players));
    assert!(app.world().resource::<Queue>().at_war(9, 10), "the war itself goes on");
}

#[test]
fn a_guild_that_is_gone_loses() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    changes(&players[0].1);
    let found = |app: &mut App, asked: Vec<i32>, found: Vec<i32>| {
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.world_mut().resource_mut::<Wars>().inspection = Some((asked, rx));
        tx.send(Ok(found)).unwrap();
        app.update();
    };
    // The question is older than this war.
    found(&mut app, vec![9], vec![9]);
    assert!(changes(&players[0].1).is_empty());
    found(&mut app, vec![9, 10], vec![9]);
    assert!(matches!(changes(&players[0].1)[..], [GuildChange::WarOver { war: 5, winner: 9 }]));
}

#[test]
fn an_unknown_commit_is_looked_up_and_scores_are_kept_for_the_next_attempt() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    declare_on(&mut app, players[0].0, "Dusk", FREE);
    answer(&mut app, players[1].0, true);
    begun(&mut app, Begun::Unknown);
    let mut wars = app.world_mut().resource_mut::<Wars>();
    assert!(!wars.loaded && wars.loading.is_some());
    let stored = |id| Stored {
        id,
        guilds: [9, 10],
        names: ["Dawn".into(), "Dusk".into()],
        victory: 0,
        points: [30, 0],
        left: 500,
        members: [((9, 1), Figures { points: 30, kills: 1, deaths: 2 })].into(),
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    wars.loading = Some(rx);
    tx.send(Ok(vec![stored(7)])).unwrap();
    app.update();
    assert!(app.world().resource::<Wars>().loaded && opposed(&app, &players));
    kill(&mut app, players[0].0, players[1].0);
    app.update();
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let scores = wars.saving.take().unwrap().0;
    // The figures from before the restart go on.
    let members = [
        ((9, 1), Figures { points: 230, kills: 2, deaths: 2 }),
        ((10, 2), Figures { points: 0, kills: 0, deaths: 1 }),
    ];
    assert_eq!(scores, [Score { id: 7, points: [230, 0], over: None, members: members.into() }]);
    let (tx, rx) = tokio::sync::oneshot::channel();
    wars.saving = Some((scores, rx));
    tx.send(Err(sqlx::Error::PoolTimedOut)).unwrap();
    app.update();
    assert!(app.world().resource::<Wars>().open[0].unsaved);
}

#[test]
fn there_is_no_compensation() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    ask(&mut app, players[0].0, WarRewardQuestion { npc: MANAGER });
    assert_eq!(received::<WarRewardAnswer>(&players[0].1), [WarRewardAnswer::Failure { error: NO_WAR_REWARD }]);
    ask(&mut app, players[0].0, WarRewardQuestion { npc: MANAGER + 1 });
    assert_eq!(received::<WarRewardAnswer>(&players[0].1), [WarRewardAnswer::Failure { error: TOO_FAR }]);
    ask(&mut app, players[0].0, WarRewardRequest { npc: MANAGER });
    let replies = received::<WarRewardReply>(&players[0].1);
    assert!(matches!(replies[..], [WarRewardReply { result: GuildAck::Failure { error: NO_WAR_REWARD } }]));
}

#[test]
fn a_guild_has_three_wars_at_most() {
    let mut wars = Wars { loaded: true, ..default() };
    let war = |id: u32, guilds| {
        let names = ["a".to_owned(), "b".to_owned()];
        War::new(Stored { id, guilds, names, victory: 0, points: [0; 2], left: 600, members: default() }, Duration::ZERO)
    };
    wars.open = vec![war(1, [9, 20]), war(2, [21, 9]), war(3, [9, 22])];
    assert_eq!(wars.hindrance([9, 10]), Some(OWN_LIMIT));
    assert_eq!(wars.hindrance([10, 9]), Some(TARGET_LIMIT));
    assert_eq!(wars.hindrance([20, 9]), Some(HOSTILE));
    wars.open[0].end(9);
    assert_eq!(wars.hindrance([9, 10]), None);
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
async fn wars_are_stored_once_and_closed_once() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE characters (id integer PRIMARY KEY, deletion_end timestamptz);
         CREATE TEMP TABLE local_guild (id integer PRIMARY KEY, name varchar(16));
         CREATE TEMP TABLE local_guild_member (character_id integer PRIMARY KEY, guild_id integer, grade smallint);
         CREATE TEMP TABLE local_alliance_guild (guild_id integer PRIMARY KEY, alliance_id integer);
         INSERT INTO characters (id) VALUES (1), (2), (3);
         INSERT INTO local_guild VALUES (9, 'Dawn'), (10, 'Dusk'), (11, 'Noon');
         INSERT INTO local_guild_member VALUES (1, 9, 3), (2, 10, 3), (3, 11, 3);
         INSERT INTO local_alliance_guild VALUES (9, 1), (11, 1);",
    )
    .execute(&mut *tx)
    .await?;
    let sql = include_str!("../../../../migrations/20261229000013_guild_war.sql");
    sqlx::raw_sql(&sql.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&mut *tx).await?;
    let sql = include_str!("../../../../migrations/20261231240000_guild_war_members.sql");
    sqlx::raw_sql(&sql.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&mut *tx).await?;
    let agreement = Agreement { guilds: [9, 10], masters: [1, 2], victory: 1, seconds: 600 };
    let not_master = Agreement { masters: [1, 3], ..agreement };
    assert_eq!(store::try_begin(&mut tx, not_master).await?, Err(DENIED));
    let allied = Agreement { guilds: [9, 11], masters: [1, 3], ..agreement };
    assert_eq!(store::try_begin(&mut tx, allied).await?, Err(ALLY));
    let id = store::try_begin(&mut tx, agreement).await?.unwrap();
    let reversed = Agreement { guilds: [10, 9], masters: [2, 1], ..agreement };
    assert_eq!(store::try_begin(&mut tx, reversed).await?, Err(HOSTILE));
    let open = store::read_open(&mut tx).await?;
    assert_eq!((open.len(), open[0].id, open[0].left), (1, id, 600));
    let did = |points, kills, deaths| Figures { points, kills, deaths };
    // Member 77 was deleted during the war.
    let members: Members = [((9, 1), did(40, 2, 0)), ((10, 2), did(0, 0, 2)), ((10, 77), did(0, 0, 1))].into();
    let score = |points, over, members: &Members| [Score { id, points: [points, 0], over, members: members.clone() }];
    for _ in 0..2 {
        store::write_scores(&mut tx, &score(40, None, &members)).await?;
    }
    let open = store::read_open(&mut tx).await?;
    assert_eq!(open[0].points, [40, 0]);
    assert_eq!(open[0].members, [((9, 1), did(40, 2, 0)), ((10, 2), did(0, 0, 2))].into());
    let last: Members = [((9, 1), did(50, 3, 0))].into();
    store::write_scores(&mut tx, &score(50, Some(0), &last)).await?;
    store::write_scores(&mut tx, &score(60, Some(9), &[((9, 1), did(60, 4, 0))].into())).await?;
    let sum: (i64, i64) = sqlx::query_as("SELECT sum(points), sum(kills) FROM local_guild_war_member WHERE guild_id = 9")
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(sum, (50, 3), "a closed war takes nothing more");
    assert!(store::read_open(&mut tx).await?.is_empty());
    let kept: (i32, Option<i32>) =
        sqlx::query_as("SELECT points_a, winner FROM local_guild_war").fetch_one(&mut *tx).await?;
    assert_eq!(kept, (50, None));
    // A war of an earlier state of this branch without an end. It began 31 days ago.
    sqlx::raw_sql("INSERT INTO local_guild_war (guild_a, guild_b, victory, started_at) VALUES (9, 10, 0, now() - interval '31 days')")
        .execute(&mut *tx)
        .await?;
    let sql = include_str!("../../../../migrations/20261229000028_owner_rules.sql");
    let wars = sql.split("-- Every guild war").nth(1).unwrap().split("-- Taxes that").next().unwrap();
    sqlx::raw_sql(&format!("-- {wars}")).execute(&mut *tx).await?;
    assert_eq!(store::read_open(&mut tx).await?[0].left, 0);
    tx.rollback().await
}

#[test]
fn no_war_lasts_longer_than_thirty_days() {
    let packed = |days: u32, hours: u32, minutes: u32| days << 10 | hours << 15 | minutes << 20;
    assert_eq!(lasting(UNLIMITED), (LONGEST, true));
    assert_eq!(lasting(packed(30, 23, 50)), (LONGEST, true));
    assert_eq!(lasting(packed(30, 0, 0)), (LONGEST, false));
    assert_eq!(lasting(packed(0, 0, 10)), (600, false));

    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    // Both masters read about the limit when the question asks for more.
    for (terms, notices) in [(FREE, 1), (WarTerms { period: packed(30, 0, 0), ..FREE }, 0)] {
        declare_on(&mut app, players[0].0, "Dusk", terms);
        for (_, peer) in &players {
            let heard = std::iter::from_fn(|| peer.sent()).filter(|packet| packet.opcode() == 0x3026).count();
            assert_eq!(heard, notices);
        }
        answer(&mut app, players[1].0, false);
    }
    at_war(&mut app, &players, FREE);
    assert_eq!(app.world().resource::<Wars>().open[0].ends_at, app.world().resource::<Time>().elapsed() + Duration::from_secs(LONGEST.into()));
    changes(&players[0].1);
    advance(&mut app, u64::from(LONGEST) - 61);
    assert!(opposed(&app, &players) && changes(&players[0].1).is_empty());
    advance(&mut app, 1);
    assert!(matches!(changes(&players[0].1)[..], [GuildChange::WarClosing { war: 5 }]));
    advance(&mut app, 60);
    assert!(matches!(changes(&players[0].1)[..], [GuildChange::WarOver { war: 5, winner: 0 }]));
    assert!(!opposed(&app, &players));
}

/// The machine slept for eight hours, or frames were longer than the game time counts.
#[test]
fn a_war_ends_on_time_although_the_game_time_fell_behind() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    at_war(&mut app, &players, FREE);
    changes(&players[0].1);
    let slept = |app: &mut App, seconds: u64| {
        app.world_mut().resource_mut::<Wars>().open[0].deadline -= Duration::from_secs(seconds);
        app.update();
    };
    slept(&mut app, 8 * 60 * 60);
    let left = app.world().resource::<Wars>().open[0].ends_at - app.world().resource::<Time>().elapsed();
    assert_eq!(left.as_secs().div_ceil(10) * 10, u64::from(LONGEST) - 8 * 60 * 60);
    assert!(opposed(&app, &players));
    slept(&mut app, LONGEST.into());
    assert!(matches!(changes(&players[0].1)[..], [GuildChange::WarOver { war: 5, winner: 0 }]));
    assert!(!opposed(&app, &players));
}

/// `left` comes from the database, so the time without a server counts.
#[test]
fn a_war_that_ran_out_while_the_server_was_off_never_opens() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let players = two(&mut app);
    let names = ["Dawn".to_owned(), "Dusk".to_owned()];
    let old = Stored { id: 7, guilds: [9, 10], names, victory: 0, points: [30, 0], left: 0, members: default() };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut wars = app.world_mut().resource_mut::<Wars>();
    (wars.loaded, wars.loading) = (false, Some(rx));
    tx.send(Ok(vec![old])).unwrap();
    app.update();
    assert!(!opposed(&app, &players) && changes(&players[0].1).is_empty());
    app.update();
    let scores = &app.world().resource::<Wars>().saving.as_ref().unwrap().0;
    assert_eq!(scores[..], [Score { id: 7, points: [30, 0], over: Some(9), members: default() }]);
}
