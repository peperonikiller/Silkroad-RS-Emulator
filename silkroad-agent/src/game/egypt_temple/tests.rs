use super::gates::{Admitted, Arrived, Crowds, Portal};
use super::season::Season;
use super::store::{winner, Decision, Snapshot};
use super::*;
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, PerformingSkill, SkillParameter, SkillTarget};
use crate::chat::fixture::{join, received};
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::Player;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, Health};
use crate::event::EntityDeath;
use crate::ext::{DbPool, EntityIdPool, Navmesh};
use crate::game::contest::{ContestKind, Contests, Side};
use crate::game::instance::Warded;
use crate::game::recovery::Recovery;
use crate::game::status::tests::dummy_skill;
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use chrono::{NaiveDate, NaiveDateTime};
use silkroad_game_base::SpawningState;
use silkroad_data::skilldata::SkillType;
use silkroad_navmesh::dungeon::DungeonMesh;
use silkroad_protocol::egypt_temple::*;
use silkroad_protocol::world::{GameNotification, GateTravelResult, GateTravelTarget};
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

const HUNTER: u8 = 3;
const THIEF: u8 = 2;

fn at(hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 26).unwrap().and_hms_opt(hour, minute, 0).unwrap()
}

/// Flat ground around every place that somebody can come to.
fn floors() -> GlobalNavmesh {
    let mut around = std::collections::BTreeMap::<u16, Vec<_>>::new();
    let spots = SHRINES.iter().flat_map(|shrine| [shrine.gate, shrine.arrival, shrine.way_out, shrine.outside]);
    for (region, [x, y, z]) in spots.chain(SENT_AWAY.map(|(_, spot)| spot)) {
        around.entry(region).or_default().push(([x - 30., z - 30.], [x + 30., z + 30.], y));
    }
    let mut mesh = GlobalNavmesh::default();
    for (region, floors) in around {
        mesh.insert_dungeon(region.into(), DungeonMesh::flat(&floors, &[]));
    }
    mesh
}

/// The pool points at a closed port.
struct Game {
    app: App,
    next: u32,
    _runtime: Arc<Runtime>,
}

impl Game {
    fn new(on: bool) -> Self {
        Self::on(on, floors())
    }

    fn on(on: bool, mesh: GlobalNavmesh) -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(100))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut config = GameConfig { client_timeout: 30, max_level: 110, ..default() };
        (config.systems.egypt_temple, config.systems.jobs) = (on, true);
        let mut app = App::new();
        app.insert_resource(config)
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(ServerId(1))
            .insert_resource(Navmesh::from(mesh))
            .init_resource::<EntityIdPool>()
            .init_resource::<EntityLookup>()
            .init_resource::<Time<Real>>();
        #[cfg(feature = "riding-horses")]
        app.init_resource::<crate::game::mounts::Rides>();
        install(&mut app);
        let mut game = Self { app, next: 100, _runtime: runtime.clone() };
        game.set(at(12, 0), Snapshot::default());
        drop(guard);
        game.app.update();
        game
    }

    fn set(&mut self, now: NaiveDateTime, known: Snapshot) {
        let mut season = self.app.world_mut().resource_mut::<Season>();
        (season.clock, season.known) = (Some(now), Some(known));
    }

    fn clock(&mut self, now: NaiveDateTime) {
        self.app.world_mut().resource_mut::<Season>().clock = Some(now);
        self.app.update();
    }

    fn wait(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
        self.app.update();
    }

    fn join(&mut self, suit: Option<u8>, level: u8, spot: Spot) -> (Entity, DetachedPeer) {
        self.next += 1;
        let id = self.next;
        let (player, peer) = join(&mut self.app, id, &format!("P{id}"));
        let world = self.app.world_mut();
        world.entity_mut(player).insert((
            (Health::new(100), position(spot), Leveled::new(level, level), PlayerInventory::for_test(49)),
            (GameEntity { unique_id: id, ref_id: 1907 }, Visibility::with_radius(100.0), GoalTracker::default()),
            (AgentStateQueue::default(), Contests::default()),
        ));
        // Without client data nobody knows a return point, so whoever has no outfit is a game master.
        world.get_mut::<Player>(player).unwrap().character.gm = suit.is_none();
        if let Some(kind) = suit {
            crate::game::jobs::dress_for_test(world, player, kind);
            world.get_mut::<Player>(player).unwrap().user.job = if kind == HUNTER { 1 } else { 2 };
            let side = Side { kind: ContestKind::Job, id: 0, side: kind.into() };
            world.get_mut::<Contests>(player).unwrap().join(side);
        }
        (player, peer)
    }

    fn portal(&mut self, shrine: usize, inward: bool) -> (Entity, u32) {
        let mut portals = self.app.world_mut().query::<(Entity, &GameEntity, &Portal)>();
        let found = portals.iter(self.app.world()).find(|(_, _, portal)| portal.is(&SHRINES[shrine], inward));
        let (entity, object, _) = found.expect("a portal");
        let id = object.unique_id;
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(id, entity);
        (entity, id)
    }

    fn click(&mut self, player: Entity, shrine: usize, inward: bool) {
        let (_, unique_id) = self.portal(shrine, inward);
        let travel = GateTravel { unique_id, target: GateTravelTarget::Instance(0) };
        self.app.world_mut().write_message(PlayerInputEvent::new(player, travel));
    }

    /// The code of the refusal, or where the player goes.
    fn enter(&mut self, player: Entity, peer: &DetachedPeer, shrine: usize, inward: bool) -> Result<u16, u16> {
        self.click(player, shrine, inward);
        self.app.update();
        match received::<GateTravelResult>(peer)[..] {
            [GateTravelResult::Success] => Ok(self.goes(player).expect("a destination")),
            [GateTravelResult::Failure { code }] => Err(code),
            ref other => panic!("{other:?}"),
        }
    }

    fn goes(&self, player: Entity) -> Option<u16> {
        let recovery = self.app.world().get::<Recovery>(player)?;
        Some(recovery.destination()?.position().region().id())
    }

    fn arrive(&mut self, player: Entity) {
        let destination = self.app.world().get::<Recovery>(player).and_then(Recovery::destination).unwrap();
        self.app.world_mut().entity_mut(player).remove::<Recovery>().insert(destination);
        self.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Finished;
        self.app.update();
    }
}

/// Hunters may enter Anubis and Isis today from 15:30 to 17:00.
fn hunters_won() -> Snapshot {
    let decision = Decision { start: at(15, 0), entrants: TempleUnion::Hunters };
    Snapshot { periods: [Some(decision), None], ..default() }
}

#[test]
fn a_tie_opens_the_first_shrines_and_closes_the_others() {
    for group in [0, 1] {
        assert_eq!(winner(group, (2, 1)), TempleUnion::Hunters);
        assert_eq!(winner(group, (1, 2)), TempleUnion::Thieves);
    }
    assert_eq!((winner(0, (5, 5)), winner(1, (5, 5))), (TempleUnion::Everybody, TempleUnion::Nobody));
}

#[test]
fn a_shrine_asks_for_suit_level_and_right() {
    let mut game = Game::new(true);
    game.set(at(15, 40), hunters_won());
    let gate = |shrine: usize| SHRINES[shrine].gate;
    let mut ask = |suit, level, shrine: usize, spot| {
        let (player, peer) = game.join(suit, level, spot);
        game.enter(player, &peer, shrine, true)
    };
    // Selkis is open to both unions, Anubis only to the one that won.
    assert_eq!(ask(Some(HUNTER), 105, 0, gate(0)), Ok(0x800A));
    assert_eq!(ask(Some(THIEF), 105, 1, gate(1)), Ok(0x800B));
    assert_eq!(ask(Some(HUNTER), 105, 2, gate(2)), Ok(0x800C));
    assert_eq!(ask(Some(THIEF), 105, 2, gate(2)), Err(0x1c2f));
    assert_eq!(ask(Some(HUNTER), 105, 4, gate(4)), Err(0x1c2f), "Haroeris has no period yet");
    assert_eq!(ask(Some(HUNTER), 104, 0, gate(0)), Err(0x1c2c));
    assert_eq!(ask(None, 105, 0, gate(0)), Err(0x1c2e));
    assert_eq!(ask(Some(HUNTER), 105, 0, gate(1)), Err(4));
}

#[test]
fn the_gates_open_late_and_close_with_the_period() {
    let mut game = Game::new(true);
    for (time, open) in [((15, 29), false), ((15, 30), true), ((16, 59), true), ((17, 0), false), ((21, 40), false)] {
        game.set(at(time.0, time.1), hunters_won());
        let (player, peer) = game.join(Some(HUNTER), 110, SHRINES[3].gate);
        assert_eq!(game.enter(player, &peer, 3, true).is_ok(), open, "{time:?}");
        game.app.world_mut().despawn(player);
    }
    // Yesterday's decision says nothing about today.
    let old = Decision { start: at(15, 0) - chrono::Duration::days(1), entrants: TempleUnion::Everybody };
    game.set(at(15, 40), Snapshot { periods: [Some(old), None], ..default() });
    let (player, peer) = game.join(Some(HUNTER), 110, SHRINES[3].gate);
    assert_eq!(game.enter(player, &peer, 3, true), Err(0x1c2f));
}

#[test]
fn a_second_request_changes_nothing_and_a_full_shrine_refuses() {
    let mut game = Game::new(true);
    let decision = Decision { start: at(17, 0), entrants: TempleUnion::Everybody };
    game.set(at(18, 0), Snapshot { periods: [None, Some(decision)], ..default() });
    let (player, peer) = game.join(Some(HUNTER), 110, SHRINES[5].gate);
    game.app.update();
    game.click(player, 5, true);
    game.click(player, 5, true);
    game.app.update();
    assert_eq!(received::<GateTravelResult>(&peer), [GateTravelResult::Success]);
    // Whoever is still loading takes a place too.
    assert_eq!(game.app.world().resource::<Crowds>().inside[5], 1);
    game.wait(1);
    let (portal, _) = game.portal(5, true);
    assert_eq!(game.app.world().get::<Board>(portal).unwrap().places, Some((1, 32)));
    for _ in 1..32 {
        game.join(Some(THIEF), 110, SHRINES[5].arrival);
    }
    game.app.update();
    let (late, peer) = game.join(Some(HUNTER), 110, SHRINES[5].gate);
    assert_eq!(game.enter(late, &peer, 5, true), Err(0x1c25));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_end_of_the_period_empties_the_shrine() {
    let mut game = Game::on(true, real_data().1);
    game.set(at(16, 58), hunters_won());
    let (guest, peer) = game.join(Some(HUNTER), 110, SHRINES[2].arrival);
    let (dead, _b) = game.join(Some(HUNTER), 110, SHRINES[2].arrival);
    let (selkis, _c) = game.join(Some(THIEF), 110, SHRINES[0].arrival);
    game.app.world_mut().get_mut::<Health>(dead).unwrap().current_health = 0;
    game.app.update();
    assert!(game.app.world().get::<Admitted>(guest).is_some() && game.goes(guest).is_none());
    game.clock(at(16, 59));
    let warnings = received::<GameNotification>(&peer);
    assert!(warnings.iter().any(|w| matches!(w, GameNotification::DungeonCloses { minutes: 1 })), "{warnings:?}");
    game.clock(at(17, 0));
    let town = crate::game::recovery::player_return_point(silkroad_game_base::Race::Chinese, None, game.app.world().resource()).unwrap();
    let town = Some(town.position().region().id());
    assert_eq!((game.goes(guest), game.goes(dead), game.goes(selkis)), (town, town, None));
    assert!(game.app.world().get::<Recovery>(dead).unwrap().revives_for_test());
    // Whoever takes off the outfit has to go, also where everybody may enter.
    let (undressed, _f) = game.join(None, 110, SHRINES[0].arrival);
    game.app.world_mut().get_mut::<Player>(undressed).unwrap().character.gm = false;
    game.app.update();
    assert_eq!(game.goes(undressed), town);
    // Somebody who logs in there later goes to the place of the client's data.
    let (hunter, _d) = game.join(Some(HUNTER), 110, SHRINES[2].arrival);
    let (thief, _e) = game.join(Some(THIEF), 110, SHRINES[3].arrival);
    game.app.update();
    assert_eq!((game.goes(hunter), game.goes(thief)), (Some(22347), Some(21067)));
}

#[test]
fn nobody_is_sent_away_before_the_periods_are_known() {
    let mut game = Game::new(true);
    let mut season = game.app.world_mut().resource_mut::<Season>();
    (season.clock, season.known) = (Some(at(16, 0)), None);
    let (guest, _peer) = game.join(Some(HUNTER), 110, SHRINES[2].arrival);
    game.app.update();
    assert_eq!(game.goes(guest), None);
    // The clock was set back into the same period: the decision still counts.
    game.set(at(15, 31), hunters_won());
    game.app.update();
    assert_eq!(game.goes(guest), None);
}

#[test]
fn the_way_out_is_always_open() {
    let mut game = Game::new(true);
    game.set(at(16, 0), hunters_won());
    let (player, peer) = game.join(Some(HUNTER), 110, SHRINES[2].way_out);
    assert_eq!(game.enter(player, &peer, 2, false), Ok(TEMPLE));
    game.arrive(player);
    assert!(game.app.world().get::<Admitted>(player).is_none());
}

fn strike(target: Entity) -> PerformingSkill {
    let skill = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![])));
    PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(target), skill))
}

#[test]
fn newcomers_are_safe_until_they_fight() {
    let mut game = Game::new(true);
    let (idle, _a) = game.join(Some(HUNTER), 110, SHRINES[0].outside);
    let (fighter, _b) = game.join(Some(THIEF), 110, SHRINES[0].outside);
    game.app.update();
    let warded = |game: &Game, player| game.app.world().get::<Warded>(player).is_some();
    assert!(warded(&game, idle) && warded(&game, fighter));
    game.app.world_mut().entity_mut(fighter).insert(strike(idle));
    game.wait(1);
    assert!(warded(&game, idle) && !warded(&game, fighter));
    game.wait(14);
    game.app.world_mut().entity_mut(fighter).remove::<PerformingSkill>();
    game.wait(1);
    assert!(!warded(&game, idle) && !warded(&game, fighter));
    assert!(game.app.world().get::<Arrived>(idle).is_some());
}

#[test]
fn neither_union_may_outnumber_the_other() {
    let crowd = |hunters, thieves| Crowds { unions: (hunters, thieves), ..default() };
    assert!(!crowd(29, 0).unbalanced(JobType::Hunter), "from 30 players on");
    assert!(crowd(30, 0).unbalanced(JobType::Hunter) && !crowd(30, 0).unbalanced(JobType::Thief));
    // 21 of 30 and 22 of 31: 70 and 71 percent.
    assert!(!crowd(20, 10).unbalanced(JobType::Hunter));
    assert!(crowd(21, 9).unbalanced(JobType::Hunter));
}

#[test]
fn the_opening_is_told_once_to_those_who_may_come() {
    let mut game = Game::new(true);
    game.set(at(15, 24), hunters_won());
    let (_, peer) = game.join(None, 105, (25000, [100., 0., 100.]));
    let (_, low) = game.join(None, 104, (25000, [100., 0., 100.]));
    game.app.update();
    for minute in 25..=32 {
        game.clock(at(15, minute));
        game.app.update();
    }
    let news = received::<GameNotification>(&peer);
    assert_eq!(news.len(), 3, "{news:?}");
    assert!(matches!(news[0], GameNotification::ShrineOpensIn { shrines: 0, minutes: 5 }));
    assert!(matches!(news[1], GameNotification::ShrineOpensIn { shrines: 0, minutes: 1 }));
    let GameNotification::ShrineOpen { shrines: 0, entrants: TempleUnion::Hunters, times: Some(times) } = news[2] else {
        panic!("{news:?}")
    };
    assert_eq!((times.collected_until.hour, times.opens.hour, times.opens.minute), (21, 21, 30));
    assert!(received::<GameNotification>(&low).is_empty());
    // A clock that jumps tells nothing.
    game.clock(at(14, 0));
    game.clock(at(15, 31));
    assert!(received::<GameNotification>(&peer).is_empty());
}

#[test]
fn the_points_window_checks_membership_and_agent_through_packet_input() {
    let mut game = Game::new(true);
    game.app.add_message::<crate::event::ClientDisconnectedEvent>()
        .add_systems(First, crate::input::read_packets);
    let registry = crate::net::agent_packet_registry();
    let send = |peer: &DetachedPeer, opcode, bytes: &[u8]| {
        let (read, packet) = registry.decode(opcode, bytes, &Default::default()).unwrap();
        assert_eq!(read, bytes.len());
        assert!(peer.push(packet));
    };
    let known = Snapshot { points: [(300, 100), (0, 7)], ..hunters_won() };
    game.set(at(15, 10), known);
    let place = SHRINES[0].outside;
    for (unique_id, ref_id) in [(1, 26770), (2, 26769), (3, 26773), (4, 26760)] {
        let npc = NPC { raw_heading: 0, menu: crate::comp::npc::NpcMenu::Standard, option_mask: 0, travel: None };
        let entity = game.app.world_mut().spawn((GameEntity { unique_id, ref_id }, position(place), npc)).id();
        game.app.world_mut().resource_mut::<EntityLookup>().add_entity(unique_id, entity);
    }
    game.app.update();
    let mut npcs = game.app.world_mut().query::<(&GameEntity, &NPC)>();
    for (object, npc) in npcs.iter(game.app.world()) {
        assert_eq!(npc.option_mask == 1 << 0x3c, object.ref_id != 26760, "{}", object.ref_id);
    }
    let (hunter, peer) = game.join(Some(HUNTER), 110, place);
    let (nobody, stranger) = game.join(None, 110, place);
    for player in [hunter, nobody] {
        game.app.world_mut().entity_mut(player).insert(crate::comp::net::LastAction(std::time::Instant::now()));
    }
    let mut ask = |peer: &DetachedPeer, bytes: &[u8]| {
        send(peer, 0x74df, bytes);
        game.app.update();
        let replies = received::<TemplePointsReply>(peer);
        assert_eq!(replies.len(), 1);
        replies[0]
    };
    let npc = |id| [0, id, 0, 0, 0];
    let refused = TemplePointsReply::Failure { reason: 1 };
    for id in [2, 4, 99] {
        assert_eq!(ask(&peer, &npc(id)), refused, "{id}");
    }
    assert_eq!(ask(&stranger, &npc(3)), refused);
    assert_eq!(ask(&stranger, &[1]), refused);
    for request in [&npc(1)[..], &npc(3)[..], &[1]] {
        let TemplePointsReply::Standings { anubis, haroeris } = ask(&peer, request) else { panic!() };
        assert_eq!((anubis.hunters, anubis.thieves, haroeris.thieves), (300, 100, 7));
        assert_eq!((anubis.entrants, haroeris.entrants), (TempleUnion::Hunters, TempleUnion::Nobody));
        // The gates of the period that runs open at half past three.
        assert_eq!((anubis.opens.hour, anubis.opens.minute, anubis.collected_until.hour), (15, 30, 21));
        assert_eq!((haroeris.opens.hour, haroeris.collected_until.hour), (17, 17));
    }
    for _ in 0..2 {
        send(&peer, 0x74e0, &[]);
        send(&stranger, 0x74e0, &[]);
        game.app.update();
        assert_eq!(received::<TemplePointsUpdate>(&peer), [TemplePointsUpdate { anubis: (300, 100), haroeris: (0, 7) }]);
        assert!(received::<TemplePointsUpdate>(&stranger).is_empty());
    }
    game.app.world_mut().get_mut::<Player>(hunter).unwrap().character.state = SpawningState::Loading;
    send(&peer, 0x74df, &[1]);
    send(&peer, 0x74e0, &[]);
    game.app.update();
    assert!(peer.sent().is_none());
}

#[test]
fn only_a_real_victory_in_the_temple_counts() {
    let mut game = Game::new(true);
    let inside = SHRINES[0].arrival;
    let (hunter, _a) = game.join(Some(HUNTER), 110, inside);
    let fight = |game: &mut Game, suit, level, spot, account: Option<i32>| {
        let (loser, _peer) = game.join(suit, level, spot);
        let world = game.app.world_mut();
        if let Some(account) = account {
            world.get_mut::<Player>(loser).unwrap().user.id = account;
        }
        world.get_mut::<Health>(loser).unwrap().current_health = 0;
        let reference = |world: &World, player| EntityReference(player, *world.get::<GameEntity>(player).unwrap());
        let (died, killer) = (reference(world, loser), Some(reference(world, hunter)));
        world.resource_mut::<Messages<TempleKill>>().clear();
        world.write_message(EntityDeath { died, killer });
        game.app.update();
        let counted = game.app.world_mut().resource_mut::<Messages<TempleKill>>().drain().count();
        game.app.world_mut().despawn(loser);
        counted
    };
    assert_eq!(fight(&mut game, Some(THIEF), 105, inside, Some(900)), 1);
    assert_eq!(fight(&mut game, Some(THIEF), 105, inside, Some(900)), 0, "the same account");
    assert_eq!(fight(&mut game, Some(THIEF), 105, inside, Some(901)), 1);
    assert_eq!(fight(&mut game, Some(THIEF), 104, inside, None), 0);
    assert_eq!(fight(&mut game, Some(HUNTER), 105, inside, None), 0);
    assert_eq!(fight(&mut game, None, 105, inside, None), 0);
    assert_eq!(fight(&mut game, Some(THIEF), 105, (25000, [100., 0., 100.]), None), 0, "outside");
    let own = game.app.world().get::<Player>(hunter).unwrap().user.id;
    assert_eq!(fight(&mut game, Some(THIEF), 105, inside, Some(own)), 0, "the same owner");
    game.wait(3600);
    assert_eq!(fight(&mut game, Some(THIEF), 105, inside, Some(900)), 1);
}

#[test]
fn without_the_switch_nobody_stays_and_nothing_opens() {
    let mut game = Game::new(false);
    assert_eq!(game.app.world_mut().query::<&Portal>().iter(game.app.world()).count(), 0);
    let (guest, _peer) = game.join(Some(HUNTER), 110, SHRINES[0].arrival);
    let (visitor, icon) = game.join(Some(HUNTER), 110, SHRINES[0].outside);
    game.app.update();
    assert_eq!((game.goes(guest), game.goes(visitor)), (Some(22347), None));
    assert!(received::<TemplePointsIcon>(&icon).is_empty());
}

#[test]
fn the_icon_follows_the_temple() {
    let mut game = Game::new(true);
    let (player, peer) = game.join(Some(HUNTER), 110, SHRINES[0].outside);
    game.app.update();
    game.app.update();
    assert_eq!(received::<TemplePointsIcon>(&peer), [TemplePointsIcon { shown: true }]);
    *game.app.world_mut().get_mut::<Position>(player).unwrap() = position((25000, [100., 0., 100.]));
    game.app.update();
    assert_eq!(received::<TemplePointsIcon>(&peer), [TemplePointsIcon { shown: false }]);
}

fn read(text: &str) -> TempleConfig {
    let file = config::File::from_str(text, config::FileFormat::Toml);
    config::Config::builder().add_source(file).build().unwrap().try_deserialize().unwrap()
}

#[test]
fn the_template_shows_the_defaults() {
    let template = include_str!("../../../../config-templates/agent_server.toml").replace('\r', "");
    let (_, example) = template.split_once("# [game.egypt-temple]\n").unwrap();
    let lines = example.lines().take_while(|line| line.starts_with("# ")).filter(|line| !line.contains("haroeris-place"));
    let text: String = lines.map(|line| format!("{}\n", &line[2..])).collect();
    assert_eq!(format!("{:?}", read(&text)), format!("{:?}", TempleConfig::default()));
}

#[test]
fn the_configuration_names_times_and_a_place_for_haroeris() {
    let config = read(
        "anubis = [{ days = [\"monday\"], from = \"10:00\", to = \"11:00\" }]\ngates-open-minutes = 5\nharoeris-place = [1.0, 2.0, 3.0]",
    );
    assert!(config.schedule(0).current(at(10, 30)).is_none(), "a Saturday");
    assert_eq!(config.haroeris_row().unwrap(), "26681\t32782\t1\t2\t3\t10800\t10800");
    assert!(config.schedule(1).current(at(18, 0)).is_some());
    let built = TempleConfig::default();
    assert_eq!(built.haroeris_row(), None, "the row of the table counts");
    let place = built.haroeris_spawn().unwrap();
    assert_eq!((place.npc_id, place.region), (HAROERIS, HAROERIS_REGION));
    assert!([15, 16, 21, 22].iter().all(|&hour| built.schedule(0).current(at(hour, 0)).is_some()));
    assert!([17, 18, 22, 23].iter().all(|&hour| built.schedule(1).current(at(hour, 0)).is_some()));
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn a_period_is_decided_once() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql("CREATE SCHEMA temple_test; SET LOCAL search_path TO temple_test;").execute(&mut *tx).await?;
    sqlx::raw_sql(include_str!("../../../../migrations/20261231200000_egypt_temple.sql")).execute(&mut *tx).await?;
    // Nobody has points yet: a tie.
    store::decide(&mut tx, 1, 0, at(15, 0)).await?;
    store::decide(&mut tx, 1, 1, at(17, 0)).await?;
    let first = store::load(&mut tx, 1).await?;
    assert_eq!(first.periods[0], Some(Decision { start: at(15, 0), entrants: TempleUnion::Everybody }));
    assert_eq!(first.periods[1], Some(Decision { start: at(17, 0), entrants: TempleUnion::Nobody }));
    sqlx::query("UPDATE local_temple_points SET points = 500 WHERE shrine_group = 0 AND union_id = 2").execute(&mut *tx).await?;
    // A restart in the same period, and another server.
    store::decide(&mut tx, 1, 0, at(15, 0)).await?;
    store::decide(&mut tx, 2, 0, at(21, 0)).await?;
    // The clock was set back into an earlier period.
    store::decide(&mut tx, 1, 0, at(9, 0)).await?;
    let same = store::load(&mut tx, 1).await?;
    assert_eq!((same.points[0], same.periods), ((0, 500), first.periods));
    store::decide(&mut tx, 1, 0, at(21, 0)).await?;
    let next = store::load(&mut tx, 1).await?;
    assert_eq!(next.points[0], (0, 0));
    assert_eq!(next.periods[0], Some(Decision { start: at(21, 0), entrants: TempleUnion::Thieves }));
    tx.rollback().await
}

fn real_data() -> (pk2_sync::sync::readonly::Pk2<std::fs::File>, GlobalNavmesh) {
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    crate::world::WorldData::load_data_from(&media).unwrap();
    crate::game::caves::load(&media).unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap();
    (media, mesh)
}

/// The places of the client data, with the real floors.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_real_temple_has_floors_gods_and_quests() {
    use crate::game::quest::StarterQuests;
    let (media, mesh) = real_data();
    let mut npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let offered = |npcs: &NpcPositionList, mesh: &GlobalNavmesh| StarterQuests::from_world(npcs, mesh, true).offered(110);
    let without = offered(&npcs, &mesh);
    place_haroeris(&GameConfig::default(), &mut npcs, &mesh);
    let quests = offered(&npcs, &mesh);
    assert_eq!(quests.difference(&without).copied().collect::<Vec<_>>(), [556]);
    let temple: Vec<u32> = (552..=558).chain(613..=641).filter(|id| quests.contains(id)).collect();
    let expected: Vec<u32> = (552..=558).chain(613..=617).chain(619..=623).chain(631..=635).chain(637..=641).collect();
    assert_eq!(temple, expected);

    let navmesh = Navmesh::from(mesh);
    for shrine in &SHRINES {
        for spot in [shrine.gate, shrine.arrival, shrine.way_out, shrine.outside] {
            let floor = navmesh.dungeon_floor(position(spot).position());
            assert!(floor.is_some_and(|y| (y - spot.1[1]).abs() < 40.), "{} {spot:?} {floor:?}", shrine.name);
        }
        let monsters = npcs.iter().filter(|npc| npc.region == shrine.region).count();
        println!("{} has {monsters} places of monsters", shrine.name);
    }
    for (_, spot) in SENT_AWAY {
        assert!(navmesh.has_region(spot.0.into()));
    }
}

/// How near somebody on foot comes to each of these places.
fn nearest(navmesh: &Navmesh, start: Spot, goals: &[Spot]) -> Vec<f32> {
    const STEP: f32 = 20.;
    let origin = position(start).location().0;
    let tile = |at: &Position| {
        let step = |value: f32| (value / STEP).round() as i32;
        let here = at.position().0;
        (step(here.x - origin.x), step(here.z - origin.y), (here.y / 40.).round() as i32)
    };
    let goals: Vec<Position> = goals.iter().map(|goal| position(*goal)).collect();
    let mut best = vec![f32::INFINITY; goals.len()];
    let start = position(start);
    let start = Position::new(start.location().with_y(navmesh.dungeon_floor(start.position()).unwrap()), start.rotation());
    let (mut seen, mut open) = (std::collections::HashSet::from([tile(&start)]), std::collections::VecDeque::from([start]));
    while let Some(here) = open.pop_front() {
        for (goal, best) in goals.iter().zip(&mut best) {
            *best = best.min(here.gap_to(goal).sqrt());
        }
        for (dx, dz) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let next = silkroad_game_base::GlobalLocation(here.location().0 + cgmath::Vector2::new(dx, dz) * STEP);
            let Some(y) = navmesh.walk(&here, next, |_| true) else { continue };
            let there = Position::new(next.with_y(y), here.rotation());
            if seen.insert(tile(&there)) {
                open.push_back(there);
            }
        }
    }
    best
}

/// Everybody who comes in can walk to the god, to the next shrine and out again.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn every_way_through_the_temple_can_be_walked() {
    let navmesh = Navmesh::from(real_data().1);
    let row = |line: &'static str| -> Option<Spot> {
        let row: Vec<&str> = line.split('\t').collect();
        let axis = |index: usize| row[index].parse::<f32>().ok();
        Some((row.get(1)?.parse().ok()?, [axis(2)?, axis(3)?, axis(4)?]))
    };
    let gods: Vec<Spot> = include_str!("../../../data/world-uniques-1696.tsv").lines().filter_map(row).collect();
    let mut far = Vec::new();
    for shrine in &SHRINES {
        let gods = gods.iter().filter(|god| god.0 == shrine.region).copied();
        let gates = SHRINES.iter().map(|other| other.gate).filter(|gate| gate.0 == shrine.region);
        let goals: Vec<Spot> = [shrine.way_out].into_iter().chain(gates).chain(gods).collect();
        for (goal, gap) in goals.iter().zip(nearest(&navmesh, shrine.arrival, &goals)) {
            println!("{} {goal:?}: {gap}", shrine.name);
            if gap > 100. {
                far.push((shrine.name, goal.1, gap));
            }
        }
    }
    let entrances: Vec<Spot> = SHRINES.iter().map(|shrine| shrine.gate).filter(|gate| gate.0 == TEMPLE).collect();
    for shrine in &SHRINES {
        for (goal, gap) in entrances.iter().zip(nearest(&navmesh, shrine.outside, &entrances)) {
            println!("outside {} {goal:?}: {gap}", shrine.name);
            if goal.1 == shrine.gate.1 && gap > 100. {
                far.push((shrine.name, goal.1, gap));
            }
        }
    }
    assert!(far.is_empty(), "{far:?}");
}

#[test]
fn both_outer_gates_report_the_unions_even_below_the_display_threshold() {
    use crate::game::recovery::ReturnGate;
    use silkroad_protocol::world::TargetEntityResult;

    let mut game = Game::new(true);
    let gates = [(26993, 171), (26994, 172)].map(|(ref_id, teleport_id)| {
        let unique_id = 100_000 + ref_id;
        let entity = game.app.world_mut().spawn((
            GameEntity { unique_id, ref_id },
            ReturnGate { teleport_id, has_tax: false },
        )).id();
        (entity, unique_id)
    });
    let check = |game: &Game, counts| {
        for (entity, uid) in gates {
            let board = game.app.world().get::<super::gates::Board>(entity).unwrap();
            let fallback = TargetEntityResult::success_teleport_gate(uid, 1, None).with_gate_crowd(0, 0);
            let TargetEntityResult::Success(gate) = board.complete(fallback) else {
                panic!("expected a gate menu");
            };
            assert_eq!(board.crowd, Some(counts));
            assert_eq!(gate.gate_menu(), Some((1, None)));
        }
    };
    let _first = game.join(Some(HUNTER), 110, SHRINES[0].gate);
    let _second = game.join(Some(HUNTER), 110, SHRINES[0].gate);
    let (thief, _peer) = game.join(Some(THIEF), 110, SHRINES[0].arrival);
    let _civilian = game.join(None, 110, SHRINES[0].gate);
    game.app.update();
    check(&game, (2, 1));
    game.app.world_mut().despawn(thief);
    game.app.update();
    check(&game, (2, 0));
}
