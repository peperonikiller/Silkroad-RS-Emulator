use super::desk::{survival_turn, Clock};
use super::*;
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::exp::Leveled;
use crate::comp::net::Client;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, Health};
use crate::event::{ClientDisconnectedEvent, EntityDeath};
use crate::ext::DbPool;
use crate::game::contest::Contests;
use crate::game::exchange::Exchanges;
use crate::game::free_pvp::FreePvp;
use crate::game::party::Parties;
use crate::game::recovery::Recovery;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalPosition, SpawningState};
use silkroad_protocol::battle_arena::{BattleArenaEvent, BattleArenaNotice, REGISTER_FLAG, REGISTER_SCORE};
use silkroad_protocol::capture_flag::{FlagEvent, FlagNotice};
use silkroad_protocol::survival_arena::{codes, CancelResult, JoinResult, SurvivalEvent, SurvivalInProgress, SurvivalReply};
use silkroad_protocol::world::WorldReset;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;

struct World {
    app: App,
    runtime: Arc<tokio::runtime::Runtime>,
    ids: u32,
}

fn at(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(&format!("2026-12-23 {text}"), "%Y-%m-%d %H:%M:%S").unwrap()
}

fn place(region: u16, x: f32) -> Position {
    Position::new(LocalPosition(Region::new(region), cgmath::Vector3::new(x, 0., 500.)).to_global(), Heading(0.))
}

const TOWN: u16 = 25000;

impl World {
    fn new(time: &str) -> Self {
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(50))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut config = GameConfig { client_timeout: 30, ..default() };
        config.systems = crate::config::SystemsConfig { battle_arena: true, survival_arena: true, capture_the_flag: true, ..crate::config::SystemsConfig::NONE };
        // Rewards need the item data.
        config.arena.win_rewards = default();
        config.arena.other_rewards = default();
        config.arena.coins = false;
        config.arena.experience = false;
        config.capture_the_flag.win_rewards = default();
        config.capture_the_flag.other_rewards = default();
        let mut app = App::new();
        app.insert_resource(config)
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(Clock(at(time)))
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
            .init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<Exchanges>()
            .init_resource::<Parties>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<Arena>()
            .init_resource::<records::Results>()
            .init_resource::<crate::ext::EntityIdPool>()
            .init_resource::<crate::ext::ActionIdCounter>()
            .init_resource::<crate::sync::SynchronizationCollector>()
            .add_message::<FlagClick>()
            .add_message::<crate::event::SpawnMonster>()
            .add_message::<PlayerInputEvent<FlagRegistration>>()
            .add_message::<EntityDeath>()
            .add_message::<crate::event::DamageReceiveEvent>()
            .add_message::<crate::game::titles::Achieved>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<crate::game::exp::ReceiveExperienceEvent>()
            .add_message::<PlayerInputEvent<BattleArenaRequest>>()
            .add_message::<PlayerInputEvent<SurvivalRequest>>()
            .add_message::<PlayerInputEvent<RankingRequest>>()
            .add_systems(
                Update,
                (
                    desk::open_and_close, desk::recheck_parties, desk::battle, desk::survival, desk::capture,
                    desk::rankings, world::run, records::start, records::settle, field::furnish, field::bar_doors,
                    field::mark_carriers, field::dismiss_guards, world::travel,
                )
                    .chain(),
            )
            .add_systems(Update, desk::tell_newcomers.before(desk::open_and_close))
            .add_systems(PostUpdate, world::leave_game);
        for ref_id in [BATTLE_MANAGER, SURVIVAL_MANAGER, SO_OK[0]] {
            let npc = NPC { raw_heading: 0, menu: NpcMenu::Standard, option_mask: 1, travel: None };
            app.world_mut().spawn((GameEntity { unique_id: ref_id, ref_id }, npc, place(TOWN, 500.)));
        }
        drop(guard);
        let mut world = Self { app, runtime, ids: 0 };
        world.step(0);
        world
    }

    fn step(&mut self, secs: u64) {
        let runtime = self.runtime.clone();
        let _guard = runtime.enter();
        self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(secs));
        self.app.update();
    }

    fn player(&mut self) -> (Entity, DetachedPeer) {
        self.ids += 1;
        let id = self.ids;
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("p{id}"));
        (player.character.id, player.user.id) = (id, id as i32);
        let entity = self
            .app
            .world_mut()
            .spawn((
                (player, GameEntity { unique_id: id, ref_id: 1907 }, place(TOWN, 510.), Client(connection)),
                (Health::new(100), Leveled::new(50, 50), Visibility::with_radius(500.)),
                (GoalTracker::default(), AgentStateQueue::default(), ActiveStatusEffects::default()),
            ))
            .id();
        (entity, peer)
    }

    fn send<T: Send + Sync + 'static>(&mut self, player: Entity, input: T) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.step(0);
    }

    fn register(&mut self, player: Entity, kind: u8) {
        self.send(player, BattleArenaRequest::Register { kind, rule: REGISTER_SCORE, members: vec![] });
    }

    fn join(&mut self, player: Entity, kind: u8, matching: u8) {
        self.send(player, SurvivalRequest { action: SurvivalRequest::JOIN, kind, matching });
    }

    /// What the client and `finish_reset` do together.
    fn arrive(&mut self, player: Entity, region: u16) {
        let mut player = self.app.world_mut().entity_mut(player);
        player.insert(place(region, 500.)).remove::<Recovery>();
        player.get_mut::<Player>().unwrap().character.state = SpawningState::Finished;
        player.get_mut::<Health>().unwrap().current_health = 100;
    }

    fn die(&mut self, player: Entity, killer: Entity) {
        let world = self.app.world_mut();
        world.get_mut::<Health>(player).unwrap().current_health = 0;
        let [died, killer] = [player, killer].map(|e| EntityReference(e, *world.get::<GameEntity>(e).unwrap()));
        world.write_message(EntityDeath { died, killer: Some(killer) });
        self.step(0);
    }

    fn opposed(&self, one: Entity, other: Entity) -> bool {
        let sides = |player| self.app.world().get::<Contests>(player).unwrap();
        sides(one).opposes(sides(other))
    }

    fn matches(&self) -> usize {
        self.app.world().resource::<Arena>().matches.len()
    }

    fn loading(&self, player: Entity) -> bool {
        self.app.world().get::<Recovery>(player).is_some()
    }

    /// Two players wait in the small arena of the battle arena.
    fn battle() -> (Self, [Entity; 2], [DetachedPeer; 2]) {
        let mut world = Self::new("19:00:00");
        let ((a, one), (b, two)) = (world.player(), world.player());
        world.register(a, 0);
        world.register(b, 0);
        world.step(600);
        assert_eq!(world.matches(), 1);
        world.step(10);
        (world, [a, b], [one, two])
    }
}

fn battle_events(peer: &DetachedPeer) -> Vec<BattleArenaEvent> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.as_packet::<BattleArenaEvent>().cloned()).collect()
}

fn notices(peer: &DetachedPeer) -> Vec<BattleArenaNotice> {
    let notice = |event| match event {
        BattleArenaEvent::Notice(notice) => Some(notice),
        _ => None,
    };
    battle_events(peer).into_iter().filter_map(notice).collect()
}

fn replies(peer: &DetachedPeer) -> Vec<SurvivalReply> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.as_packet::<SurvivalReply>().copied()).collect()
}

#[test]
fn a_battle_takes_both_teams_there_and_back() {
    let (mut world, [a, b], [one, two]) = World::battle();
    for (player, peer) in [(a, &one), (b, &two)] {
        assert!(world.loading(player));
        let resets: Vec<_> =
            std::iter::from_fn(|| peer.sent()).filter_map(|p| p.as_packet::<WorldReset>().copied()).collect();
        assert_eq!(resets.iter().map(|reset| reset.region).collect::<Vec<_>>(), [29910]);
        world.arrive(player, 29910);
    }
    world.step(0);
    assert!(matches!(battle_events(&one)[..], [BattleArenaEvent::Entered { kind: ArenaType::Random, .. }]));
    assert!(!world.opposed(a, b), "nobody fights before the start");
    world.step(60);
    assert!(world.opposed(a, b));
    world.die(b, a);
    assert!(notices(&one).contains(&BattleArenaNotice::PointsGained { points: 6 }));
    world.step(10);
    assert!(world.loading(b), "the dead come back by themselves");
    world.arrive(b, 29910);
    world.step(600);
    assert!(!world.opposed(a, b), "the fight ends with the match");
    let achieved = world.app.world().resource::<Messages<crate::game::titles::Achieved>>();
    assert_eq!(achieved.iter_current_update_messages().map(|win| win.player).collect::<Vec<_>>(), [a]);
    for peer in [&one, &two] {
        assert!(!battle_events(peer).contains(&BattleArenaEvent::Left { kind: ArenaType::Random }), "the result stays");
    }
    world.step(10);
    assert!(world.loading(a) && world.loading(b));
    for peer in [&one, &two] {
        assert_eq!(battle_events(peer), [BattleArenaEvent::Left { kind: ArenaType::Random }], "no score in town");
    }
    for player in [a, b] {
        world.arrive(player, TOWN);
    }
    world.step(0);
    for player in [a, b] {
        assert!(world.app.world().get::<Contestant>(player).is_none() && !world.loading(player));
    }
    assert_eq!(world.matches(), 0);
    // Parties take their turn next.
    let running = world.app.world().resource::<Arena>().battle.as_ref().unwrap().kind;
    assert_eq!(running, ArenaType::Party);
}

#[test]
fn registration_is_refused_with_the_right_reason() {
    let mut world = World::new("19:00:00");
    let (a, peer) = world.player();
    for (kind, rule) in [(1, REGISTER_SCORE), (9, REGISTER_SCORE), (0, 3)] {
        world.send(a, BattleArenaRequest::Register { kind, rule, members: vec![] });
        assert_eq!(notices(&peer), [BattleArenaNotice::Closed], "{kind} {rule}");
    }
    world.send(a, BattleArenaRequest::Cancel);
    assert_eq!(notices(&peer), [BattleArenaNotice::NotRegistered]);
    let refused = |world: &mut World, change: &dyn Fn(&mut EntityWorldMut), expected| {
        change(&mut world.app.world_mut().entity_mut(a));
        world.register(a, 0);
        assert_eq!(notices(&peer), [expected]);
        assert!(world.app.world().resource::<Arena>().units.is_empty());
        let mut player = world.app.world_mut().entity_mut(a);
        player.insert((place(TOWN, 510.), Health::new(100), Leveled::new(50, 50), FreePvp::default()));
        player.remove::<Recovery>().get_mut::<Player>().unwrap().character.state = SpawningState::Finished;
    };
    let situation = BattleArenaNotice::Situation;
    refused(&mut world, &|p| { p.insert(Leveled::new(19, 19)); }, BattleArenaNotice::Level);
    refused(&mut world, &|p| { p.insert(FreePvp::in_team(1)); }, situation.clone());
    refused(&mut world, &|p| { p.insert(place(TOWN, 1900.)); }, situation.clone());
    refused(&mut world, &|p| { p.insert(Recovery::for_test()); }, situation.clone());
    refused(&mut world, &|p| { p.get_mut::<Health>().unwrap().current_health = 0; }, situation.clone());
    refused(&mut world, &|p| { p.get_mut::<Player>().unwrap().character.state = SpawningState::Loading; }, situation);
    world.register(a, 0);
    world.register(a, 0);
    let action = BattleArenaNotice::REGISTERED;
    let kind = ArenaType::Random;
    assert_eq!(
        notices(&peer),
        [BattleArenaNotice::Registration { action, kind }, BattleArenaNotice::AlreadyRegistered { kind }]
    );
    // One registration at a time, also across the two arenas.
    world.join(a, PARTY, 0);
    world.send(a, BattleArenaRequest::Cancel);
    assert_eq!(notices(&peer), [BattleArenaNotice::Registration { action: BattleArenaNotice::CANCELLED, kind }]);
}

#[test]
fn nothing_opens_outside_the_hours_or_while_switched_off() {
    let mut world = World::new("18:59:59");
    let (a, peer) = world.player();
    world.register(a, 0);
    assert_eq!(notices(&peer), [BattleArenaNotice::Closed]);
    world.join(a, PARTY, 0);
    let closed = SurvivalReply::Join(JoinResult::Failure { error: codes::NOT_OPEN });
    assert_eq!(replies(&peer), [closed]);
    let mut world = World::new("19:00:00");
    let (a, peer) = world.player();
    let mut settings = world.app.world_mut().resource_mut::<GameConfig>();
    (settings.systems.battle_arena, settings.systems.survival_arena) = (false, false);
    world.register(a, 0);
    world.join(a, PARTY, 0);
    world.send(a, RankingRequest::Current { kind: 0 });
    let sent = std::iter::from_fn(|| peer.sent())
        .filter(|p| p.as_packet::<SurvivalReply>().is_some() || p.as_packet::<BattleArenaEvent>().is_some())
        .count();
    assert_eq!(sent, 0);
}

#[test]
fn a_single_player_finds_no_match() {
    let mut world = World::new("19:00:00");
    let (a, peer) = world.player();
    world.register(a, 0);
    battle_events(&peer);
    world.step(600);
    let kind = ArenaType::Random;
    assert!(notices(&peer).contains(&BattleArenaNotice::TooFewPlayers { kind }));
    assert_eq!(world.matches(), 0);
    assert!(!world.loading(a));
}

#[test]
fn only_the_leader_registers_a_party_and_any_member_may_cancel() {
    let mut world = World::new("19:00:00");
    let ((a, one), (b, two)) = (world.player(), world.player());
    world.join(a, PARTY, 0);
    let refused = |error| SurvivalReply::Join(JoinResult::Failure { error });
    assert_eq!(replies(&one), [refused(codes::NO_PARTY)]);
    world.app.insert_resource(Parties::for_test(&[a, b], 0));
    world.join(b, PARTY, 0);
    assert_eq!(replies(&two), [refused(codes::NEED_LEADER)]);
    // A member in the field is not pulled away.
    world.app.world_mut().entity_mut(b).insert(place(24000, 500.));
    world.join(a, PARTY, 0);
    assert_eq!(replies(&one), [refused(codes::SITUATION)]);
    world.app.world_mut().entity_mut(b).insert(place(TOWN, 900.));
    world.join(a, PARTY, 0);
    // The client of a member would otherwise read solo messages after a solo match.
    let joined = SurvivalReply::Join(JoinResult::Success { kind: PARTY, matching: 0, running: 1, waiting: 2 });
    assert_eq!((replies(&one), replies(&two)), (vec![joined], vec![joined]));
    world.send(b, SurvivalRequest { action: SurvivalRequest::CANCEL, kind: 0, matching: 0 });
    let cancelled = SurvivalReply::Cancel(CancelResult::Success { kind: 0, matching: 0 });
    assert_eq!((replies(&one), replies(&two)), (vec![cancelled], vec![cancelled]));
}

#[test]
fn a_solo_match_runs_to_its_result() {
    let mut world = World::new("20:30:00");
    let ((a, one), (b, _two)) = (world.player(), world.player());
    world.join(a, SOLO, 0);
    world.join(b, SOLO, 0);
    world.step(120);
    world.step(10);
    for player in [a, b] {
        assert!(world.loading(player));
        world.arrive(player, 25580);
    }
    world.step(0);
    world.step(60);
    assert!(world.opposed(a, b), "everybody is alone");
    world.die(b, a);
    world.step(0);
    // The database is away, so the result comes without a tally, once every
    // attempt has failed.
    let mut events = Vec::new();
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(50));
        world.step(0);
        events.extend(std::iter::from_fn(|| one.sent()).filter_map(|p| p.as_packet::<SurvivalEvent>().cloned()));
        if events.iter().any(|event| matches!(event, SurvivalEvent::Result(_))) {
            break;
        }
    }
    use silkroad_protocol::survival_arena::SurvivalResult::Solo;
    assert!(events.iter().any(|event| matches!(event, SurvivalEvent::Result(Solo { result: 0, rank: 1, .. }))), "{events:?}");
    world.step(10);
    assert!(world.loading(a) && world.loading(b) && world.matches() == 0);
}

#[test]
fn leaving_or_disconnecting_ends_the_match_and_never_saves_the_arena() {
    let (mut world, [a, b], _peers) = World::battle();
    world.arrive(a, 29910);
    world.arrive(b, 29910);
    world.step(0);
    world.step(60);
    world.app.world_mut().get_mut::<Health>(b).unwrap().current_health = 0;
    world.app.world_mut().write_message(ClientDisconnectedEvent(b));
    world.step(0);
    let left = world.app.world().entity(b);
    assert_eq!(left.get::<Position>().unwrap().location().region().id(), TOWN);
    assert_eq!(left.get::<Health>().unwrap().current_health, 100);
    world.app.world_mut().despawn(b);
    world.step(0);
    world.step(10);
    assert!(world.loading(a) && world.matches() == 0, "the other one goes home");

    // A return scroll is a way out as well.
    let (mut world, [a, b], [_one, two]) = World::battle();
    world.arrive(a, 29910);
    world.arrive(b, 29910);
    world.step(0);
    world.step(60);
    battle_events(&two);
    world.arrive(b, TOWN);
    world.step(0);
    assert_eq!(battle_events(&two), [BattleArenaEvent::Left { kind: ArenaType::Random }]);
    world.step(5);
    assert!(battle_events(&two).is_empty(), "it hears of this match no more");
    assert!(world.app.world().get::<Contestant>(b).is_none() && !world.loading(b));
    assert!(!world.opposed(a, b));
}

#[test]
fn a_connection_lost_on_the_way_home_does_not_save_an_arena_death() {
    let (mut world, [a, b], _peers) = World::battle();
    world.arrive(a, 29910);
    world.arrive(b, 29910);
    world.step(0);
    world.step(60);
    world.step(595);
    world.die(b, a);
    world.step(5);
    world.step(10);
    assert!(world.loading(b) && world.matches() == 0);
    assert_eq!(world.app.world().get::<Health>(b).unwrap().current_health, 0);
    world.app.world_mut().write_message(ClientDisconnectedEvent(b));
    world.step(0);
    let left = world.app.world().entity(b);
    assert_eq!(left.get::<Position>().unwrap().location().region().id(), TOWN);
    assert_eq!(left.get::<Health>().unwrap().current_health, 100);
}

#[test]
fn a_dismissed_member_is_neither_taken_along_nor_able_to_cancel() {
    let mut world = World::new("19:00:00");
    let ((a, one), (b, two), (c, three)) = (world.player(), world.player(), world.player());
    world.app.insert_resource(Parties::for_test(&[a, b, c], 0));
    world.join(a, PARTY, 0);
    for peer in [&one, &two, &three] {
        assert!(matches!(replies(peer)[..], [SurvivalReply::Join(JoinResult::Success { waiting: 3, .. })]));
    }
    world.app.insert_resource(Parties::for_test(&[a, b], 0));
    world.send(c, SurvivalRequest { action: SurvivalRequest::CANCEL, kind: 0, matching: 0 });
    let called_off = SurvivalReply::CalledOff { kind: PARTY, matching: 0, error: codes::ENTRY_CANCELLED };
    let refused = SurvivalReply::Cancel(CancelResult::Failure { error: codes::SITUATION });
    assert_eq!(replies(&three), [called_off, refused]);
    assert_eq!((replies(&one), replies(&two)), (vec![], vec![]));
    assert_eq!(world.app.world().resource::<Arena>().units[0].members, [a, b]);
    // Without its leader the registration is worth nothing.
    world.app.insert_resource(Parties::default());
    world.step(0);
    assert_eq!((replies(&one), replies(&two)), (vec![called_off], vec![called_off]));
    assert!(world.app.world().resource::<Arena>().units.is_empty());
}

#[test]
fn the_reply_counts_the_waiting_players_of_the_same_match() {
    let mut world = World::new("20:30:00");
    let ((a, one), (b, two), (c, three)) = (world.player(), world.player(), world.player());
    world.join(a, SOLO, 0);
    world.join(b, SOLO, 1);
    world.join(c, SOLO, 0);
    let count = |peer| match replies(peer)[..] {
        [SurvivalReply::Join(JoinResult::Success { waiting, .. })] => waiting,
        ref other => panic!("{other:?}"),
    };
    assert_eq!([count(&one), count(&two), count(&three)], [1, 1, 2]);
}

#[test]
fn closing_time_calls_off_who_waits_and_lets_a_match_go_on() {
    let mut world = World::new("21:59:00");
    let ((a, _one), (b, _two), (c, three)) = (world.player(), world.player(), world.player());
    let fight = Duration::from_secs(300);
    let mut arena = world.app.world_mut().resource_mut::<Arena>();
    let member = |player, id: u32| matches::Member::new(player, id as i32, id, id, "p".into());
    let teams = [vec![member(a, 1)], vec![member(b, 2)]];
    arena.matches.push(Match::new(9, Game::Party(0), 0, teams, fight, Duration::ZERO, &mut Vec::new()));
    arena.units.push(Unit { game: Game::Solo(1), members: vec![c], levels: 50, since: Duration::ZERO, side: None, guild: None });
    world.app.insert_resource(Clock(at("22:00:00")));
    world.step(0);
    assert_eq!(replies(&three), [SurvivalReply::CalledOff { kind: SOLO, matching: 1, error: codes::ENTRY_CANCELLED }]);
    world.join(c, SOLO, 1);
    assert_eq!(replies(&three), [SurvivalReply::Join(JoinResult::Failure { error: codes::NOT_OPEN })]);
    world.step(10);
    assert!(world.loading(a) && world.loading(b) && world.matches() == 1);
}

#[test]
fn whoever_became_busy_after_the_call_stays_where_they_are() {
    let mut world = World::new("19:00:00");
    let ((a, _one), (b, two)) = (world.player(), world.player());
    world.register(a, 0);
    world.register(b, 0);
    world.step(600);
    world.app.world_mut().entity_mut(b).insert(place(24000, 500.));
    world.step(10);
    assert!(!world.loading(b));
    let kind = ArenaType::Random;
    assert!(notices(&two).contains(&BattleArenaNotice::EntryFailed { kind }));
    world.arrive(a, 29910);
    world.step(0);
    assert!(world.loading(a), "without opponents the other one returns at once");
    assert_eq!(world.matches(), 0);
}

#[test]
fn the_menus_follow_the_state() {
    let mut world = World::new("20:30:00");
    let (a, _peer) = world.player();
    let mut managers = world.app.world_mut().query_filtered::<Entity, With<NPC>>();
    let managers: Vec<_> = managers.iter(world.app.world()).collect();
    let menus = |world: &mut World| {
        let managers = managers.clone();
        let read = move |menus: Menus| [menus.menu(a, managers[0], 1), menus.menu(a, managers[1], 1), menus.menu(a, a, 1)];
        bevy::ecs::system::RunSystemOnce::run_system_once(world.app.world_mut(), read).unwrap()
    };
    let [battle, survival, other] = menus(&mut world);
    assert_eq!((battle.option_mask, battle.battle_arena), (1 | 1 << 0x1f, 0x60), "both rules");
    assert_eq!(other.flag_war, 0);
    assert_eq!(survival.option_mask, 1 | 1 << 0x37);
    let entries = survival.survival_arena.unwrap().entries;
    let open = |state| Some(SurvivalMenuOpen { state, closes: Some(21 * 3600) });
    assert_eq!((entries[0].open, entries[1].open), (None, open(0)), "0 offers to join");
    assert_eq!(other, StandardNpcTargetMenu::new(1));
    world.register(a, 0);
    let [battle, survival, _] = menus(&mut world);
    assert_eq!(battle.battle_arena, 0x8020);
    assert_eq!(survival.survival_arena.unwrap().entries[1].open, open(0), "the other arena is no reason to cancel");
    world.send(a, BattleArenaRequest::Cancel);
    world.join(a, SOLO, 0);
    let entries = menus(&mut world)[1].survival_arena.clone().unwrap().entries;
    assert_eq!((entries[0].open, entries[1].open), (None, open(1)), "anything else offers to cancel");
    let mut settings = world.app.world_mut().resource_mut::<GameConfig>();
    (settings.systems.battle_arena, settings.systems.survival_arena) = (false, false);
    let [battle, survival, _] = menus(&mut world);
    assert_eq!((battle.option_mask, survival.option_mask), (1, 1));
    assert!(survival.survival_arena.unwrap().entries.iter().all(|entry| entry.open.is_none()));
}

#[test]
fn the_survival_kinds_take_turns_until_the_end() {
    let end = at("22:00:00");
    for (now, kind, until) in [
        ("19:00:00", PARTY, "20:00:00"),
        ("19:59:59", PARTY, "20:00:00"),
        ("20:00:00", SOLO, "21:00:00"),
        ("21:00:00", PARTY, "22:00:00"),
        ("21:59:59", PARTY, "22:00:00"),
    ] {
        assert_eq!(survival_turn(at(now), end), (kind, at(until)), "{now}");
    }
}

#[test]
fn whoever_signs_in_during_the_survival_arena_hears_of_it_once() {
    let opened = |peer: &DetachedPeer| {
        let (mut opened, mut running) = (vec![], vec![]);
        while let Some(packet) = peer.sent() {
            if let Some(SurvivalEvent::Opened { kind }) = packet.as_packet::<SurvivalEvent>() {
                opened.push(*kind);
            } else if let Some(notice) = packet.as_packet::<SurvivalInProgress>() {
                running.push(notice.kind);
            }
        }
        (opened, running)
    };
    let mut world = World::new("18:59:00");
    let (early, early_peer) = world.player();
    world.step(1);
    assert_eq!(opened(&early_peer), (vec![], vec![]), "closed");
    // One player signs in at the very moment of the opening.
    let (_, exact_peer) = world.player();
    world.app.insert_resource(Clock(at("19:00:00")));
    world.step(1);
    assert_eq!(opened(&early_peer), (vec![PARTY], vec![]));
    assert_eq!(opened(&exact_peer), (vec![PARTY], vec![]));

    let (late, late_peer) = world.player();
    world.app.world_mut().get_mut::<Player>(late).unwrap().character.state = SpawningState::Loading;
    let (young, young_peer) = world.player();
    world.app.world_mut().entity_mut(young).insert(Leveled::new(1, 1));
    world.step(1);
    assert_eq!(opened(&late_peer), (vec![], vec![]), "still loading");
    world.app.world_mut().get_mut::<Player>(late).unwrap().character.state = SpawningState::Finished;
    world.step(1);
    assert_eq!(opened(&late_peer), (vec![], vec![PARTY]));
    // A trip loads the world again, and nobody hears it twice.
    for state in [SpawningState::Loading, SpawningState::Finished] {
        for player in [early, late] {
            world.app.world_mut().get_mut::<Player>(player).unwrap().character.state = state;
        }
        world.step(1);
    }
    for peer in [&early_peer, &exact_peer, &late_peer, &young_peer] {
        assert_eq!(opened(peer), (vec![], vec![]));
    }
}

fn flag_events(peer: &DetachedPeer) -> Vec<FlagEvent> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.as_packet::<FlagEvent>().cloned()).collect()
}

fn flag_notices(peer: &DetachedPeer) -> Vec<FlagNotice> {
    let notice = |event| match event {
        FlagEvent::Notice(notice) => Some(notice),
        _ => None,
    };
    flag_events(peer).into_iter().filter_map(notice).collect()
}

impl World {
    fn register_for(&mut self, player: Entity, kind: u8, rule: u8, members: Vec<u32>) {
        self.send(player, BattleArenaRequest::Register { kind, rule, members });
    }

    /// The next registration takes these teams.
    fn only(time: &str, teams: config::Teams) -> Self {
        let mut world = Self::new("12:30:00");
        world.app.world_mut().resource_mut::<GameConfig>().arena.teams = vec![teams];
        world.app.world_mut().resource_mut::<GameConfig>().arena.guild_size = 2;
        world.app.world_mut().resource_mut::<GameConfig>().systems.jobs = true;
        world.app.insert_resource(Clock(at(time)));
        world.step(0);
        world
    }

    /// From the loading screen of the smallest score arena to the way home.
    fn play_out(&mut self, players: &[(Entity, DetachedPeer)], kind: ArenaType) {
        for (player, _) in players {
            self.arrive(*player, 29910);
        }
        self.step(0);
        self.step(60);
        self.step(600);
        self.step(10);
        for (player, peer) in players {
            assert!(self.loading(*player));
            assert_eq!(battle_events(peer).last(), Some(&BattleArenaEvent::Left { kind }), "no score in town");
        }
    }

    fn objects(&mut self) -> Vec<(Entity, u32)> {
        let mut query = self.app.world_mut().query_filtered::<(Entity, &GameEntity), With<FlagObject>>();
        let mut objects: Vec<_> = query.iter(self.app.world()).map(|(entity, object)| (entity, object.ref_id)).collect();
        objects.sort_by_key(|object| object.1);
        objects
    }

    fn looks(&mut self) -> Vec<u32> {
        self.objects().into_iter().map(|object| object.1).collect()
    }

    /// The player goes to the object of this look and clicks on it.
    fn click(&mut self, player: Entity, look: u32) {
        let object = self.objects().into_iter().find(|object| object.1 == look).expect("it stands there").0;
        let there = *self.app.world().get::<Position>(object).unwrap();
        self.app.world_mut().entity_mut(player).insert(there);
        let click = move |mut menus: Menus| menus.takes_click(player, object);
        assert!(bevy::ecs::system::RunSystemOnce::run_system_once(self.app.world_mut(), click).unwrap());
        self.step(0);
    }

    fn carries(&self, player: Entity) -> bool {
        self.app.world().get::<FlagCarrier>(player).is_some()
    }

    fn marks(&self, player: Entity) -> (u8, u8) {
        let marks = TeamMarks::of(self.app.world().get::<Contestant>(player));
        (marks.battle, marks.capture)
    }

    /// Two players fight in the small flag arena. The first one is red.
    fn flag_battle() -> (Self, [Entity; 2], [DetachedPeer; 2]) {
        let mut world = Self::new("19:00:00");
        let ((a, one), (b, two)) = (world.player(), world.player());
        world.register_for(a, 0, REGISTER_FLAG, vec![]);
        world.register_for(b, 0, REGISTER_FLAG, vec![]);
        world.step(600);
        world.step(10);
        for player in [a, b] {
            assert!(world.loading(player));
            world.arrive(player, 31194);
        }
        world.step(0);
        world.step(60);
        assert!(world.opposed(a, b));
        (world, [a, b], [one, two])
    }

    /// Two players in the cave, with the red team first.
    fn event() -> (Self, [Entity; 2], [DetachedPeer; 2]) {
        let mut world = Self::new("20:00:00");
        let ((a, one), (b, two)) = (world.player(), world.player());
        world.send(a, FlagRegistration);
        world.send(b, FlagRegistration);
        world.app.insert_resource(Clock(at("20:10:00")));
        world.step(0);
        world.step(10);
        for player in [a, b] {
            assert!(world.loading(player));
            world.arrive(player, 0x8009);
        }
        world.step(0);
        (world, [a, b], [one, two])
    }
}

#[test]
fn a_battle_about_the_flag_is_won_at_the_own_pole() {
    let (mut world, [a, b], [one, two]) = World::flag_battle();
    assert_eq!((world.marks(a), world.marks(b)), ((0, 0xff), (1, 0xff)), "the client knows its opponents by this");
    assert_eq!(world.looks(), [26783, 26785, 26788]);
    notices(&one);
    world.click(a, 26788);
    assert_eq!(notices(&one), [BattleArenaNotice::Busy]);
    world.step(5);
    assert!(world.carries(a) && !world.carries(b));
    assert_eq!(world.looks(), [26783, 26785, 26787]);
    assert!(notices(&two).contains(&BattleArenaNotice::FlagLost));
    world.click(a, 26785);
    world.step(5);
    assert!(!world.carries(a));
    assert!(notices(&two).contains(&BattleArenaNotice::FlagPlaced { team: 0, name: "p1".into() }));
    assert_eq!(world.looks(), [26783, 26786, 26787]);
    world.step(600);
    let won = BattleArenaEvent::Finished(silkroad_protocol::battle_arena::ArenaPayout::Random {
        result: silkroad_protocol::battle_arena::BattleResult::Win, coins: 0, skill_exp: 0,
    });
    assert!(battle_events(&one).contains(&won) && !battle_events(&two).contains(&won));
    world.step(10);
    assert!(world.looks().is_empty() && world.loading(a) && world.loading(b));
    for peer in [&one, &two] {
        assert_eq!(battle_events(peer).last(), Some(&BattleArenaEvent::Left { kind: ArenaType::Random }));
    }
    assert_eq!(world.marks(a), (0xff, 0xff), "no team on the way home");
}

#[test]
fn a_far_click_and_a_lost_connection_do_not_keep_the_flag() {
    let (mut world, [a, b], [one, _two]) = World::flag_battle();
    let centre = world.objects().into_iter().find(|object| object.1 == 26788).unwrap().0;
    notices(&one);
    world.app.world_mut().write_message(FlagClick { player: a, object: centre });
    world.step(0);
    assert!(notices(&one).is_empty(), "too far away");
    world.click(b, 26788);
    world.step(5);
    assert!(world.carries(b));
    world.app.world_mut().write_message(ClientDisconnectedEvent(b));
    world.step(0);
    assert_eq!(world.app.world().get::<Position>(b).unwrap().location().region().id(), TOWN);
    world.app.world_mut().despawn(b);
    world.step(0);
    let seen = notices(&one);
    assert!(seen.contains(&BattleArenaNotice::FlagDropped), "{seen:?}");
    world.step(10);
    assert!(world.loading(a) && world.matches() == 0 && world.looks().is_empty());
}

#[test]
fn both_rules_register_together_and_play_apart() {
    let mut world = World::new("19:00:00");
    let ((a, one), (b, _two), (c, _three)) = (world.player(), world.player(), world.player());
    world.register(a, 0);
    world.register_for(b, 0, REGISTER_FLAG, vec![]);
    world.register_for(c, 0, REGISTER_FLAG, vec![]);
    world.step(600);
    assert_eq!(world.matches(), 1);
    assert!(notices(&one).contains(&BattleArenaNotice::TooFewPlayers { kind: ArenaType::Random }));
    world.step(10);
    assert!(!world.loading(a) && world.loading(b) && world.loading(c));
}

#[test]
fn a_guild_master_registers_the_chosen_members() {
    use crate::chat::guild::{Directory, Queue};
    use silkroad_protocol::local_guild::GuildState;
    let mut world = World::only("19:00:00", config::Teams::Guild);
    let players: Vec<_> = (0..5).map(|_| world.player()).collect();
    let [a, b, c, d, e] = [0, 1, 2, 3, 4].map(|index: usize| players[index].0);
    let register = |world: &mut World, player, members| world.register_for(player, 2, REGISTER_SCORE, members);
    register(&mut world, a, vec![2]);
    assert_eq!(notices(&players[0].1), [BattleArenaNotice::NoGuild]);
    let mut guilds = Directory::default();
    for (player, guild) in [(a, 7), (b, 7), (c, 8), (d, 8), (e, 7)] {
        guilds.0.insert(player, (guild, "g".into()));
    }
    let mut ranks = Queue::default();
    for (player, grade) in [(a, 3), (b, 0), (c, 3)] {
        let state = GuildState {
            rights: 0, status: String::new(), guild: 7, name: "g".into(), grade, inviter: String::new(), members: vec![],
        };
        ranks.remember(player, state);
    }
    world.app.insert_resource(guilds).insert_resource(ranks);
    register(&mut world, b, vec![1]);
    assert_eq!(notices(&players[1].1), [BattleArenaNotice::Conditions], "only the master");
    // Player 3 belongs to the other guild and 99 is not online.
    register(&mut world, a, vec![3, 99]);
    let kind = ArenaType::Guild;
    assert_eq!(notices(&players[0].1), [BattleArenaNotice::TooFewPlayers { kind }]);
    register(&mut world, a, vec![1, 2, 5]);
    register(&mut world, c, vec![3, 4]);
    let registered = BattleArenaNotice::Registration { action: BattleArenaNotice::REGISTERED, kind };
    for (_, peer) in &players {
        assert_eq!(notices(peer), [registered.clone()]);
    }
    // Whoever leaves the guild is not taken along.
    world.app.world_mut().resource_mut::<Directory>().0.remove(&e);
    world.step(0);
    assert_eq!(notices(&players[4].1), [BattleArenaNotice::EntryFailed { kind }]);
    world.step(600);
    world.step(10);
    assert!([a, b, c, d].iter().all(|&player| world.loading(player)) && !world.loading(e));
    assert_eq!(world.marks(a), world.marks(b));
    assert_ne!(world.marks(a), world.marks(c));
    world.play_out(&players[..4], ArenaType::Guild);
}

#[test]
fn hunters_fight_thieves_in_their_outfits() {
    let mut world = World::only("19:00:00", config::Teams::Job);
    let players: Vec<_> = (0..3).map(|_| world.player()).collect();
    let [a, b, c] = [0, 1, 2].map(|index: usize| players[index].0);
    world.register(a, 3);
    assert_eq!(notices(&players[0].1), [BattleArenaNotice::Conditions], "no outfit");
    for (player, outfit) in [(a, 3), (b, 2), (c, 3)] {
        let bag = crate::game::spend_item::bag(&[(8, crate::game::jobs::tests::outfit(outfit))]);
        world.app.world_mut().entity_mut(player).insert(bag);
    }
    world.register(a, 3);
    world.register(b, 3);
    world.register(c, 3);
    world.step(600);
    world.step(10);
    assert!([a, b, c].iter().all(|&player| world.loading(player)), "two against one is allowed");
    assert_eq!([a, b, c].map(|player| world.marks(player).0), [0, 1, 0]);
    world.play_out(&players, ArenaType::Job);
}

#[test]
fn the_event_registers_with_so_ok_and_takes_it_back() {
    let mut world = World::new("19:59:59");
    let (a, one) = world.player();
    let mut npcs = world.app.world_mut().query_filtered::<(Entity, &GameEntity), With<NPC>>();
    let host = npcs.iter(world.app.world()).find(|(_, npc)| npc.ref_id == SO_OK[0]).unwrap().0;
    let entry = |world: &mut World| {
        let read = move |menus: Menus| menus.menu(a, host, 1).flag_war;
        bevy::ecs::system::RunSystemOnce::run_system_once(world.app.world_mut(), read).unwrap()
    };
    world.send(a, FlagRegistration);
    assert_eq!(flag_events(&one), [FlagEvent::Notice(FlagNotice::Closed)]);
    world.app.insert_resource(Clock(at("20:00:00")));
    world.step(0);
    assert_eq!(flag_events(&one), [FlagEvent::TenMinutesLeft]);
    assert_eq!(entry(&mut world), 1);
    world.send(a, FlagRegistration);
    assert_eq!((flag_notices(&one), entry(&mut world)), (vec![FlagNotice::Registration], 2));
    // One registration at a time, also across the arenas.
    world.send(a, FlagRegistration);
    assert_eq!((flag_notices(&one), entry(&mut world)), (vec![FlagNotice::Registration], 1));
    assert!(world.app.world().resource::<Arena>().units.is_empty());
    world.app.world_mut().entity_mut(a).insert(Leveled::new(19, 19));
    world.send(a, FlagRegistration);
    assert_eq!(flag_notices(&one), [FlagNotice::Level]);
    world.app.world_mut().entity_mut(a).insert((Leveled::new(50, 50), place(TOWN, 1900.)));
    world.send(a, FlagRegistration);
    assert_eq!(flag_notices(&one), [FlagNotice::Situation], "too far away");
    world.app.world_mut().entity_mut(a).insert(place(TOWN, 510.));
    world.send(a, FlagRegistration);
    for (time, event) in [("20:05:00", FlagEvent::FiveMinutesLeft), ("20:09:00", FlagEvent::OneMinuteLeft)] {
        flag_events(&one);
        world.app.insert_resource(Clock(at(time)));
        world.step(0);
        world.step(0);
        assert_eq!(flag_events(&one), [event]);
    }
    world.app.insert_resource(Clock(at("20:10:00")));
    world.step(0);
    assert_eq!(flag_events(&one), [FlagEvent::Notice(FlagNotice::TooFewPlayers)]);
    assert!(world.matches() == 0 && !world.loading(a));
    let mut settings = world.app.world_mut().resource_mut::<GameConfig>();
    settings.systems.capture_the_flag = false;
    world.send(a, FlagRegistration);
    assert_eq!((flag_events(&one).len(), entry(&mut world)), (0, 0));
}

#[test]
fn the_event_is_played_from_the_monster_to_the_pole() {
    let (mut world, [a, b], [one, two]) = World::event();
    assert_eq!((world.marks(a), world.marks(b)), ((0xff, 0), (0xff, 1)));
    assert_eq!(world.looks(), [24136, 24138, 24141, 24143, 24144]);
    let barred = |world: &World| world.app.world().resource::<Navmesh>().doors_for_test();
    assert_eq!(barred(&world), 2);
    world.app.world_mut().resource_mut::<Messages<crate::event::SpawnMonster>>().clear();
    world.step(60);
    let ordered: Vec<_> = world.app.world_mut().resource_mut::<Messages<crate::event::SpawnMonster>>().drain().collect();
    let each = maps::CAVE.flag.as_ref().unwrap().guards[0].len();
    assert_eq!(ordered.len(), 2 * each);
    assert!(ordered.iter().all(|monster| monster.ref_id == 24345), "the level closest to 50");
    assert!(world.opposed(a, b));
    // The last guard of the red key.
    let by = ordered[0].spawner.unwrap();
    let identity = GameEntity { unique_id: 900, ref_id: 24345 };
    let guard = world.app.world_mut().spawn((identity, by, Health::new(1), ordered[0].beside.unwrap())).id();
    world.die(guard, a);
    assert!(world.looks().contains(&24135), "the key lies there");
    flag_notices(&one);
    flag_notices(&two);
    world.click(b, 24135);
    assert!(world.looks().contains(&24135), "not their key");
    world.click(a, 24144);
    assert_eq!(flag_notices(&one), [FlagNotice::DoorLocked]);
    world.click(a, 24135);
    assert_eq!(flag_notices(&one), [FlagNotice::KeyTaken { player: 1, team: 0, name: "p1".into() }]);
    assert_eq!((world.looks(), barred(&world)), (vec![24136, 24138, 24141, 24143], 1));
    world.click(a, 24141);
    world.step(5);
    assert!(world.carries(a));
    world.click(a, 24138);
    world.step(5);
    assert_eq!(world.looks(), [24136, 24139, 24140, 24143]);
    world.step(20 * 60);
    assert!(flag_notices(&one).contains(&FlagNotice::Won) && flag_notices(&two).contains(&FlagNotice::Lost));
    assert!(!world.opposed(a, b));
    world.step(60);
    assert!(world.loading(a) && world.loading(b));
    assert!(flag_events(&one) == [FlagEvent::HideTimer] && flag_events(&two) == [FlagEvent::HideTimer]);
    assert!(world.app.world().get_entity(guard).is_err() && world.looks().is_empty());
    world.step(0);
    assert_eq!(barred(&world), 0);
}

#[test]
fn a_player_who_is_lost_in_the_event_ends_it_and_keeps_their_old_place() {
    let (mut world, [a, b], [one, _two]) = World::event();
    world.step(60);
    world.die(b, a);
    world.app.world_mut().write_message(ClientDisconnectedEvent(b));
    world.step(0);
    let left = world.app.world().entity(b);
    assert_eq!(left.get::<Position>().unwrap().location().region().id(), TOWN);
    assert_eq!(left.get::<Health>().unwrap().current_health, 100);
    world.app.world_mut().despawn(b);
    world.step(0);
    assert!(flag_notices(&one).contains(&FlagNotice::Won));
    world.step(60);
    assert!(world.loading(a) && world.matches() == 0);
}

#[test]
fn whoever_leaves_the_event_early_takes_no_timer_along() {
    let (mut world, [a, b], [one, two]) = World::event();
    world.step(60);
    let timer = FlagEvent::Notice(FlagNotice::Timer { elapsed_ms: 0 });
    assert!(flag_events(&two).contains(&timer) && flag_events(&one).contains(&timer));
    world.arrive(b, TOWN);
    world.step(0);
    assert_eq!(flag_events(&two), [FlagEvent::HideTimer]);
    assert!(world.app.world().get::<Contestant>(b).is_none());
    assert!(flag_notices(&one).contains(&FlagNotice::Won));
    world.step(60);
    assert!(world.loading(a));
}

#[test]
fn styria_requires_ten_per_side_and_a_solo_job_registration() {
    for thieves in [9, 10] {
        let mut world = World::new("12:30:00");
        {
            let mut config = world.app.world_mut().resource_mut::<GameConfig>();
            config.systems.jobs = true;
            config.arena.styria = crate::game::events::schedule::Schedule::daily("12:30", "13:30");
        }
        world.step(0);
        let players: Vec<_> = (0..10 + thieves).map(|_| world.player()).collect();
        let a = players[0].0;
        world.register_for(a, 5, 4, vec![]);
        assert_eq!(notices(&players[0].1), [BattleArenaNotice::Level]);
        world.app.world_mut().entity_mut(a).insert(Leveled::new(70, 70));
        world.register_for(a, 5, 4, vec![]);
        assert_eq!(notices(&players[0].1), [BattleArenaNotice::Conditions]);
        world.app.insert_resource(Parties::for_test(&[a, players[1].0], 0));
        world.register_for(a, 5, 4, vec![]);
        assert_eq!(notices(&players[0].1), [BattleArenaNotice::Party]);
        world.app.insert_resource(Parties::default());
        for (i, (player, _)) in players.iter().enumerate() {
            let outfit = if i < 10 { 3 } else { 2 };
            let bag = crate::game::spend_item::bag(&[(8, crate::game::jobs::tests::outfit(outfit))]);
            world
                .app
                .world_mut()
                .entity_mut(*player)
                .insert((bag, Leveled::new(70, 70)));
            world.register_for(*player, 5, 4, vec![]);
        }
        assert_eq!(world.app.world().resource::<Arena>().units.len(), 10 + thieves);
        world.app.insert_resource(Clock(at("13:30:00")));
        world.step(3599);
        assert_eq!(world.matches(), 0);
        world.step(1);
        assert_eq!(world.matches(), usize::from(thieves == 10));
        if thieves == 10 {
            world.step(10);
            assert!(players.iter().all(|(e, _)| world.loading(*e)));
            for (i, (e, _)) in players.iter().enumerate() {
                world.arrive(*e, if i < 10 { 32242 } else { 31985 });
            }
            world.step(60);
            assert!(world.opposed(a, players[10].0));
            world.step(1);
            let chest = world.objects().into_iter().find(|o| o.1 == 40460).unwrap().0;
            let pos = *world.app.world().get::<Position>(chest).unwrap();
            world.app.world_mut().entity_mut(a).insert(pos);
            world.app.world_mut().write_message(FlagClick {
                player: a,
                object: chest,
            });
            world.step(0);
            world.step(5);
            assert_eq!(
                world.app.world().resource::<Arena>().matches[0]
                    .member(a)
                    .unwrap()
                    .score,
                200
            );
            world.die(players[10].0, a);
            assert_eq!(
                world.app.world().resource::<Arena>().matches[0]
                    .member(a)
                    .unwrap()
                    .score,
                220
            );
            world.step(1194);
            for (i, (p, _)) in players.iter().enumerate() {
                let prize = world.app.world().get::<styria::Prize>(*p).unwrap();
                assert_eq!(
                    prize.outcome,
                    if i < 10 {
                        matches::Outcome::Win
                    } else {
                        matches::Outcome::Loss
                    }
                );
            }
        }
    }
}

#[test]
fn custom_styria_limits_apply_per_faction() {
    let mut world = World::new("12:30:00");
    world.app.world_mut().resource_mut::<GameConfig>().systems.jobs = true;
    let row = serde_json::json!({"source":"custom","days":127,"start":750,"every":1,"runs":1,"signup":5,"minutes":7,"min":2,"max":2,"level":70,"group":1,"wait":0,"rules":3});
    world
        .app
        .world_mut()
        .resource_mut::<Arena>()
        .control
        .override_test(4, row);
    world.step(0);
    let players: Vec<_> = (0..6).map(|_| world.player()).collect();
    for (i, (player, _)) in players.iter().enumerate() {
        let job = crate::game::jobs::tests::outfit(if i < 3 { 3 } else { 2 });
        let bag = crate::game::spend_item::bag(&[(8, job)]);
        world
            .app
            .world_mut()
            .entity_mut(*player)
            .insert((bag, Leveled::new(70, 70)));
        world.register_for(*player, 5, 4, vec![]);
    }
    assert_eq!(world.app.world().resource::<Arena>().units.len(), 4);
    world.app.insert_resource(Clock(at("12:35:00")));
    world.step(300);
    assert_eq!(world.matches(), 1);
}

#[test]
fn admin_limits_change_registration_and_matchmaking() {
    let mut world = World::new("12:30:00");
    let row = serde_json::json!({"source":"custom","days":127,"start":750,"every":60,"runs":1,"signup":5,"minutes":7,"min":2,"max":2,"level":51,"group":1,"wait":0,"rules":1});
    world
        .app
        .world_mut()
        .resource_mut::<Arena>()
        .control
        .override_test(0, row);
    world.step(0);
    let players: Vec<_> = (0..6).map(|_| world.player()).collect();
    world.register_for(players[0].0, 0, 1, vec![]);
    assert_eq!(notices(&players[0].1), [BattleArenaNotice::Level]);
    for (p, _) in players.iter() {
        world.app.world_mut().entity_mut(*p).insert(Leveled::new(55, 55));
        world.register_for(*p, 0, 1, vec![]);
    }
    world.app.insert_resource(Clock(at("12:35:00")));
    world.step(300);
    let arena = world.app.world().resource::<Arena>();
    assert_eq!(arena.matches.len(), 1);
    assert_eq!(arena.matches[0].members.len(), 4);
    assert_eq!(arena.matches[0].policy.unwrap().minutes, 7);
}
