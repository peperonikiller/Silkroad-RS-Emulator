use super::super::fixture::{join, received};
use super::*;
use crate::comp::npc::NpcMenu;
use silkroad_game_base::{GlobalPosition, Heading, SpawningState};
use skrillax_server::DetachedPeer;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::sync::Arc;
use std::time::Instant;
use tokio::runtime::Runtime;

const MANAGER_UID: u32 = 77;

/// The pool points at a closed port, so every real query fails.
fn app(runtime: &Arc<Runtime>) -> App {
    let _guard = runtime.enter();
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy_with(PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .init_resource::<Time>()
        .init_resource::<Queue>()
        .init_resource::<Directory>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .init_resource::<crate::game::exchange::Exchanges>()
        .init_resource::<crate::game::revival::Offers>()
        .init_resource::<crate::game::party::Parties>()
        .add_message::<ClientDisconnectedEvent>()
        .add_message::<crate::game::prompts::Reply>()
        .add_message::<PlayerInputEvent<GuildRequest>>()
        .add_message::<PlayerInputEvent<GuildCreate>>()
        .add_message::<PlayerInputEvent<GuildBreak>>()
        .add_message::<PlayerInputEvent<GuildLeave>>()
        .add_message::<PlayerInputEvent<GuildInvite>>()
        .add_message::<PlayerInputEvent<GuildTransfer>>()
        .add_message::<PlayerInputEvent<GuildPermissions>>()
        .add_message::<PlayerInputEvent<GuildKick>>()
        .add_systems(Update, handle);
    app
}

fn founder(app: &mut App, id: u32) -> (Entity, DetachedPeer) {
    let place = || Position::new(GlobalPosition(cgmath::Vector3::new(2000.0, 0.0, 2000.0)), Heading(0.0));
    let manager = app
        .world_mut()
        .spawn((
            GameEntity {
                unique_id: MANAGER_UID,
                ref_id: MANAGER,
            },
            place(),
            NPC {
                raw_heading: 0,
                menu: NpcMenu::Special,
                option_mask: CREATE_MASK,
                travel: None,
            },
        ))
        .id();
    let (entity, peer) = join(app, id, "Founder");
    app.world_mut().entity_mut(entity).insert((
        Health::new(100),
        place(),
        Leveled::new(MIN_LEVEL, MIN_LEVEL),
        GoldPouch::new(FEE + 5),
        PlayerInventory::for_test(49),
        Target::for_test(manager),
        GameEntity {
            unique_id: id,
            ref_id: 1907,
        },
    ));
    // The refresh after entering the world is already answered.
    app.world_mut().resource_mut::<Queue>().last.insert(entity, default());
    (entity, peer)
}

fn create(app: &mut App, player: Entity, name: &str) {
    app.world_mut().write_message(PlayerInputEvent::new(
        player,
        GuildCreate {
            npc: MANAGER_UID,
            name: name.into(),
        },
    ));
}

fn failure(peer: &DetachedPeer) -> Vec<Option<u16>> {
    received::<GuildCreated>(peer)
        .into_iter()
        .map(|reply| match reply.result {
            Creation::Failure { error } => Some(error),
            Creation::Success { .. } => None,
        })
        .collect()
}

fn run_until(app: &mut App, done: impl Fn(&App) -> bool) {
    let started = Instant::now();
    while !done(app) {
        assert!(started.elapsed() < Duration::from_secs(20), "never settled");
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
}

fn gold(app: &App, player: Entity) -> u64 {
    app.world().get::<GoldPouch>(player).unwrap().amount()
}

fn busy(app: &App, player: Entity) -> bool {
    app.world().get::<PlayerInventory>(player).unwrap().busy()
}

/// Whether another wallet write for this character would be accepted.
fn wallet_is_free(app: &mut App, character: u32) -> bool {
    app.world_mut()
        .resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
            let tasks = world.resource::<TaskCreator>().clone();
            let mut vitals = world.resource_mut::<VitalWrites>();
            match writes.enqueue_wallet(&mut vitals, &tasks, character as i32, character, async {}) {
                Some(write) => {
                    write.release(&mut vitals);
                    true
                },
                None => false,
            }
        })
}

/// Starts a creation whose transaction already ended with the given outcome.
fn settle_with(app: &mut App, player: Entity, character: u32, outcome: Founded) {
    app.world_mut()
        .resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
            let tasks = world.resource::<TaskCreator>().clone();
            let write = writes
                .enqueue_wallet(
                    &mut world.resource_mut::<VitalWrites>(),
                    &tasks,
                    character as i32,
                    character,
                    async move { outcome },
                )
                .unwrap();
            world.resource_mut::<Queue>().foundings.push(Founding {
                player,
                character,
                write,
                discarding: false,
            });
        });
    app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
}

fn guild(character: u32) -> (GuildState, Vec<GuildRow>, Sheet) {
    let state = GuildState {
        guild: 9,
        name: "Dawn".into(),
        grade: 3,
        rights: ALL_RIGHTS,
        ..default()
    };
    let master = GuildRow {
        id: character,
        name: "Founder".into(),
        ..default()
    };
    (state, vec![master], Sheet::default())
}

#[test]
fn creation_does_not_block_and_locks_the_wallet_until_it_settles() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = founder(&mut app, 1);
    create(&mut app, player, "Dawn");
    let started = Instant::now();
    app.update();
    assert!(started.elapsed() < Duration::from_millis(250), "the tick waited for the database");
    assert!(busy(&app, player), "trades, shops and storage are refused");
    assert!(!wallet_is_free(&mut app, 1), "ground gold and other debits are refused");
    create(&mut app, player, "Other");
    app.update();
    assert_eq!(failure(&peer), [Some(0x4c06)]);
    assert_eq!(app.world().resource::<Queue>().foundings.len(), 1);

    run_until(&mut app, |app| !app.world().resource::<Queue>().founding(player));
    assert_eq!(failure(&peer), [Some(0x4c1b)]);
    assert_eq!(gold(&app, player), FEE + 5, "nothing is charged after a rollback");
    assert!(!busy(&app, player));
    assert!(wallet_is_free(&mut app, 1));
}

#[test]
fn the_fee_is_taken_only_after_the_guild_was_committed() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = founder(&mut app, 1);
    settle_with(&mut app, player, 1, Founded::Rejected("Guild name taken".into()));
    run_until(&mut app, |app| !busy(app, player));
    assert_eq!((failure(&peer), gold(&app, player)), (vec![Some(0x4c1a)], FEE + 5));

    settle_with(&mut app, player, 1, Founded::Created(Box::new(guild(1).0)));
    run_until(&mut app, |app| !busy(app, player));
    assert_eq!((failure(&peer), gold(&app, player)), (vec![None], 5));
    assert_eq!(app.world().resource::<Directory>().0[&player], (9, "Dawn".to_string()));
    assert!(wallet_is_free(&mut app, 1));
}

#[test]
fn a_founder_gets_the_name_above_the_own_character_after_the_answer() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = founder(&mut app, 1);
    settle_with(&mut app, player, 1, Founded::Rejected("Guild name taken".into()));
    run_until(&mut app, |app| !busy(app, player));
    let opcodes = || std::iter::from_fn(|| peer.sent()).map(|packet| packet.opcode()).collect::<Vec<_>>();
    assert_eq!(opcodes(), [0xb0f0]);

    settle_with(&mut app, player, 1, Founded::Created(Box::new(guild(1).0)));
    run_until(&mut app, |app| !busy(app, player));
    let mut packets: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
    assert_eq!(packets.iter().map(|packet| packet.opcode()).collect::<Vec<_>>(), [0xb0f0, 0x30ff]);
    let plate = packets.pop().unwrap().into_packet::<GuildPlate>().ok().unwrap();
    assert_eq!(plate, GuildPlate::new(1, 9, "Dawn".into(), String::new(), 0));
}

#[test]
fn an_unknown_result_reloads_the_player_and_keeps_the_old_balance_from_being_saved() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = founder(&mut app, 1);
    settle_with(&mut app, player, 1, Founded::Reload);
    run_until(&mut app, |app| app.world().resource::<Queue>().foundings[0].discarding);
    assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
    app.update();
    assert!(!wallet_is_free(&mut app, 1));
    assert!(failure(&peer).is_empty());
    app.world_mut().despawn(player);
    app.update();
    assert!(app.world().resource::<Queue>().foundings.is_empty());
    assert!(wallet_is_free(&mut app, 1));
}

#[test]
fn refused_names_and_repeated_attempts_never_reach_the_database() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = founder(&mut app, 1);
    for (name, error) in [("a", 0x4c18), ("ThirteenChars", 0x4c18), ("1abc", 0x4c19), ("a b c", 0x4c19), ("dawn'", 0x4c19)] {
        create(&mut app, player, name);
        app.update();
        assert_eq!(failure(&peer), [Some(error)], "{name}");
    }
    assert!(!busy(&app, player));
    for _ in 0..3 {
        create(&mut app, player, "Taken");
        app.update();
        app.world_mut().resource_mut::<Queue>().foundings.clear();
        app.world_mut().insert_resource(VitalWrites::default());
        app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = false;
    }
    assert!(failure(&peer).is_empty());
    create(&mut app, player, "Taken");
    app.update();
    assert_eq!(failure(&peer), [Some(0x4c06)]);
}

#[test]
fn only_clients_that_sent_the_private_request_receive_the_private_state() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (official, official_peer) = join(&mut app, 1, "Official");
    let (rust, rust_peer) = join(&mut app, 2, "Rust");
    // The Rust client asks once, right after it joined and possibly while loading.
    app.world_mut().get_mut::<Player>(rust).unwrap().character.state = SpawningState::Loading;
    app.world_mut().write_message(PlayerInputEvent::new(
        rust,
        GuildRequest {
            op: REFRESH,
            guild: 0,
            argument: String::new(),
        },
    ));
    app.update();
    app.world_mut().get_mut::<Player>(rust).unwrap().character.state = SpawningState::Finished;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = tx.send(Ok(States::from([(1, guild(1)), (2, guild(2))])));
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.last.insert(official, default());
    queue.last.insert(rust, default());
    queue.jobs.clear();
    queue.active_op = REFRESH;
    queue.active = Some((official, rx));
    // Exercise a refused request and a creation reply too.
    app.world_mut().write_message(PlayerInputEvent::new(official, GuildInvite { name: "x".into() }));
    app.update();

    let packets: Vec<_> = std::iter::from_fn(|| official_peer.sent()).map(|p| p.opcode()).collect();
    assert_eq!(packets, [0xb0f3, 0x34b3, 0x3101, 0x34b4]);
    let states = received::<GuildState>(&rust_peer);
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].name, "Dawn");
}

#[test]
fn an_unanswered_prompt_expires_and_frees_the_player_for_others() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = join(&mut app, 1, "Invited");
    let mut invited = GuildState {
        guild: 9,
        name: "Dawn".into(),
        inviter: "Master".into(),
        ..default()
    };
    app.world_mut().resource_mut::<Queue>().last.insert(player, invited.clone());
    app.update();
    assert_eq!(received::<silkroad_protocol::party::PartyInvitation>(&peer).len(), 1);
    for (seconds, open) in [(29, true), (1, false)] {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
        app.update();
        assert_eq!(app.world().resource::<Directory>().has_prompt(player), open);
    }
    let mut queue = app.world_mut().resource_mut::<Queue>();
    assert_eq!(queue.active_op, DECLINE, "the invitation is declined, not asked again");
    // The declined invitation is gone from the next state.
    let (tx, rx) = tokio::sync::oneshot::channel();
    invited = GuildState::default();
    let _ = tx.send(Ok(States::from([(1, (invited, vec![], Sheet::default()))])));
    queue.active = Some((player, rx));
    app.update();
    app.update();
    assert!(received::<silkroad_protocol::party::PartyInvitation>(&peer).is_empty());
}

#[test]
fn a_refused_command_reports_its_reason() {
    let code = |status| {
        let (connection, peer) = skrillax_server::Connection::detached();
        acknowledge(&Client(connection), INVITE, status);
        match received::<GuildInviteReply>(&peer)[..] {
            [GuildInviteReply { result: GuildAck::Failure { error } }] => error,
            _ => panic!("{status}"),
        }
    };
    let migration = include_str!("../../../migrations/20261219000002_guild_rights.sql");
    for (status, error) in [
        ("Invite permission required", 0x4c1e),
        ("Remove permission required", 0x4c1e),
        ("Guild master required", 0x4c1e),
        ("Invalid member or insufficient rank", 0x4c24),
        ("Transfer leadership first", 0x4c1f),
        ("Choose another character", 0x4c1d),
        ("Invalid member", 0x4c1d),
        ("Refresh your guild", 0x4c25),
        ("Guild is full", 0x4c13),
        ("Invalid permissions", 0x4c1b),
        ("Only the last member and master can disband", 0x4c1b),
    ] {
        assert!(migration.contains(&format!("RETURN '{status}'")), "{status}");
        assert_eq!(code(status), error, "{status}");
    }
    for (status, error) in [
        (guard::SAME_GUILD, 0x4c12),
        (guard::OTHER_GUILD, 0x4c17),
        (guard::INVITED, 0x4c06),
        (guard::WAIT, 0x4c06),
        (guard::MASTER_STAYS, 0x4c1f),
        (guard::NOT_FOUND, 0x4c1d),
        (guard::NOT_NEAR, 0x4c60),
        // The database could not answer.
        ("", 0x4c1b),
    ] {
        assert_eq!(code(status), error, "{status}");
    }
}

#[test]
fn members_see_the_level_and_the_region_of_each_other() {
    use silkroad_protocol::guild_extras::MemberInfo;
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let mut config = crate::config::GameConfig::default();
    config.systems.guild_extras = true;
    app.insert_resource(config);
    let [(one, one_peer), (_, two_peer)] = [1, 2].map(|id| founder(&mut app, id));
    let person = |id| (id, Person { name: format!("P{id}"), contribution: 0, title: String::new(), role: 0 });
    let sheet = Sheet { guild: 9, people: [person(1), person(2)].into(), ..default() };
    let row = |id, rank| GuildRow { id, name: format!("P{id}"), rank, level: 3, region: 7, last_seen: 5, ..default() };
    let entry = |id| (guild(id).0, vec![row(1, 0), row(2, 1)], sheet.clone());
    finish_job(&mut app, one, REFRESH, [(1, entry(1)), (2, entry(2))].into());
    // The row shows where the member is and not what was saved last.
    let here = app.world().get::<Position>(one).unwrap().as_protocol().region;
    let told = |peer: &DetachedPeer| -> Vec<MemberInfo> {
        let changes = received::<GuildChange>(peer).into_iter();
        changes.filter_map(|change| if let GuildChange::Member { info } = change { Some(info) } else { None }).collect()
    };
    app.update();
    let rows = received::<GuildRoster>(&one_peer).remove(0).members;
    assert_eq!((rows[0].level, rows[0].last_seen), (3, 5), "not known to be a member before this roster");
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(9));
    told(&two_peer);
    app.world_mut().get_mut::<Leveled>(one).unwrap().level_up();
    app.update();
    assert_eq!(told(&two_peer), [MemberInfo::level(1, MIN_LEVEL + 1, MIN_LEVEL + 1)]);
    assert!(told(&one_peer).is_empty(), "the own client knows it");
    finish_job(&mut app, one, REFRESH, [(1, entry(1)), (2, entry(2))].into());
    let rows = received::<GuildRoster>(&one_peer).remove(0).members;
    assert_eq!((rows[0].level, rows[0].region), (MIN_LEVEL + 1, here));
}

#[test]
fn a_command_without_a_guild_or_a_manager_says_so() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (one, peer) = join(&mut app, 1, "One");
    app.world_mut().resource_mut::<Queue>().last.insert(one, default());
    app.world_mut().write_message(PlayerInputEvent::new(one, GuildInvite { name: "Two".into() }));
    app.update();
    let replies = received::<GuildInviteReply>(&peer);
    assert!(matches!(replies[..], [GuildInviteReply { result: GuildAck::Failure { error: 0x4c25 } }]));
    app.world_mut().resource_mut::<Directory>().0.insert(one, (9, "Dawn".into()));
    app.world_mut().write_message(PlayerInputEvent::new(one, GuildLeave { npc: 5 }));
    app.update();
    let replies = received::<GuildLeaveReply>(&peer);
    assert!(matches!(replies[..], [GuildLeaveReply { result: GuildAck::Failure { error: 0x4c60 } }]));
    assert!(app.world().resource::<Queue>().jobs.is_empty());
}

#[test]
fn the_inviter_hears_that_the_invitation_was_refused() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (one, one_peer) = join(&mut app, 1, "One");
    let (two, two_peer) = join(&mut app, 2, "Two");
    let (other, other_peer) = join(&mut app, 3, "Three");
    for player in [one, other] {
        app.world_mut().resource_mut::<Queue>().last.insert(player, default());
    }
    let ask = |app: &mut App| {
        let state = GuildState { guild: 9, inviter: "One".into(), ..default() };
        app.world_mut().resource_mut::<Queue>().last.insert(two, state);
        let expires_at = app.world().resource::<Time>().elapsed() + PROMPT_TIMEOUT;
        app.world_mut().resource_mut::<Directory>().1.insert(two, Prompt { guild: 9, expires_at });
    };
    let refused = |peer: &DetachedPeer| {
        received::<GuildInviteReply>(peer)
            .iter()
            .filter(|reply| matches!(reply.result, GuildAck::Failure { error: 0x4c16 }))
            .count()
    };
    ask(&mut app);
    app.world_mut().resource_mut::<Time>().advance_by(PROMPT_TIMEOUT);
    app.update();
    assert_eq!((refused(&one_peer), refused(&two_peer), refused(&other_peer)), (1, 0, 0));
}

fn finish_job(app: &mut App, actor: Entity, op: u8, states: States) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = tx.send(Ok(states));
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.active_op = op;
    queue.active = Some((actor, rx));
    app.update();
}

fn opcodes(peer: &DetachedPeer) -> Vec<u16> {
    std::iter::from_fn(|| peer.sent()).map(|packet| packet.opcode()).collect()
}

#[test]
fn members_receive_differences_and_a_roster_only_when_they_need_one() {
    use silkroad_protocol::guild_extras::{AllianceInfo, Notice};

    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let mut config = crate::config::GameConfig::default();
    config.systems.guild_extras = true;
    app.insert_resource(config);
    let (one, one_peer) = join(&mut app, 1, "One");
    let (two, two_peer) = join(&mut app, 2, "Two");
    for player in [one, two] {
        app.world_mut().resource_mut::<Queue>().last.insert(player, default());
    }
    let row = |id, rank| GuildRow { id, name: format!("P{id}"), rank, ..default() };
    let people = [1, 2, 3].map(|id| (id, Person { name: format!("P{id}"), contribution: 0, title: String::new(), role: 0 }));
    let mut sheet = Sheet { guild: 9, level: 2, points: 70, people: people.into(), ..default() };
    let states = |sheet: &Sheet| -> States {
        let mut state = guild(1).0;
        state.status.clear();
        let entry = (state, vec![row(1, 0), row(2, 1), row(3, 1)], sheet.clone());
        [(1, entry.clone()), (2, entry)].into()
    };
    finish_job(&mut app, one, REFRESH, states(&sheet));
    let rosters = received::<GuildRoster>(&one_peer);
    assert_eq!((rosters.len(), rosters[0].level, rosters[0].points), (1, 2, 70));
    // The third member is not online.
    assert_eq!(rosters[0].members.iter().map(|m| m.status).collect::<Vec<_>>(), [0, 0, 1]);
    assert_eq!(opcodes(&two_peer), [0x34b3, 0x3101, 0x34b4]);
    // Each is told once that the other one is there.
    app.update();
    assert_eq!((opcodes(&one_peer), opcodes(&two_peer)), (vec![0x38f5], vec![0x38f5]));

    sheet.notice = Notice { title: "Hi".into(), text: "all".into() };
    sheet.people.get_mut(&2).unwrap().title = "Ace".into();
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    assert_eq!(opcodes(&one_peer), [0x38f5, 0x3256]);
    assert_eq!(opcodes(&two_peer), [0x38f5, 0x3256]);
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    assert!(opcodes(&one_peer).is_empty(), "nothing changed");

    // The alliance follows a new roster, which clears the old one first.
    sheet.alliance = Some(AllianceInfo { id: 1, emblem: 0, leader: 9, guilds: vec![] });
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    assert_eq!(opcodes(&two_peer), [0x34b3, 0x3101, 0x34b4, 0x3102]);
    opcodes(&one_peer);
    // After leaving, both online members need a fresh roster without the old
    // alliance. This checks the wire sequence, not the open tab's repaint.
    sheet.alliance = None;
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    for (entity, peer) in [(one, &one_peer), (two, &two_peer)] {
        assert_eq!(opcodes(peer), [0x34b3, 0x3101, 0x34b4]);
        assert!(app.world().resource::<Queue>().sheets[&entity].alliance.is_none());
    }
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    assert!(opcodes(&one_peer).is_empty() && opcodes(&two_peer).is_empty());
    app.world_mut().despawn(two);
    app.update();
    let gone = received::<GuildChange>(&one_peer);
    assert!(matches!(&gone[..], [GuildChange::Member { info }]
        if *info == silkroad_protocol::guild_extras::MemberInfo::offline(2, true)));
}

#[test]
fn a_failed_read_after_a_change_runs_again_later() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    app.world_mut().resource_mut::<Queue>().sync(vec![9]);
    let failed = |app: &App| app.world().resource::<Queue>().retry_at > Duration::ZERO;
    app.update();
    assert!(app.world().resource::<Queue>().stale.is_empty());
    run_until(&mut app, failed);
    let state = |app: &App| {
        let queue = app.world().resource::<Queue>();
        (queue.stale.iter().copied().collect::<Vec<_>>(), queue.active.is_some())
    };
    app.update();
    assert_eq!(state(&app), (vec![9], false), "it waits");
    app.world_mut().resource_mut::<Time>().advance_by(SYNC_RETRY);
    app.update();
    assert_eq!(state(&app), (vec![], true));
}

#[test]
fn the_guild_stays_the_same_during_a_vote() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let mut config = crate::config::GameConfig::default();
    config.systems.guild_extras = true;
    app.insert_resource(config);
    let (one, one_peer) = join(&mut app, 1, "One");
    let (two, two_peer) = join(&mut app, 2, "Two");
    for player in [one, two] {
        app.world_mut().resource_mut::<Queue>().last.insert(player, default());
    }
    let person = |id| (id, Person { name: format!("P{id}"), contribution: 0, title: String::new(), role: 0 });
    let mut sheet = Sheet { guild: 9, people: [person(1), person(2)].into(), ..default() };
    let states = |sheet: &Sheet| -> States {
        let mut state = guild(1).0;
        state.status.clear();
        let entry = (state, guild(1).1, sheet.clone());
        [(1, entry.clone()), (2, entry)].into()
    };
    let vote = Election::new(4, election::Roll::of(&[1, 2]), Duration::ZERO);
    app.world_mut().resource_mut::<Queue>().elections.insert(9, vote);
    // A roster that arrives during the vote names it.
    finish_job(&mut app, one, REFRESH, states(&sheet));
    let votes = received::<GuildRoster>(&one_peer).remove(0).votes;
    assert_eq!((votes.len(), votes[0].key, votes[0].remaining_ms), (1, 4, 600_000));
    app.update();
    opcodes(&one_peer);
    opcodes(&two_peer);

    for (op, error) in [(LEAVE, 0x4c38), (REMOVE, 0x4c39), (TRANSFER, 0x4c06), (INVITE, 0x4c06)] {
        let request = GuildRequest { op, guild: 9, argument: "2".into() };
        app.world_mut().resource_mut::<Queue>().jobs.push_back((one, request));
        app.update();
        let packet = one_peer.sent().unwrap();
        let result = match op {
            LEAVE => packet.into_packet::<GuildLeaveReply>().ok().unwrap().result,
            REMOVE => packet.into_packet::<GuildKickReply>().ok().unwrap().result,
            TRANSFER => packet.into_packet::<GuildTransferReply>().ok().unwrap().result,
            _ => packet.into_packet::<GuildInviteReply>().ok().unwrap().result,
        };
        assert!(matches!(result, GuildAck::Failure { error: code } if code == error));
        assert!(app.world().resource::<Queue>().active.is_none());
    }

    // An alliance would need a new roster. It waits for the end of the vote.
    let info = |id| silkroad_protocol::guild_extras::AllianceInfo { id, emblem: 0, leader: 9, guilds: vec![] };
    sheet.alliance = Some(info(1));
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    assert!(opcodes(&two_peer).is_empty());

    // Other people than at the start end it before the new roster arrives.
    sheet.people.remove(&2);
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states(&sheet));
    assert_eq!(opcodes(&two_peer), [0x3908, 0x34b3, 0x3101, 0x34b4, 0x3102]);
    assert!(app.world().resource::<Queue>().elections.is_empty());
}

#[test]
fn while_the_switch_is_off_nobody_is_told_about_presence() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = join(&mut app, 1, "One");
    app.world_mut().resource_mut::<Queue>().last.insert(player, default());
    finish_job(&mut app, player, REFRESH, States::from([(1, guild(1))]));
    app.update();
    let packets: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
    assert_eq!(packets.iter().map(|p| p.opcode()).collect::<Vec<_>>(), [0x34b3, 0x3101, 0x34b4]);
}

#[test]
fn storage_refusals_use_the_texts_of_the_client() {
    for (op, status, code) in [
        (LEAVE, guard::STORAGE_IN_USE, 0x4c48),
        (PERMISSIONS, guard::STORAGE_IN_USE, 0x4c4c),
        (DISBAND, guard::STORAGE_FILLED, 0x4c1b),
        (DISBAND, guard::ALLIED, 0x4c20),
    ] {
        let (connection, peer) = skrillax_server::Connection::detached();
        acknowledge(&Client(connection), op, status);
        let result = match op {
            LEAVE => received::<GuildLeaveReply>(&peer).remove(0).result,
            PERMISSIONS => received::<GuildPermissionsReply>(&peer).remove(0).result,
            _ => received::<GuildBreakReply>(&peer).remove(0).result,
        };
        assert!(matches!(result, GuildAck::Failure { error } if error == code));
    }
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn succession_founding_and_audience() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA guild_succession_test; SET LOCAL search_path TO guild_succession_test;
         CREATE TABLE characters(id int PRIMARY KEY,user_id int,server_id int DEFAULT 1,charname text,
           deletion_end timestamptz,level smallint DEFAULT 20,gold bigint DEFAULT 600000,
           character_type int DEFAULT 1907,region int DEFAULT 25255,last_logout timestamptz);
         INSERT INTO characters(id,user_id,charname) SELECT n,n,'Player'||n FROM generate_series(1,12) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../migrations/20261219000002_guild_rights.sql"),
        include_str!("../../../migrations/20261226000002_guild_succession.sql"),
        include_str!("../../../migrations/20261227000009_guild_extras.sql"),
        include_str!("../../../migrations/20261227000010_guild_storage.sql"),
        include_str!("../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../migrations/20261227000018_guild_election_winner.sql"),
        include_str!("../../../migrations/20261229000013_guild_war.sql"),
        include_str!("../../../migrations/20261229000014_guild_roles.sql"),
        include_str!("../../../migrations/20261231240000_guild_war_members.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    // Guild 1: master 1, officers 4 and 3, member 2. Guild 2: master 5 alone.
    // Guild 3: master 6 and a member 7 who is being deleted too.
    sqlx::raw_sql(
        "INSERT INTO local_guild(server_id,name) VALUES (1,'One'),(1,'Two'),(1,'Three');
         INSERT INTO local_guild_member VALUES (1,1,3,31),(4,1,2,3),(3,1,2,1),(2,1,1,0),(5,2,3,31),(6,3,3,31),(7,3,1,0);
         INSERT INTO local_guild_invite(character_id,guild_id,sender) VALUES (8,1,1),(9,1,4);
         UPDATE characters SET deletion_end=now()+interval '1 day' WHERE id IN (1,5,6,7);",
    )
    .execute(&mut *tx)
    .await?;
    let online: Vec<i32> = (2..=12).collect();
    let refresh = || GuildRequest {
        op: REFRESH,
        guild: 0,
        argument: String::new(),
    };
    let (states, changes) = execute(&mut tx, 10, refresh(), online.clone(), false).await?;
    assert!(changes.is_empty(), "deletion can still be cancelled");
    assert_eq!(states.len(), 1, "a refresh only loads its own character");

    sqlx::raw_sql("UPDATE characters SET deletion_end=now() WHERE id IN (1,5,6)")
        .execute(&mut *tx)
        .await?;
    let (states, changes) = execute(&mut tx, 10, refresh(), online.clone(), false).await?;
    let row = |guild, what: &str, who| (guild, what.to_string(), who);
    assert_eq!(
        changes,
        [
            row(1, "Seat freed", Some(1)),
            row(2, "Seat freed", Some(5)),
            row(3, "Seat freed", Some(6)),
            row(1, "Promoted", Some(3)),
            row(2, "Disbanded", None),
            row(3, "Promoted", Some(7)),
        ]
    );
    assert_eq!(states[&3].0.grade, 3);
    assert_eq!(states[&3].0.members.len(), 3, "the seat is free");
    assert!(states.contains_key(&9), "an invitation from another member stays");
    assert!(states[&9].0.inviter == "Player4" && !states.contains_key(&8));
    let (_, changes) = execute(&mut tx, 10, refresh(), online.clone(), false).await?;
    assert!(changes.is_empty(), "runs once");

    // Only the affected guild is loaded, including the removed member.
    let kick = GuildRequest {
        op: REMOVE,
        guild: 1,
        argument: "Player2".into(),
    };
    let (states, _) = execute(&mut tx, 3, kick, online.clone(), false).await?;
    let mut loaded: Vec<_> = states.keys().copied().collect();
    loaded.sort_unstable();
    assert_eq!(loaded, [2, 3, 4, 9]);
    assert_eq!((states[&3].0.status.as_str(), states[&2].0.grade), ("Member removed", 0));

    // One text of the command has several reasons. Player7 stays in guild 3.
    sqlx::raw_sql("UPDATE characters SET deletion_end=NULL WHERE id=7").execute(&mut *tx).await?;
    for (actor, op, guild, argument, status) in [
        (3, INVITE, 1, "Player4", guard::SAME_GUILD),
        (3, INVITE, 1, "Player7", guard::OTHER_GUILD),
        (3, INVITE, 1, "Player9", guard::INVITED),
        (3, INVITE, 1, "Nobody", "Choose another character"),
        (3, REMOVE, 1, "Player7", guard::NOT_FOUND),
        (4, REMOVE, 1, "Player3", guard::MASTER_STAYS),
        (3, TRANSFER, 1, "7", guard::NOT_FOUND),
        (4, DISBAND, 1, "", "Guild master required"),
        (3, DISBAND, 1, "", "Only the last member and master can disband"),
        (3, LEAVE, 1, "", "Transfer leadership first"),
    ] {
        let request = GuildRequest { op, guild, argument: argument.into() };
        let (states, _) = execute(&mut tx, actor, request, online.clone(), false).await?;
        assert_eq!(states[&actor].0.status, status, "{actor} {op} {argument}");
    }
    sqlx::raw_sql("UPDATE characters SET deletion_end=now()+interval '1 day' WHERE id=7").execute(&mut *tx).await?;

    // The fee and the guild are one transaction, checked against the stored wallet.
    use sqlx::Acquire;
    let mut attempt = tx.begin().await?;
    assert!(matches!(
        try_found(&mut attempt, 10, 10, "Four", 600_001).await?,
        Founded::Reload
    ));
    attempt.rollback().await?;
    assert!(matches!(try_found(&mut tx, 10, 10, "oNE", 600_000).await?, Founded::Rejected(s) if s == "Guild name taken"));
    let Founded::Created(state) = try_found(&mut tx, 10, 10, "Four", 600_000).await? else {
        panic!()
    };
    assert_eq!((state.name.as_str(), state.grade), ("Four", 3));
    let left: i64 = sqlx::query_scalar("SELECT gold FROM characters WHERE id=10")
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(left, 600_000 - FEE as i64);
    tx.rollback().await
}

#[test]
fn members_of_a_renamed_guild_are_read_again() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let people: Vec<_> = [(1, 3), (2, 3), (3, 4)]
        .map(|(id, guild)| {
            let (entity, _peer) = join(&mut app, id, &format!("P{id}"));
            app.world_mut().resource_mut::<Queue>().last.insert(entity, default());
            app.world_mut().resource_mut::<Directory>().0.insert(entity, (guild, "Old".into()));
            entity
        })
        .into();
    app.world_mut().resource_mut::<Directory>().reload(3);
    app.update();
    let queue = app.world().resource::<Queue>();
    let mut read: Vec<_> = queue.jobs.iter().map(|(entity, request)| (*entity, request.op)).collect();
    read.extend(queue.active.as_ref().map(|job| (job.0, queue.active_op)));
    read.sort_unstable_by_key(|(entity, _)| people.iter().position(|person| person == entity));
    assert_eq!(read, [(people[0], REFRESH), (people[1], REFRESH)]);
}

#[test]
fn a_new_guild_name_reaches_members_and_allies() {
    use silkroad_protocol::guild_extras::{AllianceGuild, AllianceInfo};

    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let mut config = crate::config::GameConfig::default();
    config.systems.guild_extras = true;
    app.insert_resource(config);
    let (member, member_peer) = join(&mut app, 1, "One");
    let (ally, ally_peer) = join(&mut app, 2, "Two");
    for player in [member, ally] {
        app.world_mut().resource_mut::<Queue>().last.insert(player, default());
    }
    let states = |name: &str| -> States {
        let row = |id: u32, name: &str| AllianceGuild {
            id,
            name: name.into(),
            level: 2,
            master: format!("P{id}"),
            model: 1907,
            members: 1,
        };
        let info = AllianceInfo { id: 1, emblem: 0, leader: 9, guilds: vec![row(9, name), row(10, "Ally")] };
        [(1, 9, name), (2, 10, "Ally")]
            .map(|(id, guild_id, own)| {
                let (mut state, rows, _) = guild(id);
                state.status.clear();
                state.guild = guild_id;
                state.name = own.into();
                let person = Person { name: format!("P{id}"), contribution: 0, title: String::new(), role: 0 };
                let people = [(id, person)].into();
                (id as i32, (state, rows, Sheet { guild: guild_id, alliance: Some(info.clone()), people, ..default() }))
            })
            .into()
    };
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states("Old"));
    app.update();
    opcodes(&member_peer);
    opcodes(&ally_peer);

    app.world_mut().resource_mut::<Directory>().reload(9);
    app.update();
    let queue = app.world().resource::<Queue>();
    assert_eq!((queue.active_op, &queue.syncing), (SYNC, &vec![9]), "one read that includes the allies");
    finish_job(&mut app, Entity::PLACEHOLDER, SYNC, states("New"));
    assert_eq!(app.world().resource::<Directory>().0[&member], (9, "New".into()));
    assert_eq!(received::<GuildRoster>(&member_peer)[0].name, "New");
    assert_eq!(opcodes(&ally_peer), [0x34b3, 0x3101, 0x34b4, 0x3102]);
}

#[test]
fn character_data_after_a_teleport_is_followed_by_the_roster() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = join(&mut app, 1, "One");
    app.world_mut().resource_mut::<Queue>().last.insert(player, default());
    finish_job(&mut app, player, REFRESH, [(1, guild(1))].into());
    assert_eq!(opcodes(&peer), [0x34b3, 0x3101, 0x34b4]);
    app.update();
    assert!(app.world().resource::<Queue>().active.is_none());
    let state = |app: &mut App, state| {
        app.world_mut().get_mut::<Player>(player).unwrap().character.state = state;
        app.update();
    };
    state(&mut app, SpawningState::Loading);
    assert!(app.world().resource::<Queue>().sheet(player).is_none());
    state(&mut app, SpawningState::Finished);
    assert!(app.world().resource::<Queue>().active.as_ref().is_some_and(|job| job.0 == player));
    finish_job(&mut app, player, REFRESH, [(1, guild(1))].into());
    assert_eq!(opcodes(&peer), [0x34b3, 0x3101, 0x34b4]);
}

#[test]
fn a_guild_at_war_cannot_be_disbanded() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime);
    let (player, peer) = join(&mut app, 1, "One");
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.last.insert(player, default());
    queue.hostile.insert((3, 9));
    queue.jobs.push_back((player, GuildRequest { op: DISBAND, guild: 9, argument: String::new() }));
    app.update();
    assert!(app.world().resource::<Queue>().active.is_none());
    let replies = received::<GuildBreakReply>(&peer);
    assert!(matches!(replies[..], [GuildBreakReply { result: GuildAck::Failure { error: 0x4c46 } }]));
}

/// 00EB9ACC, 00EB9B48 and 00EB9BC2 know these three grades. For any other one
/// the line keeps the text of the member that it showed before.
#[test]
fn the_guild_window_has_a_text_for_every_grade() {
    assert_eq!([3, 2, 1].map(super::window_grade), [0, 5, 10]);
}

#[test]
fn a_guild_name_has_two_to_twelve_letters() {
    for (name, valid) in [("A", false), ("Ab", true), ("TwelveLetter", true), ("ThirteenChars", false)] {
        assert_eq!(super::valid_name(name), valid, "{name}");
    }
}

/// Without a role the client locks the items of the war and the orders at the manager.
#[test]
fn the_client_sees_the_master_as_the_commander() {
    let shown = [(3, 0), (2, 0), (1, 0), (1, 2), (2, 32)].map(|(grade, role)| shown_role(grade, role));
    assert_eq!(shown, [1, 0, 0, 2, 32]);
}
