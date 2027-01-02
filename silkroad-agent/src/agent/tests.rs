use super::component::{Agent, MovementState};
use super::goal::{AgentGoal, GoalTracker};
use super::state::*;
use super::system::{action, movement};
use super::{apply_goal, run_transitions, AgentGoalReachedEvent};
use crate::comp::monster::Monster;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::DamageReceiveEvent;
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::status::tests::dummy_skill;
use crate::input::PlayerInputEvent;
use crate::sync::{Reset, SynchronizationCollector};
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::skilldata::{RefSkillData, SkillParam, SkillType, TargetOption};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{BadStatusType, GlobalPosition, Heading};
use silkroad_navmesh::region::GridRegion;
use silkroad_navmesh::stride::Stride;
use silkroad_navmesh::GlobalNavmesh;
use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction};
use std::time::Duration;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn strike() -> &'static RefSkillData {
    Box::leak(Box::new(plain_strike()))
}

fn plain_strike() -> RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
    skill.requires_target = true;
    skill.target = TargetOption::ENEMY_MONSTER | TargetOption::ENEMY_PLAYER;
    skill.range = 50;
    skill.timings.duration = 0;
    skill.consumed_mp = 0;
    skill
}

fn monster() -> Monster {
    Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) }
}

#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn spacing_on_the_jangan_road_uses_real_walkable_ground() {
    use crate::comp::monster::RandomStroll;
    let road = silkroad_game_base::GlobalLocation::from_ingame_location(5825., 697.);
    let nav = client_field(&[road.region()]);
    let here = road.with_y(nav.height_for(road.to_local()).unwrap());
    let mut app = world();
    app.insert_resource(nav).add_systems(Update, movement);
    let group = (0..12).map(|_| {
        app.world_mut().spawn((monster(), Position::new(here, Heading(0.)), RandomStroll::new(road, 300., 1..2))).id()
    }).collect::<Vec<_>>();
    step(&mut app, 50);
    let nav = app.world().resource::<Navmesh>();
    for (i, &e) in group.iter().enumerate() {
        let pos = app.world().get::<Position>(e).unwrap();
        assert!(nav.clear_segment(here, pos, |_| true));
        for &other in &group[..i] {
            assert!(pos.distance_to(app.world().get::<Position>(other).unwrap()) >= 100.);
        }
    }
}

#[test]
fn spacing_splits_a_spawn_on_the_walkable_side_and_ignores_other_copies() {
    use crate::comp::{monster::RandomStroll, pos::Copied};
    let mut app = world();
    let here = at(0.);
    let wall = here.position().to_local().1.x + 3.;
    app.insert_resource(Navmesh::walled_for_test(here.location().region(), Some(wall)))
        .add_systems(Update, movement);
    let mob = |position| (monster(), position, RandomStroll::new(here.location(), 200., 1..2));
    let other = app.world_mut().spawn(mob(here.inside(Copied::new(1.try_into().unwrap(), here.position())))).id();
    let group = (0..14).map(|_| app.world_mut().spawn(mob(here)).id()).collect::<Vec<_>>();
    step(&mut app, 50);
    let positions = |app: &App| group.iter().map(|&e| *app.world().get::<Position>(e).unwrap()).collect::<Vec<_>>();
    let first = positions(&app);
    assert_eq!(app.world().get::<Position>(other).unwrap().position().0, here.position().0);
    for (i, pos) in first.iter().enumerate() {
        assert!(pos.position().to_local().1.x < wall);
        assert!(first[..i].iter().all(|prev| pos.distance_to(prev) >= 100.));
    }
    step(&mut app, 50);
    assert!(first.iter().zip(positions(&app)).all(|(a, b)| a.distance_to(&b) == 0.));
}

#[test]
fn spacing_reserves_approaches_and_keeps_an_occupied_front_rank() {
    use crate::comp::monster::RandomStroll;
    let mut app = world();
    app.insert_resource(Navmesh::flat_for_test(at(0.).location().region())).add_systems(Update, movement);
    let target = spawn(&mut app, 10, 20.);
    let group = [0., -50., -70., -90.].into_iter().enumerate().map(|(i, x)| {
        let e = spawn(&mut app, i as u32 + 1, x);
        let mut actor = app.world_mut().entity_mut(e);
        actor.insert((monster(), RandomStroll::new(at(0.).location(), 300., 1..2)));
        if i != 0 {
            actor.get_mut::<GoalTracker>().unwrap().switch_goal(AgentGoal::attacking(target));
            actor.remove::<Idle>().insert(Moving::new(MovementTarget::Location(at(0.).position())));
        }
        e
    }).collect::<Vec<_>>();
    for _ in 0..50 {
        step(&mut app, 50);
        for (i, &e) in group.iter().enumerate() {
            let pos = app.world().get::<Position>(e).unwrap();
            for &other in &group[..i] {
                assert!(pos.distance_to(app.world().get::<Position>(other).unwrap()) >= 100.);
            }
            if i == 0 {
                assert_eq!(pos.distance_to(&at(0.)), 0.);
            } else {
                assert!(app.world().get::<GoalTracker>(e).unwrap().has_goal());
            }
        }
    }
    for &e in &group[1..] {
        let delta = app.world().get::<Position>(e).unwrap().position().0 - at(0.).position().0;
        assert!(delta.x.hypot(delta.z) < 30., "{e:?} stopped at {delta:?}");
    }
}

fn world() -> App {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<GameConfig>()
        .insert_resource(Navmesh::from(GlobalNavmesh::default()))
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<PlayerInputEvent<PerformAction>>()
        .add_message::<DamageReceiveEvent>();
    #[cfg(feature = "riding-horses")]
    app.init_resource::<crate::game::mounts::Rides>();
    app
}

fn step(app: &mut App, ms: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
    app.update();
}

fn hits(app: &mut App) -> usize {
    app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count()
}

fn spawn(app: &mut App, uid: u32, x: f32) -> Entity {
    let id = GameEntity { unique_id: uid, ref_id: uid };
    app.world_mut()
        .spawn((id, at(x), Health::new(100), GoalTracker::default(), AgentStateQueue::default(),
            ActiveStatusEffects::default(), Agent::default(), MovementState::default_player(), Idle))
        .id()
}

fn swing_at(app: &mut App, attacker: Entity, target: Entity) {
    app.world_mut().entity_mut(attacker).remove::<Idle>()
        .insert(PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(target), strike())));
}

fn retarget_during_cast(distance: f32) -> (App, Entity, Entity) {
    let mut app = world();
    app.add_systems(Update, (apply_goal, run_transitions, action).chain());
    let player = spawn(&mut app, 1, 0.);
    let (connection, _peer) = skrillax_server::Connection::detached();
    app.world_mut().entity_mut(player).insert((
        Player::for_test("attacker"),
        crate::comp::net::Client(connection),
        crate::comp::inventory::PlayerInventory::for_test(20),
        crate::comp::Mana::with_max(100),
    ));
    let first = spawn(&mut app, 2, 10.);
    let second = spawn(&mut app, 3, distance);
    for mob in [first, second] {
        app.world_mut().entity_mut(mob).insert(monster());
    }
    let mut draw = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
    draw.requires_target = true;
    draw.target = TargetOption::ENEMY_MONSTER;
    draw.mastery = std::num::NonZeroU16::new(1);
    draw.range = 50;
    draw.timings.preparation_time = 200;
    draw.timings.duration = 500;
    app.world_mut().get_mut::<GoalTracker>(player).unwrap()
        .switch_goal(AgentGoal::attacking_with(first, Box::leak(Box::new(draw))));
    step(&mut app, 10);
    assert!(app.world().get::<PerformingSkill>(player).unwrap().progress == SkillProgressState::Casting);

    let next = AgentGoal::attacking_with(second, strike());
    app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal_notified(next);
    step(&mut app, 199);
    assert_eq!(hits(&mut app), 0);
    step(&mut app, 1);
    let targets: Vec<_> = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>()
        .drain().map(|hit| hit.target.0).collect();
    assert_eq!(targets, [first]);
    step(&mut app, 499);
    assert!(app.world().get::<PerformingSkill>(player).unwrap().parameter.target.is_entity(first));
    assert_eq!(hits(&mut app), 0);
    step(&mut app, 1);
    assert!(app.world().entity(player).contains::<Idle>());
    (app, player, second)
}

#[test]
fn retarget_waits_for_the_original_hit_and_recovery() {
    let (mut app, _, second) = retarget_during_cast(10.);
    step(&mut app, 10);
    let targets: Vec<_> = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>()
        .drain().map(|hit| hit.target.0).collect();
    assert_eq!(targets, [second]);
}

#[test]
fn retarget_rechecks_range_and_validity_after_recovery() {
    let (mut app, player, _) = retarget_during_cast(500.);
    step(&mut app, 10);
    assert!(app.world().entity(player).contains::<Moving>());
    assert_eq!(hits(&mut app), 0);

    let (mut app, player, second) = retarget_during_cast(10.);
    app.world_mut().despawn(second);
    step(&mut app, 10);
    assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
    assert_eq!(hits(&mut app), 0);
}

#[test]
fn moving_or_switching_targets_does_not_shorten_the_wait_for_the_next_swing() {
    let mut app = world();
    app.add_systems(Update, action);
    let player = spawn(&mut app, 1, 0.);
    app.world_mut().entity_mut(player).insert(Player::for_test("attacker"));
    let mobs = [2, 3].map(|uid| {
        let mob = spawn(&mut app, uid, 10.);
        app.world_mut().entity_mut(mob).insert(monster());
        mob
    });
    swing_at(&mut app, player, mobs[0]);
    step(&mut app, 10);
    assert_eq!(hits(&mut app), 1);

    // A step cancels the animation. The next attack request arrives at once.
    for target in [mobs[0], mobs[1]] {
        app.world_mut().entity_mut(player).remove::<PerformingSkill>();
        swing_at(&mut app, player, target);
        step(&mut app, 100);
        assert_eq!(hits(&mut app), 0);
    }
    step(&mut app, 199);
    assert_eq!(hits(&mut app), 0);
    step(&mut app, 1);
    assert_eq!(hits(&mut app), 1, "the held swing lands when recovery ends");
}

#[test]
fn a_swing_at_another_player_never_lands_but_monsters_still_hit_players() {
    let mut app = world();
    app.add_systems(Update, action);
    let [attacker, victim, mob] = [1, 2, 3].map(|uid| spawn(&mut app, uid, 0.));
    for player in [attacker, victim] {
        app.world_mut().entity_mut(player).insert(Player::for_test("player"));
    }
    app.world_mut().entity_mut(mob).insert(monster());
    for target in [victim, attacker] {
        swing_at(&mut app, attacker, target);
        step(&mut app, 10);
        assert_eq!(hits(&mut app), 0);
        assert!(app.world().entity(attacker).contains::<Idle>());
    }
    swing_at(&mut app, mob, victim);
    step(&mut app, 10);
    assert_eq!(hits(&mut app), 1);
}

#[test]
fn attack_goals_on_players_are_dropped_for_players_only() {
    let mut app = world();
    app.add_systems(Update, (apply_goal, run_transitions).chain());
    let [attacker, victim, mob] = [1, 2, 3].map(|uid| spawn(&mut app, uid, 0.));
    for player in [attacker, victim] {
        app.world_mut().entity_mut(player).insert(Player::for_test("player"));
    }
    app.world_mut().entity_mut(mob).insert(monster());
    for source in [attacker, mob] {
        app.world_mut().get_mut::<GoalTracker>(source).unwrap()
            .switch_goal(AgentGoal::attacking_with(victim, strike()));
    }
    step(&mut app, 10);
    assert!(!app.world().get::<GoalTracker>(attacker).unwrap().has_goal());
    assert!(!app.world().entity(attacker).contains::<PerformingSkill>());
    assert!(app.world().entity(mob).contains::<PerformingSkill>());
}

#[test]
fn stunned_agents_hold_their_goal_and_rooted_agents_only_act_in_place() {
    for (status, distance, attacks, chases) in [
        (None, 0., true, false),
        (None, 500., false, true),
        (Some(BadStatusType::Stun), 0., false, false),
        (Some(BadStatusType::Stun), 500., false, false),
        (Some(BadStatusType::Bind), 0., true, false),
        (Some(BadStatusType::Bind), 500., false, false),
    ] {
        let mut app = world();
        app.add_systems(Update, (apply_goal, run_transitions).chain());
        let player = spawn(&mut app, 1, 0.);
        app.world_mut().entity_mut(player).insert(Player::for_test("player"));
        let mob = spawn(&mut app, 2, distance);
        app.world_mut().entity_mut(mob).insert(monster());
        if let Some(kind) = status {
            app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().bad_status.apply(kind, 5_000, 0, 1, 2);
        }
        app.world_mut().get_mut::<GoalTracker>(player).unwrap()
            .switch_goal(AgentGoal::attacking_with(mob, strike()));
        step(&mut app, 10);
        let actor = app.world().entity(player);
        assert_eq!((actor.contains::<PerformingSkill>(), actor.contains::<Moving>()), (attacks, chases));
        assert!(actor.get::<GoalTracker>().unwrap().has_goal());
    }
}

#[test]
fn a_chasing_monster_can_strike_before_reaching_its_old_waypoint() {
    use crate::comp::monster::RandomStroll;
    let mut app = world();
    app.insert_resource(Navmesh::flat_for_test(at(0.).location().region()))
        .add_systems(Update, (apply_goal, run_transitions).chain());
    let player = spawn(&mut app, 1, 250.);
    app.world_mut().entity_mut(player).insert(Player::for_test("target"));
    let mob = spawn(&mut app, 2, 0.);
    let mut actor = app.world_mut().entity_mut(mob);
    actor.remove::<Idle>().insert((
        monster(),
        RandomStroll::new(at(0.).location(), 500., 1..2),
        Moving::new(MovementTarget::Location(at(140.).position())),
    ));
    actor.get_mut::<GoalTracker>().unwrap().switch_goal(AgentGoal::attacking_with(player, strike()));
    step(&mut app, 50);
    let walking = |app: &App| {
        let moving = app.world().get::<Moving>(mob).unwrap();
        assert!(matches!(moving.parameter, MovementTarget::Location(end) if end == at(140.).position()));
    };
    walking(&app);

    // Close enough but still on the far side of a wall.
    let wall = at(0.).position().to_local().1.x + 5.;
    app.insert_resource(Navmesh::walled_for_test(at(0.).location().region(), Some(wall)));
    app.world_mut().entity_mut(player).insert(at(10.));
    step(&mut app, 50);
    walking(&app);

    app.insert_resource(Navmesh::flat_for_test(at(0.).location().region()));
    step(&mut app, 50);
    let actor = app.world().entity(mob);
    assert!(actor.contains::<PerformingSkill>());
    assert!(!actor.contains::<Moving>());
}

#[test]
fn a_root_stops_a_walk_at_once_and_reports_it() {
    let mut app = world();
    app.add_systems(Update, movement);
    let walkers = [1, 2].map(|uid| {
        let walker = spawn(&mut app, uid, 0.);
        app.world_mut().entity_mut(walker).remove::<Idle>()
            .insert(Moving::new(MovementTarget::Direction(Heading(0.))));
        app.world_mut().get_mut::<GoalTracker>(walker).unwrap()
            .switch_goal(AgentGoal::moving_in_direction(Heading(0.)));
        walker
    });
    let [player, mob] = walkers;
    app.world_mut().entity_mut(player).insert(Player::for_test("player"));
    let free = spawn(&mut app, 3, 0.);
    app.world_mut().entity_mut(free).remove::<Idle>().insert(Moving::new(MovementTarget::Direction(Heading(0.))));
    for walker in walkers {
        app.world_mut().get_mut::<ActiveStatusEffects>(walker).unwrap()
            .bad_status.apply(BadStatusType::Bind, 5_000, 0, 1, 9);
    }
    step(&mut app, 100);
    let start = at(0.).location().0;
    for walker in walkers {
        assert_eq!(app.world().get::<Position>(walker).unwrap().location().0, start);
        assert!(app.world().entity(walker).contains::<Idle>() && !app.world().entity(walker).contains::<Moving>());
    }
    assert_ne!(app.world().get::<Position>(free).unwrap().location().0, start);
    // The transition makes the clients stop drawing the walk.
    assert_eq!(app.world_mut().resource_mut::<Messages<StateTransitionEvent>>().drain().count(), 2);
    assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
    assert!(app.world().get::<GoalTracker>(mob).unwrap().has_goal());
}

fn requests(app: &mut App) -> Vec<(Entity, PerformAction)> {
    app.world_mut().resource_mut::<Messages<PlayerInputEvent<PerformAction>>>().drain()
        .map(|request| (request.player, request.input)).collect()
}

fn debuffer(app: &mut App, distance: f32) -> (Entity, Entity, &'static RefSkillData) {
    app.add_systems(Update, (apply_goal, run_transitions, movement).chain());
    let player = spawn(app, 1, 0.);
    app.world_mut().entity_mut(player).insert(Player::for_test("player"));
    let mob = spawn(app, 2, distance);
    app.world_mut().entity_mut(mob).insert(monster());
    let mut skill = dummy_skill(SkillType::Action, vec![]);
    skill.range = 100;
    let skill: &'static _ = Box::leak(Box::new(skill));
    app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal(AgentGoal::casting(mob, skill));
    (player, mob, skill)
}

#[test]
fn a_distant_debuff_walks_into_range_and_is_requested_once() {
    let mut app = world();
    let (player, _, skill) = debuffer(&mut app, 400.);
    step(&mut app, 10);
    assert!(app.world().entity(player).contains::<Moving>());
    assert!(requests(&mut app).is_empty());
    let mut sent = Vec::new();
    for _ in 0..200 {
        step(&mut app, 100);
        sent.extend(requests(&mut app));
    }
    let [(source, PerformAction::Do(DoActionType::UseSkill { ref_id, target: ActionTarget::Entity(2) }))] = sent[..]
    else {
        panic!("expected one request for the monster");
    };
    assert_eq!((source, ref_id), (player, skill.ref_id));
    let left = 400. - (app.world().get::<Position>(player).unwrap().location().0.x - 10_000.);
    assert!(left <= 115. && left > 50., "stopped {left} away");
    assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
    assert_eq!(hits(&mut app), 0);
}

#[test]
fn a_debuff_approach_ends_with_its_target_and_waits_while_the_caster_is_held() {
    for end in ["dead", "gone"] {
        let mut app = world();
        let (player, mob, _) = debuffer(&mut app, 400.);
        step(&mut app, 10);
        if end == "dead" {
            app.world_mut().entity_mut(mob).insert(Dead);
        } else {
            app.world_mut().despawn(mob);
        }
        step(&mut app, 10);
        assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal(), "{end}");
        // Like a cancelled attack, the last leg still runs to its end.
        for _ in 0..200 {
            step(&mut app, 100);
            assert!(requests(&mut app).is_empty(), "{end}");
        }
        assert!(app.world().entity(player).contains::<Idle>(), "{end}");
    }
    for (kind, distance) in [(BadStatusType::Stun, 0.), (BadStatusType::Stun, 400.), (BadStatusType::Bind, 400.)] {
        let mut app = world();
        let (player, ..) = debuffer(&mut app, distance);
        app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().bad_status.apply(kind, 5_000, 0, 1, 2);
        step(&mut app, 10);
        assert!(app.world().get::<GoalTracker>(player).unwrap().has_goal());
        assert!(!app.world().entity(player).contains::<Moving>());
        assert!(requests(&mut app).is_empty());
    }
}

#[test]
fn a_stun_during_a_swing_ends_it_but_only_players_lose_their_goal() {
    let mut app = world();
    app.add_systems(Update, action);
    let [player, mob] = [1, 2].map(|uid| spawn(&mut app, uid, 0.));
    app.world_mut().entity_mut(player).insert(Player::for_test("player"));
    app.world_mut().entity_mut(mob).insert(monster());
    for (source, target) in [(player, mob), (mob, player)] {
        app.world_mut().get_mut::<GoalTracker>(source).unwrap().switch_goal(AgentGoal::attacking(target));
        app.world_mut().get_mut::<ActiveStatusEffects>(source).unwrap()
            .bad_status.apply(BadStatusType::Stun, 5_000, 0, 1, 9);
        swing_at(&mut app, source, target);
    }
    step(&mut app, 10);
    assert_eq!(hits(&mut app), 0);
    for (source, keeps) in [(player, false), (mob, true)] {
        let actor = app.world().entity(source);
        assert!(actor.contains::<Idle>() && !actor.contains::<PerformingSkill>());
        assert_eq!(actor.get::<GoalTracker>().unwrap().is_attacking(), keeps);
    }
}

/// A player on open ground with a wall 200 units to the east.
fn runner(app: &mut App, target: MovementTarget) -> Entity {
    let region = at(0.).location().region();
    app.insert_resource(Navmesh::walled_for_test(region, Some(600.)));
    let player = spawn(app, 1, 0.);
    app.world_mut().entity_mut(player).insert((Player::for_test("player"), Moving::new(target))).remove::<Idle>();
    player
}

#[test]
fn close_click_bind_and_closed_region_replace_the_projected_route() {
    use crate::comp::{net::Client, visibility::Visibility};
    use silkroad_protocol::movement::{
        EntityMovementInterrupt, MovementDestination, MovementTarget as Target, PlayerMovementRequest, PlayerMovementResponse,
    };
    for reason in ["feet", "bind", "closed"] {
        let mut app = world();
        app.add_message::<PlayerInputEvent<PlayerMovementRequest>>()
            .add_systems(Update, (super::system::movement_input, apply_goal, run_transitions, movement).chain());
        crate::sync::install_movement_sync(&mut app);
        let start = if reason == "closed" { 1500. } else { 0. };
        let who = spawn(&mut app, 1, start);
        let (connection, peer) = skrillax_server::Connection::detached();
        app.world_mut().entity_mut(who).insert((Client(connection), Player::for_test("walk"), Visibility::with_radius(500.)));
        if reason == "closed" {
            app.world_mut().resource_mut::<GameConfig>().disabled_regions.insert(at(1600.).location().region().id());
        }
        let send = |app: &mut App, kind| {
            app.world_mut().write_message(PlayerInputEvent::new(who, PlayerMovementRequest { kind }));
        };
        send(&mut app, Target::direction(1, 0));
        step(&mut app, 50);
        let initial = peer.sent().unwrap().into_packet::<PlayerMovementResponse>().unwrap();
        if reason == "closed" {
            assert!(matches!(initial.destination, MovementDestination::Location { region, x: 1919, .. }
                if region == at(start).as_protocol().region));
        }
        if reason == "bind" {
            app.world_mut().get_mut::<ActiveStatusEffects>(who).unwrap().bad_status.apply(BadStatusType::Bind, 5000, 0, 1, 2);
        } else if reason == "feet" {
            let point = at(2.5).as_protocol();
            send(&mut app, Target::targetlocation(point.region, point.pos_x as i32, 0, point.pos_z as i32));
        }
        for _ in 0..100 {
            step(&mut app, 50);
        }
        let actor = app.world().entity(who);
        assert!(actor.contains::<Idle>() && !actor.get::<GoalTracker>().unwrap().has_goal(), "{reason}");
        let pos = actor.get::<Position>().unwrap();
        let expected = if reason == "closed" { 1517.5 } else { 2.5 };
        assert_eq!(pos.saved().0, at(expected).position().0, "{reason}");
        let stop = peer.sent().unwrap().into_packet::<PlayerMovementResponse>().unwrap();
        assert!(matches!(stop.destination, MovementDestination::Location { region, x, .. }
            if region == pos.as_protocol().region && x == pos.as_protocol().pos_x.round() as i32));
        assert_eq!(stop.source_position.unwrap().x, (pos.as_protocol().pos_x * 10.) as i32);
        let correction = peer.sent().unwrap().into_packet::<EntityMovementInterrupt>().unwrap();
        assert_eq!(correction.position.pos_x, pos.as_protocol().pos_x);
        assert!(peer.sent().is_none());
    }
}

#[test]
fn releasing_up_finishes_only_the_last_announced_leg() {
    use crate::comp::{net::Client, visibility::Visibility, EntityReference};
    use silkroad_protocol::movement::{
        MovementDestination, MovementTarget as Target, PlayerMovementRequest, PlayerMovementResponse, StopMovement,
    };
    use skrillax_server::Connection;

    let mut app = world();
    app.add_message::<PlayerInputEvent<PlayerMovementRequest>>()
        .add_systems(Update, (super::system::movement_input, apply_goal, run_transitions, movement).chain());
    crate::sync::install_movement_sync(&mut app);
    let runner = spawn(&mut app, 1, 0.);
    let observer = spawn(&mut app, 2, 5.);
    let peers = [(runner, observer), (observer, runner)].map(|(who, other)| {
        let (connection, peer) = Connection::detached();
        let mut view = Visibility::with_radius(1000.);
        view.entities_in_radius.insert(EntityReference(other, *app.world().get::<GameEntity>(other).unwrap()));
        let mut player = Player::for_test("walker");
        player.character.state = silkroad_game_base::SpawningState::Finished;
        app.world_mut().entity_mut(who).insert((Client(connection), player, view));
        peer
    });
    let send = |app: &mut App, request: PlayerMovementRequest| {
        app.world_mut().write_message(PlayerInputEvent::new(runner, request));
    };
    // Hold for seven seconds, beyond the first 240-unit refresh.
    for _ in 0..140 {
        send(&mut app, PlayerMovementRequest { kind: Target::direction(1, 0) });
        step(&mut app, 50);
    }
    let here = |app: &App| app.world().get::<Position>(runner).unwrap().position();
    assert_eq!(here(&app).0, at(350.).position().0);
    let [end, seen] = peers.each_ref().map(|peer| {
        let packets = crate::chat::fixture::received::<PlayerMovementResponse>(peer);
        assert_eq!(packets.len(), 2);
        let MovementDestination::Location { region, x, y, z } = packets[1].destination else { panic!() };
        silkroad_game_base::LocalPosition(region.into(), Vector3::new(x as f32, y as f32, z as f32)).to_global()
    });
    assert_eq!(seen.0, end.0);
    assert_eq!(end.0, at(640.).position().0);
    for _ in 0..2 {
        send(&mut app, StopMovement { heading: 0 }.into());
        step(&mut app, 50);
    }
    assert_eq!(here(&app).0, at(355.).position().0);
    for _ in 0..140 {
        step(&mut app, 50);
    }
    assert_eq!(here(&app).0, end.0);
    assert!(app.world().entity(runner).contains::<Idle>());
    for peer in &peers {
        assert!(peer.sent().is_none(), "no stop or new projection while finishing the leg");
    }
    let point = at(600.).as_protocol();
    send(&mut app, PlayerMovementRequest {
        kind: Target::targetlocation(point.region, point.pos_x as i32, 0, point.pos_z as i32),
    });
    step(&mut app, 50);
    assert_eq!(here(&app).0, at(637.5).position().0);
    for peer in &peers {
        let packets = crate::chat::fixture::received::<PlayerMovementResponse>(peer);
        assert_eq!(packets.len(), 1);
        let source = packets[0].source_position.unwrap();
        assert_eq!(source.x, (here(&app).to_local().1.x * 10.) as i32);
    }
}

#[test]
fn directional_release_respects_walls_and_can_be_redirected() {
    use silkroad_protocol::movement::{MovementTarget as Target, PlayerMovementRequest, StopMovement};
    for redirect in [false, true] {
        let mut app = world();
        app.add_message::<PlayerInputEvent<PlayerMovementRequest>>()
            .add_systems(Update, (super::system::movement_input, apply_goal, run_transitions, movement).chain());
        crate::sync::install_movement_sync(&mut app);
        let player = runner(&mut app, MovementTarget::Direction(Heading(0.)));
        let (connection, _peer) = skrillax_server::Connection::detached();
        app.world_mut().entity_mut(player).insert(crate::comp::net::Client(connection));
        let send = |app: &mut App, input: PlayerMovementRequest| {
            app.world_mut().write_message(PlayerInputEvent::new(player, input));
        };
        send(&mut app, PlayerMovementRequest { kind: Target::direction(1, 0) });
        step(&mut app, 50);
        send(&mut app, StopMovement { heading: 0 }.into());
        step(&mut app, 50);
        assert_eq!(app.world().get::<Position>(player).unwrap().location().0, at(5.).location().0);
        if redirect {
            let point = at(-20.).as_protocol();
            send(&mut app, PlayerMovementRequest {
                kind: Target::targetlocation(point.region, point.pos_x as i32, 0, point.pos_z as i32),
            });
        }
        for _ in 0..180 {
            step(&mut app, 50);
        }
        let x = app.world().get::<Position>(player).unwrap().location().0.x - 10_000.;
        if redirect {
            assert_eq!(x, -20.);
        } else {
            assert!((190. ..200.).contains(&x), "passed the wall or stopped too early at {x}");
        }
        assert!(app.world().entity(player).contains::<Idle>());
    }
}

#[test]
fn a_player_stops_at_a_wall_outdoors() {
    let east = Heading(0.);
    let behind = MovementTarget::Location(at(400.).position());
    // The last one is a slow tick, in which the step is longer than the way left.
    for (target, tick) in [(MovementTarget::Direction(east), 50), (behind, 50), (behind, 700)] {
        let mut app = world();
        app.add_systems(Update, movement);
        let player = runner(&mut app, target);
        let mut stops = 0;
        for _ in 0..(20_000 / tick) {
            step(&mut app, tick);
            stops += app.world_mut().resource_mut::<Messages<StateTransitionEvent>>().drain().count();
        }
        let end = app.world().get::<Position>(player).unwrap();
        let way = end.location().0.x - 10_000.;
        assert!((150. - tick as f32 / 10. ..200.).contains(&way), "stopped after {way} of 200");
        assert!(end.stopped_at_wall() && !end.needs_correction(), "the others are told the place");
        assert!(app.world().entity(player).contains::<Idle>() && !app.world().entity(player).contains::<Moving>());
        assert_eq!(stops, 1);
    }
}

#[test]
fn web_hunt_keeps_its_attack_around_an_obstacle_even_inside_weapon_range() {
    use crate::game::macro_settings::hunt::Run;
    for (distance, width) in [(300., 50.), (55., 15.)] {
        let mut app = world();
        app.add_systems(Update, (apply_goal, run_transitions, movement).chain());
        let player = spawn(&mut app, 1, 0.);
        let mob = spawn(&mut app, 2, distance);
        app.world_mut().entity_mut(mob).insert(monster());
        app.world_mut().entity_mut(player).insert((
            Player::for_test("hunter"), Run::chasing_for_test(at(0.), mob, 40),
        ));
        let mut nav = Navmesh::flat_for_test(at(0.).location().region());
        nav.close(crate::ext::Gates::Fortress, vec![crate::ext::Door::new(at(distance / 2.).position(), 0., [-8., 8., -width, width])]);
        assert!(nav.raider_walk(at(0.).position(), at(distance).location(), |_| true).is_none());
        app.insert_resource(nav);
        app.world_mut().get_mut::<GoalTracker>(player).unwrap()
            .switch_goal(AgentGoal::attacking_with(mob, strike()));
        let mut detoured = false;
        for _ in 0..300 {
            step(&mut app, 50);
            let actor = app.world().entity(player);
            let here = actor.get::<Position>().unwrap();
            assert!(!here.stopped_at_wall());
            assert!(actor.get::<GoalTracker>().unwrap().waiting_for_skill());
            detoured |= (here.location().0.y - at(0.).location().0.y).abs() > 1.;
            if actor.contains::<PerformingSkill>() {
                assert!(app.world().resource::<Navmesh>()
                    .raider_walk(here.position(), at(distance).location(), |_| true).is_some());
                break;
            }
        }
        assert!(detoured && app.world().entity(player).contains::<PerformingSkill>());
    }
}

#[cfg(feature = "riding-horses")]
#[test]
fn a_rider_stops_at_a_wall_outdoors() {
    let mut app = world();
    app.add_systems(Update, movement);
    let player = runner(&mut app, MovementTarget::Direction(Heading(0.)));
    app.world_mut().resource_mut::<crate::game::mounts::Rides>().mount_for_test(player, 160.);
    for _ in 0..40 {
        step(&mut app, 50);
    }
    let way = app.world().get::<Position>(player).unwrap().location().0.x - 10_000.;
    assert!((190. ..200.).contains(&way), "stopped after {way} of 200");
    assert!(app.world().entity(player).contains::<Idle>());
}

#[test]
fn a_wall_does_not_hold_those_who_walk_along_it_or_away() {
    for heading in [Heading(90.), Heading(180.), Heading(270.)] {
        let mut app = world();
        app.add_systems(Update, movement);
        let player = runner(&mut app, MovementTarget::Direction(heading));
        app.world_mut().get_mut::<Position>(player).unwrap().move_to(at(199.).position());
        app.world_mut().get_mut::<Position>(player).unwrap().reset();
        for _ in 0..20 {
            step(&mut app, 50);
        }
        let end = app.world().get::<Position>(player).unwrap();
        assert!(end.distance_to(&at(199.)).sqrt() > 40.);
        assert!(!end.needs_correction() && app.world().entity(player).contains::<Moving>());
    }
}

fn client_field(near: &[silkroad_definitions::Region]) -> Navmesh {
    let near: std::collections::HashSet<u16> =
        near.iter().flat_map(|region| region.with_grid_neighbours()).map(|region| region.id()).collect();
    let data = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_DATA_PK2").unwrap(), "169841").unwrap();
    silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |region| near.contains(&region.id())).unwrap().into()
}

/// Where the server stops a player who runs from here towards there, both in-game places.
fn run_on_client_data(from: (f32, f32), towards: (f32, f32)) -> (f32, f32) {
    use silkroad_game_base::GlobalLocation;
    let start = GlobalLocation::from_ingame_location(from.0, from.1);
    let end = GlobalLocation::from_ingame_location(towards.0, towards.1);
    let field = client_field(&[start.region(), end.region()]);
    let y = field.height_for(start.to_local()).unwrap();
    let mut app = world();
    app.add_systems(Update, movement).insert_resource(field);
    let player = spawn(&mut app, 1, 0.);
    app.world_mut().entity_mut(player).insert((
        Player::for_test("player"),
        Position::new(start.with_y(y), Heading(0.)),
        Moving::new(MovementTarget::Direction(Heading::from(end.0 - start.0))),
    )).remove::<Idle>();
    let mut ticks = 0;
    while app.world().entity(player).contains::<Moving>() && ticks < 3000 {
        step(&mut app, 50);
        ticks += 1;
    }
    let gone = app.world().get::<Position>(player).unwrap().location().0 - start.0;
    (from.0 + gone.x / 10., from.1 + gone.y / 10.)
}

/// The client stood at a wall at 6542,977 after a click above the horizon,
/// while the server went on to 6743,1259. The start is a guess, 10 m back on
/// that way.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn a_run_into_the_walls_of_jangan_ends_there() {
    let stop = run_on_client_data((6536.2, 968.9), (6743., 1259.));
    eprintln!("stops at {stop:?}");
    assert!((stop.0 - 6542.5).hypot(stop.1 - 977.5) < 1., "the server stops at {stop:?}");
}

/// Three clients stood at the same house, one of them at 6535,983. The server
/// went on to 6534.3,987.7, because it turned the house the wrong way.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn a_run_into_the_grey_house_of_jangan_ends_where_the_client_stands() {
    for from in [(6537., 976.), (6538., 975.), (6539., 974.)] {
        let stop = run_on_client_data(from, (6534.3, 987.7));
        eprintln!("from {from:?} to {stop:?}");
        // The client shows whole metres.
        assert!((stop.0 - 6535.5).hypot(stop.1 - 983.5) < 1., "from {from:?} the server stops at {stop:?}");
    }
}

/// The map marks this platform as an object without collision. The client does not read the mark:
/// it stopped at the rim, and once at the tower after it went up the steps.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn the_platform_at_the_jangan_ferry_has_a_rim_steps_and_a_tower() {
    let rim = run_on_client_data((5047., 1108.), (5037.5, 1132.5));
    let tower = run_on_client_data((5030., 1126.), (5018.5, 1140.5));
    eprintln!("rim {rim:?} tower {tower:?}");
    assert!((rim.0 - 5037.5).hypot(rim.1 - 1132.5) < 1., "the client stands at 5037,1132, the server at {rim:?}");
    assert!((tower.0 - 5018.5).hypot(tower.1 - 1140.5) < 1., "the client stands at 5018,1140, the server at {tower:?}");
}

/// In the shipwreck the floor goes on behind the border of a map square.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn the_floor_of_the_wreck_goes_on_behind_a_map_square() {
    let stop = run_on_client_data((20744., 4358.), (20728., 4358.));
    assert!(stop.0 < 20730., "the server stops at {stop:?}");
}

/// The foot of these stairs is a wall in the data. Both clients stayed at x 6496.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn the_stairs_to_the_town_wall_of_jangan_are_closed_at_the_foot() {
    for from in [(6500., 953.), (6505., 954.), (6510., 955.)] {
        let stop = run_on_client_data(from, (6480., 953.5));
        eprintln!("stairs from {from:?} to {stop:?}");
        assert!((stop.0 - 6496.5).abs() < 1., "from {from:?} the server stops at {stop:?}");
    }
}

/// Both testers ended up here, between the two sides of the wall of that house, and stayed.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn who_stands_inside_a_wall_gets_out_with_the_first_step() {
    use silkroad_game_base::GlobalLocation;
    let start = GlobalLocation::from_ingame_location(6534.3, 987.7);
    let field = client_field(&[start.region()]);
    let y = field.height_for(start.to_local()).unwrap();
    assert!(field.trapped(start.with_y(y)));
    for way in 0..8 {
        let mut app = world();
        app.add_systems(Update, movement).insert_resource(client_field(&[start.region()]));
        let player = spawn(&mut app, 1, 0.);
        app.world_mut().entity_mut(player).insert((
            Player::for_test("player"),
            Position::new(start.with_y(y), Heading(0.)),
            Moving::new(MovementTarget::Direction(Heading(way as f32 * 45.))),
        )).remove::<Idle>();
        step(&mut app, 50);
        let end = *app.world().get::<Position>(player).unwrap();
        let gone = cgmath::MetricSpace::distance(end.location().0, start.0);
        eprintln!("put {gone} units away");
        assert!(end.needs_correction() && gone > 50. && gone < 400., "the own client draws it from 50 units on");
        assert!(!field.trapped(end.position()));
        assert!(app.world().entity(player).contains::<Idle>() && !app.world().entity(player).contains::<Moving>());
    }
}

/// Runs in all directions from every gate and town. Nobody arrives in a trap or runs into one.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn nobody_runs_into_a_trap() {
    use silkroad_game_base::{GlobalLocation, LocalPosition};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    let gates: Vec<_> = crate::world::WorldData::teleports()
        .values()
        .filter(|gate| gate.active && !gate.spawn_region.is_dungeon())
        .collect();
    let field = client_field(&gates.iter().map(|gate| gate.spawn_region).collect::<Vec<_>>());
    let (mut runs, mut walls, mut caught) = (0, 0, Vec::new());
    for gate in gates.iter().filter(|gate| field.has_region(gate.spawn_region)) {
        let place = Vector3::new(gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into());
        let start = LocalPosition(gate.spawn_region, place).to_global();
        assert!(!field.trapped(start), "{} is an arrival place", gate.code);
        let mut here = start;
        for turn in 0..60u32 {
            let angle = (turn * 7 + gate.ref_id as u32) as f32 * 2.399;
            for _ in 0..200 {
                let next = GlobalLocation(cgmath::Vector2::new(here.0.x + 5. * angle.cos(), here.0.z + 5. * angle.sin()));
                if field.leaves_navmesh(here.to_location(), next) {
                    break;
                }
                let y = match field.player_stride(here, next) {
                    Stride::Blocked => {
                        walls += 1;
                        break;
                    },
                    Stride::Object(height) => height,
                    _ => field.ground_height(next).unwrap_or(here.0.y),
                };
                here = next.with_y(y);
            }
            runs += 1;
            if field.trapped(here) {
                caught.push((gate.code.clone(), here.0.x / 10. - 25920., here.0.z / 10. - 17664., here.0.y));
                here = start;
            }
        }
    }
    eprintln!("{runs} runs, {walls} ended at a wall, {} caught: {:?}", caught.len(), &caught[..caught.len().min(12)]);
    assert!(caught.is_empty());
}

/// Nobody may arrive in a town and be unable to leave the place.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn everybody_can_walk_away_from_where_gates_and_towns_put_them() {
    use silkroad_game_base::{GlobalLocation, LocalPosition};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    let gates: Vec<_> = crate::world::WorldData::teleports()
        .values()
        .filter(|gate| gate.active && !gate.spawn_region.is_dungeon())
        .collect();
    let field = client_field(&gates.iter().map(|gate| gate.spawn_region).collect::<Vec<_>>());
    let (mut steps, mut spent, mut stuck) = (0u32, Duration::ZERO, Vec::new());
    for gate in gates.iter().filter(|gate| field.has_region(gate.spawn_region)) {
        let place = Vector3::new(gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into());
        let start = LocalPosition(gate.spawn_region, place).to_global();
        let mut free = 0;
        for way in 0..16 {
            let (sin, cos) = (way as f32 * std::f32::consts::TAU / 16.).sin_cos();
            let mut here = start;
            let mut left = 40;
            while left > 0 {
                let next = GlobalLocation(cgmath::Vector2::new(here.0.x + 5. * cos, here.0.z + 5. * sin));
                let clock = std::time::Instant::now();
                let stride = field.player_stride(here, next);
                let y = match stride {
                    Stride::Object(height) => height,
                    _ => field.ground_height(next).unwrap_or(here.0.y),
                };
                let blocked = stride == Stride::Blocked;
                spent += clock.elapsed();
                steps += 1;
                if blocked {
                    break;
                }
                here = next.with_y(y);
                left -= 1;
            }
            free += u32::from(left == 0);
        }
        if free < 4 {
            stuck.push((gate.ref_id, gate.code.clone(), free));
        }
    }
    eprintln!("{} gates, {steps} steps, {:?} each, few ways out: {stuck:?}", gates.len(), spent / steps.max(1));
    assert!(stuck.iter().all(|(.., free)| *free > 0), "{stuck:?}");
}

/// The Chinese sword has attacks that only work on somebody who lies on the ground.
#[test]
fn an_attack_on_the_fallen_needs_a_fallen_target() {
    use silkroad_protocol::combat::{PerformActionError, PerformActionUpdate};
    let mut finisher = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10), SkillParam::RequiredState(1)]);
    (finisher.requires_target, finisher.target, finisher.range) = (true, TargetOption::ENEMY_MONSTER, 50);
    (finisher.timings.duration, finisher.consumed_mp) = (0, 0);
    let finisher = &*Box::leak(Box::new(finisher));
    for (skill, down, lands) in [(finisher, false, false), (finisher, true, true), (strike(), false, true)] {
        let mut app = world();
        app.add_systems(Update, action);
        let player = spawn(&mut app, 1, 0.);
        let (connection, peer) = skrillax_server::Connection::detached();
        app.world_mut().entity_mut(player).insert((
            (Player::for_test("sword"), crate::comp::net::Client(connection)),
            (crate::comp::inventory::PlayerInventory::for_test(20), crate::comp::Mana::with_max(1_000)),
        ));
        let mob = spawn(&mut app, 2, 10.);
        app.world_mut().entity_mut(mob).insert(monster());
        if down {
            app.world_mut().get_mut::<ActiveStatusEffects>(mob).unwrap()
                .bad_status.apply(BadStatusType::KnockDown, 2_500, 0, 1, 1);
        }
        app.world_mut().entity_mut(player).remove::<Idle>()
            .insert(PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(mob), skill)));
        step(&mut app, 10);
        let refused = std::iter::from_fn(|| peer.sent()).any(|packet| matches!(
            packet.as_packet::<PerformActionUpdate>(),
            Some(PerformActionUpdate::Failure(PerformActionError::InvalidTarget, _))));
        assert_eq!((hits(&mut app) == 1, refused), (lands, !lands), "down {down}");
        // The player goes on with ordinary blows.
        assert!(lands || app.world().get::<GoalTracker>(player).unwrap().attack_target() == Some(mob));
    }
}

/// A bow already drawn, a skill about to strike and a plain blow, when their
/// player uses a Death Essence.
#[test]
fn a_skill_under_way_does_not_land_once_its_player_is_a_monster() {
    use silkroad_protocol::combat::SkillRelease;
    let blow = |id: &str, draw: u32| {
        let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
        (skill.requires_target, skill.target, skill.range) = (true, TargetOption::ENEMY_MONSTER, 50);
        (skill.timings.duration, skill.consumed_mp) = (0, 0);
        skill.id = id.into();
        skill.mastery = std::num::NonZeroU16::new(257);
        skill.timings.preparation_time = draw;
        &*Box::leak(Box::new(skill))
    };
    for (skill, lands) in [(blow("SKILL_CH_BOW_CRITICAL_A_01", 1_000), false), (blow("SKILL_CH_SWORD_SMASH_A_01", 0), false),
        (blow("SKILL_CH_SWORD_BASE_01", 0), true)] {
        let mut app = world();
        app.add_systems(Update, action).add_observer(crate::agent::system::cancel_draw)
            .add_systems(PostUpdate, crate::sync::synchronize_updates);
        let player = spawn(&mut app, 1, 0.);
        let (connection, peer) = skrillax_server::Connection::detached();
        app.world_mut().entity_mut(player).insert((
            (Player::for_test("bow"), crate::comp::net::Client(connection), crate::comp::visibility::Visibility::with_radius(500.)),
            (crate::comp::inventory::PlayerInventory::for_test(20), crate::comp::Mana::with_max(1_000)),
        ));
        let mob = spawn(&mut app, 2, 10.);
        app.world_mut().entity_mut(mob).insert(monster());
        app.world_mut().entity_mut(player).remove::<Idle>()
            .insert(PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(mob), skill)));
        let drawn = skill.timings.is_drawn();
        if drawn {
            step(&mut app, 10);
            assert!(app.world().get::<PerformingSkill>(player).unwrap().pending_release.is_some());
        }
        app.world_mut().entity_mut(player).insert(crate::game::disguise::monster_for_test());
        let mut landed = 0;
        for _ in 0..30 {
            step(&mut app, 100);
            landed += hits(&mut app);
        }
        assert_eq!(landed, usize::from(lands), "{}", skill.id);
        assert!(app.world().entity(player).contains::<Idle>() && !app.world().entity(player).contains::<PerformingSkill>());
        let failed = std::iter::from_fn(|| peer.sent())
            .filter(|packet| matches!(packet.as_packet(), Some(SkillRelease::Failure { .. }))).count();
        assert_eq!(failed, usize::from(drawn), "the client gives up the draw");
    }
}

/// The Grassland road crosses both axis-aligned and rotated wooden decks.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to the local 1.696 archive"]
fn job_raiders_follow_over_grassland_bridges() {
    use silkroad_game_base::GlobalLocation;
    use cgmath::InnerSpace;
    let mut field = client_field(&[GlobalLocation::from_ingame_location(5856., 480.).region(),
        GlobalLocation::from_ingame_location(5844., 128.).region()]);
    for (x, z, yaw) in [(5914.49, 445.96, 22.4405_f32), (5776., 687.18, 0.), (5843.53, 127.65, 9.)] {
        let origin = GlobalLocation::from_ingame_location(x, z);
        let (sin, cos) = yaw.to_radians().sin_cos();
        let at = |along, across| GlobalLocation(origin.0 + cgmath::Vector2::new(
            cos * along - sin * across, sin * along + cos * across,
        ));
        for dir in [-1., 1.] {
            let start = at(-350. * dir, 0.);
            let end = at(350. * dir, 0.);
            let here = start.with_y(field.ground_height(start).unwrap());
            let mid = at(-70., 0.);
            let allow = |_: GlobalLocation| true;
            let water = if yaw == 0. { at(0., dir * 100.) } else { at(-70., dir * 160.) };
            assert!(field.raider_walk(water.with_y(field.ground_height(water).unwrap()), water, allow).is_none());
            let crossing = field.raider_waypoint(here, end, allow).expect("route across the river");
            assert_eq!(crossing.0, end.0, "clear centre line at {x} direction {dir}");
            let deck = field.raider_walk(here, mid, allow).unwrap();
            assert!(deck > field.ground_height(mid).unwrap() + 30.);
            assert!(field.raider_walk(mid.with_y(deck), at(-70., dir * 100.), allow).is_none(), "rail");
            assert!(field.raider_walk(here, end, |step| (step.0 - mid.0).magnitude2() > 100.).is_none());

            // A pursuer approaching at an angle must find the entrance rather
            // than aiming through a rail at the centre of the deck.
            let side = at(-350. * dir, 90.);
            let side = side.with_y(field.ground_height(side).unwrap());
            let entry = field.raider_waypoint(side, mid, allow).expect("approach from the bank");
            assert!(field.raider_walk(side, entry, allow).is_some());

            // Step a real raider over the span at the normal simulation cadence.
            let mut app = world();
            app.add_systems(Update, movement);
            let raider = spawn(&mut app, 1, 0.);
            app.world_mut().entity_mut(raider).insert((
                monster(),
                crate::game::companions::ambush::Raider { owner: Entity::PLACEHOLDER, cart: Entity::PLACEHOLDER },
                Position::new(here, Heading(0.)),
                Moving::new(MovementTarget::Location(end.with_y(field.ground_height(end).unwrap()))),
            )).remove::<Idle>();
            app.insert_resource(field);
            for _ in 0..400 {
                step(&mut app, 50);
                if !app.world().entity(raider).contains::<Moving>() {
                    break;
                }
            }
            field = app.world_mut().remove_resource::<Navmesh>().unwrap();
            let arrived = app.world().get::<Position>(raider).unwrap();
            assert_eq!(arrived.location().0, end.0, "stuck at {x} direction {dir}");
        }
    }
}

/// An attacker with a client that keeps using this skill on a monster within reach.
fn attacker(timings: [u32; 4]) -> (App, Entity, skrillax_server::DetachedPeer) {
    let mut app = world();
    app.add_systems(Update, (apply_goal, run_transitions, action).chain());
    let player = spawn(&mut app, 1, 0.);
    let (connection, peer) = skrillax_server::Connection::detached();
    app.world_mut().entity_mut(player).insert((
        Player::for_test("attacker"),
        crate::comp::net::Client(connection),
        crate::comp::inventory::PlayerInventory::for_test(20),
        crate::comp::Mana::with_max(100),
    ));
    let mob = spawn(&mut app, 2, 10.);
    app.world_mut().entity_mut(mob).insert(monster());
    let mut skill = plain_strike();
    skill.mastery = std::num::NonZeroU16::new(1);
    let [preparation, cast, duration, cooldown] = timings;
    skill.timings.preparation_time = preparation;
    skill.timings.cast_time = cast;
    skill.timings.duration = duration as i32;
    skill.timings.cooldown = cooldown;
    app.world_mut().get_mut::<GoalTracker>(player).unwrap()
        .switch_goal(AgentGoal::attacking_with(mob, Box::leak(Box::new(skill))));
    (app, player, peer)
}

// Flying Dragon at rank one, including the glaive's reach. Exercise the same
// acknowledgement system that accepts a manual skill before it releases.
fn drawing_at_monster(held: bool) -> (App, Entity, Entity, skrillax_server::DetachedPeer) {
    let mut app = world();
    app.add_systems(Update, (apply_goal, run_transitions, super::handle_state_reached_notification, action).chain())
        .add_observer(super::system::cancel_draw)
        .add_systems(PostUpdate, crate::sync::synchronize_updates);
    let player = spawn(&mut app, 1, 0.);
    let (connection, peer) = skrillax_server::Connection::detached();
    app.world_mut().entity_mut(player).insert((
        Player::for_test("glaive"), crate::comp::net::Client(connection),
        crate::comp::visibility::Visibility::with_radius(500.),
        crate::comp::inventory::PlayerInventory::for_test(20), crate::comp::Mana::with_max(1000),
    ));
    let mob = spawn(&mut app, 2, 182.);
    app.world_mut().entity_mut(mob).insert(monster());
    let reference = crate::comp::EntityReference(mob, *app.world().get::<GameEntity>(mob).unwrap());
    app.world_mut().get_mut::<crate::comp::visibility::Visibility>(player).unwrap().entities_in_radius.insert(reference);
    if held {
        app.world_mut().get_mut::<Player>(player).unwrap().timers.swing(Duration::from_millis(845), Duration::ZERO);
    }
    let mut skill = plain_strike();
    skill.ref_id = 67;
    skill.mastery = std::num::NonZeroU16::new(258);
    skill.range = 150 + 18;
    skill.consumed_mp = 219;
    skill.timings.preparation_time = 835;
    skill.timings.cooldown = 3000;
    app.world_mut().get_mut::<GoalTracker>(player).unwrap()
        .switch_goal_notified(AgentGoal::attacking_with(mob, Box::leak(Box::new(skill))));
    step(&mut app, 10);
    assert_eq!(app.world().get::<PerformingSkill>(player).unwrap().pending_release.is_some(), !held);
    (app, player, mob, peer)
}

/// The client has no waiting pose for a skill with only a cast time. Its hit comes with B070.
#[test]
fn a_swing_without_preparation_brings_its_hit_at_the_start() {
    use silkroad_protocol::combat::SkillRelease;
    for (timings, prepared) in [([0, 801, 865, 1666], false), ([801, 0, 865, 1666], true)] {
        let (mut app, player, peer) = attacker(timings);
        step(&mut app, 10);
        assert_eq!(app.world().get::<PerformingSkill>(player).unwrap().pending_release.is_some(), prepared);
        let first: Vec<_> = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>()
            .drain().map(|hit| hit.attack.prepared).collect();
        assert_eq!(first, if prepared { vec![] } else { vec![false] });
        // Both take wind-up and recovery together before the next blow.
        let mut blows = 0;
        for _ in 0..165 {
            step(&mut app, 10);
            blows += hits(&mut app);
        }
        assert_eq!(blows, usize::from(prepared));
        for _ in 0..90 {
            step(&mut app, 10);
            blows += hits(&mut app);
        }
        assert_eq!(blows, 1 + usize::from(prepared), "the attack goes on");
        assert!(!std::iter::from_fn(|| peer.sent())
            .any(|packet| matches!(packet.as_packet(), Some(SkillRelease::Failure { .. }))));
    }
}

/// Every attack of a player that only has a cast time swings at once in the client, and every one
/// with a preparation time has a pose for it.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to the local 1.696 archive"]
fn packed_attacks_are_drawn_as_the_client_shows_them() {
    use std::io::Read;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    let text = |name: &str| {
        let mut bytes = Vec::new();
        media.open_file(&format!("/server_dep/silkroad/textdata/{name}")).unwrap().read_to_end(&mut bytes).unwrap();
        String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    };
    let rows = |index: &str| -> Vec<Vec<String>> {
        text(index).lines().map(str::trim).filter(|name| name.ends_with(".txt")).flat_map(|name| {
            text(name).lines().map(|line| line.split('\t').map(String::from).collect()).collect::<Vec<Vec<String>>>()
        }).collect()
    };
    // Name, then the poses to draw, to wait and to strike.
    let poses: std::collections::HashMap<_, _> = rows("skillaniset.txt").into_iter().filter(|row| row.len() > 10)
        .map(|row| (row[3].clone(), (row[8] != "none", row[9] != "none"))).collect();
    let (mut swung, mut drawn) = (0, 0);
    for row in rows("skilldata.txt").iter().filter(|row| row.len() > 69 && row[0] == "1") {
        let Ok(skill) = row.join("\t").parse::<RefSkillData>() else { continue };
        let timings = &skill.timings;
        if skill.mastery.is_none() || timings.preparation_time + timings.cast_time == 0
            || !skill.params.iter().any(|param| matches!(param, SkillParam::Attack { .. })) { continue; }
        let Some(&(ready, wait)) = poses.get(&row[5]) else { continue };
        assert_eq!(timings.is_drawn(), ready, "{}", skill.id);
        assert!(timings.is_drawn() || !wait, "{} waits in the client", skill.id);
        if timings.is_drawn() { drawn += 1 } else { swung += 1 }
    }
    println!("{swung} swing at once, {drawn} are drawn");
    assert!(swung > 900 && drawn > 900);
}

#[test]
fn moving_monster_keeps_the_original_draw_and_takes_one_paid_hit() {
    use silkroad_protocol::combat::{PerformActionResponse, PerformActionUpdate, SkillRelease};
    let (mut app, player, mob, peer) = drawing_at_monster(false);
    let first = app.world().get::<PerformingSkill>(player).unwrap().pending_release.unwrap();
    app.world_mut().entity_mut(mob).insert(at(205.));
    step(&mut app, 834);
    assert_eq!(hits(&mut app), 0);
    assert_eq!(app.world().get::<crate::comp::Mana>(player).unwrap().current_mana, 1000);
    step(&mut app, 1);
    let blows: Vec<_> = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>()
        .drain().map(|hit| (hit.target.0, hit.attack.skill.ref_id, hit.attack.instance)).collect();
    assert_eq!(blows, [(mob, 67, first)]);
    assert_eq!(app.world().get::<crate::comp::Mana>(player).unwrap().current_mana, 781);
    let goal = app.world().get::<GoalTracker>(player).unwrap();
    assert_eq!(goal.attack_target(), Some(mob));
    assert!(!goal.waiting_for_skill());
    let mut acknowledgements = 0;
    let mut draws = 0;
    while let Some(packet) = peer.sent() {
        assert!(!matches!(packet.as_packet(), Some(PerformActionUpdate::Failure(..))));
        if let Some(reply) = packet.as_packet::<PerformActionResponse>() {
            assert!(matches!(reply, PerformActionResponse::Do(_)));
            acknowledgements += 1;
        }
        assert!(!matches!(packet.as_packet(), Some(SkillRelease::Failure { .. })));
        if matches!(packet.as_packet(), Some(PerformActionUpdate::Success { .. })) {
            draws += 1;
        }
    }
    assert_eq!((acknowledgements, draws), (1, 1));
}

#[test]
fn moving_monster_before_draw_requires_approach_first() {
    let (mut app, player, mob, _peer) = drawing_at_monster(true);
    app.world_mut().entity_mut(mob).insert(at(205.));
    step(&mut app, 835);
    step(&mut app, 10);
    assert!(app.world().entity(player).contains::<Moving>());
    assert_eq!(hits(&mut app), 0);
    app.world_mut().entity_mut(player).insert(at(30.));
    step(&mut app, 10);
    let draw = app.world().get::<PerformingSkill>(player).unwrap();
    assert_eq!(draw.parameter.skill.ref_id, 67);
    assert!(draw.pending_release.is_some());
    step(&mut app, 835);
    assert_eq!(hits(&mut app), 1);
}

#[test]
fn moving_monster_cannot_be_followed_into_town_or_another_instance() {
    use crate::comp::pos::Copied;
    use silkroad_protocol::combat::{PerformActionError, PerformActionUpdate};
    let town = silkroad_game_base::LocalPosition(silkroad_definitions::Region::new(21850), Vector3::new(50., 0., 50.));
    for destination in [
        at(600.),
        Position::new(town.to_global(), Heading(0.)),
        at(182.).inside(Copied::new(std::num::NonZeroU32::new(1).unwrap(), at(0.).position())),
    ] {
        let (mut app, player, mob, peer) = drawing_at_monster(false);
        app.world_mut().entity_mut(mob).insert(destination);
        step(&mut app, 835);
        assert_eq!(hits(&mut app), 0);
        assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
        assert!(std::iter::from_fn(|| peer.sent()).any(|p| matches!(p.as_packet(),
            Some(PerformActionUpdate::Failure(PerformActionError::InvalidDistance, _)))));
    }
}

#[test]
fn moving_monster_does_not_cancel_a_new_target_or_revive_a_stopped_attack() {
    for stopped in [false, true] {
        let (mut app, player, mob, _peer) = drawing_at_monster(true);
        let other = spawn(&mut app, 3, 20.);
        app.world_mut().entity_mut(other).insert(monster());
        let mut goal = app.world_mut().get_mut::<GoalTracker>(player).unwrap();
        if stopped {
            goal.reset();
        } else {
            goal.switch_goal_notified(AgentGoal::attacking_with(other, strike()));
        }
        app.world_mut().entity_mut(mob).insert(at(205.));
        step(&mut app, 835);
        assert_eq!(hits(&mut app), 0);
        step(&mut app, 10);
        let victims: Vec<_> = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>()
            .drain().map(|hit| hit.target.0).collect();
        assert_eq!(victims, if stopped { vec![] } else { vec![other] });
        assert!(!app.world().entity(player).contains::<Moving>());
    }
}

/// Preparation, cast, duration and cooldown of the normal attacks in the skill data of 1.696.
const NORMAL_ATTACKS: [(&str, [u32; 4]); 11] = [
    ("sword and blade", [0, 0, 1200, 1200]),
    ("spear and glaive", [0, 0, 1166, 1166]),
    ("bow", [0, 0, 840, 840]),
    ("one-handed sword", [0, 0, 1333, 1333]),
    ("two-handed sword", [0, 0, 2000, 2000]),
    ("axe", [0, 0, 1500, 1500]),
    ("dagger", [0, 0, 1000, 1000]),
    ("harp", [0, 0, 2000, 2000]),
    ("cleric rod and warlock staff", [0, 801, 865, 1666]),
    ("wizard staff", [0, 934, 732, 1666]),
    ("crossbow", [0, 553, 780, 1333]),
];

#[test]
fn a_normal_attack_goes_on_with_every_weapon() {
    for (weapon, timings) in NORMAL_ATTACKS {
        let (mut app, player, _peer) = attacker(timings);
        let mut blows = 0;
        for _ in 0..timings[3] * 10 / 20 {
            step(&mut app, 20);
            blows += hits(&mut app);
        }
        assert!((8..=10).contains(&blows), "{weapon}: {blows} blows in the time of ten");
        assert!(app.world().get::<GoalTracker>(player).unwrap().has_goal(), "{weapon}");
    }
}

#[test]
fn the_reuse_time_counts_from_the_start_of_the_cast() {
    let (mut app, player, _peer) = attacker([0, 200, 500, 3000]);
    let again = |app: &mut App, ms| {
        let mut blows = 0;
        for _ in 0..ms / 10 {
            step(app, 10);
            blows += hits(app);
        }
        let refused = !app.world().get::<GoalTracker>(player).unwrap().has_goal();
        (blows, refused)
    };
    // The second one comes right after the recovery and is refused.
    assert_eq!(again(&mut app, 2900), (1, true));
    let target = app.world_mut().query_filtered::<Entity, With<Monster>>().single(app.world()).unwrap();
    let mut skill = plain_strike();
    skill.mastery = std::num::NonZeroU16::new(1);
    skill.timings.preparation_time = 200;
    let skill: &'static RefSkillData = Box::leak(Box::new(skill));
    let goal = || AgentGoal::attacking_with(target, skill);
    app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal(goal());
    assert_eq!(again(&mut app, 50), (0, true));
    step(&mut app, 100);
    app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal(goal());
    assert_eq!(again(&mut app, 250).0, 1);
}

/// Trace a player moving at exactly our speed. A one-tick step to the old
/// follow distance ends before the movement broadcast can name a destination.
#[test]
fn trace_sends_walking_destinations_to_the_leader() {
    use crate::comp::{net::Client, visibility::Visibility};
    use silkroad_game_base::LocalPosition;
    let mut app = world();
    let leader = spawn(&mut app, 1, 0.);
    let follower = spawn(&mut app, 2, 0.);
    let [peer, _own] = [(leader, 30.), (follower, 0.)].map(|(entity, x)| {
        let (connection, peer) = skrillax_server::Connection::detached();
        let region = silkroad_definitions::Region::new(32771);
        let pos = LocalPosition(region, Vector3::new(x, 0., 0.)).to_global();
        let mut player = Player::for_test("walker");
        player.character.state = silkroad_game_base::SpawningState::Finished;
        app.world_mut().entity_mut(entity).insert((
            Client(connection), player, Position::new(pos, Heading(0.)), Visibility::with_radius(500.),
        ));
        peer
    });
    app.world_mut().get_mut::<GoalTracker>(follower).unwrap().switch_goal(AgentGoal::follow(leader, 30.));
    let shown = crate::sync::follower_steps(&mut app, leader, &peer, 2);
    assert!((1..20).contains(&shown.messages), "{} movement messages in three seconds", shown.messages);
    assert!(shown.gap < 5., "{} units from the advertised route", shown.gap);
    let gap = app.world().get::<Position>(leader).unwrap().distance_to(app.world().get::<Position>(follower).unwrap());
    assert!((20. * 20. ..=30. * 30.).contains(&gap), "stopped at {}", gap.sqrt());
    assert!(app.world().get::<Idle>(follower).is_some());
}

/// Somebody without a client who goes behind a player, with a wall between them.
#[test]
fn a_companion_finds_the_way_around_a_wall_in_a_dungeon() {
    let region = silkroad_definitions::Region::new(0x8007);
    let place = |x: f32, z: f32| {
        Position::new(silkroad_game_base::LocalPosition(region, Vector3::new(x, 0., z)).to_global(), Heading(0.))
    };
    let mut mesh = GlobalNavmesh::default();
    let floor = [([-500., -500.], [500., 500.], 0.)];
    mesh.insert_dungeon(region, silkroad_navmesh::dungeon::DungeonMesh::flat(&floor, &[([0., -500.], [0., 50.], 0.)]));
    let mut app = world();
    app.insert_resource(Navmesh::from(mesh))
        .add_systems(Update, (apply_goal, run_transitions, movement).chain());
    app.world_mut().resource_mut::<GameConfig>().max_follow_distance = 300.;
    let owner = spawn(&mut app, 1, 0.);
    app.world_mut().entity_mut(owner).insert((Player::for_test("owner"), place(60., -40.)));
    let companion = spawn(&mut app, 2, 0.);
    app.world_mut().entity_mut(companion).insert(place(-60., -40.));
    let mut near = false;
    for _ in 0..200 {
        let mut goal = app.world_mut().get_mut::<GoalTracker>(companion).unwrap();
        if !goal.has_goal() {
            goal.switch_goal(AgentGoal::follow(owner, 20.));
        }
        step(&mut app, 50);
        let here = app.world().get::<Position>(companion).unwrap();
        near |= here.distance_to(app.world().get::<Position>(owner).unwrap()) <= 25. * 25.;
    }
    assert!(near, "stopped at {}", app.world().get::<Position>(companion).unwrap().position().to_local());
}

/// A runner five units in front of a wall, and somebody who watches. Both have a client.
fn walkers_at_a_wall() -> (App, Entity, [skrillax_server::DetachedPeer; 2]) {
    use crate::comp::{net::Client, visibility::Visibility, EntityReference};
    use silkroad_protocol::movement::PlayerMovementRequest;
    let mut app = world();
    app.insert_resource(Navmesh::walled_for_test(at(0.).location().region(), Some(600.)))
        .add_message::<PlayerInputEvent<PlayerMovementRequest>>()
        .add_systems(Update, (super::system::movement_input, apply_goal, run_transitions, movement).chain());
    crate::sync::install_movement_sync(&mut app);
    let runner = spawn(&mut app, 1, 195.);
    let observer = spawn(&mut app, 2, 190.);
    let peers = [(runner, observer), (observer, runner)].map(|(who, other)| {
        let (connection, peer) = skrillax_server::Connection::detached();
        let mut view = Visibility::with_radius(1000.);
        view.entities_in_radius.insert(EntityReference(other, *app.world().get::<GameEntity>(other).unwrap()));
        let mut player = Player::for_test("walker");
        player.character.state = silkroad_game_base::SpawningState::Finished;
        app.world_mut().entity_mut(who).insert((Client(connection), player, view));
        peer
    });
    (app, runner, peers)
}

/// A click on the ground, and the second after it.
fn click(app: &mut App, who: Entity, x: f32) {
    use silkroad_protocol::movement::{MovementTarget as Target, PlayerMovementRequest};
    let point = at(x).as_protocol();
    let kind = Target::targetlocation(point.region, point.pos_x as i32, 0, point.pos_z as i32);
    app.world_mut().write_message(PlayerInputEvent::new(who, PlayerMovementRequest { kind }));
    for _ in 0..20 {
        step(app, 50);
    }
}

/// The places that a client was told with B023: whose, and x.
fn told(peer: &skrillax_server::DetachedPeer) -> Vec<(u32, f32)> {
    use silkroad_protocol::movement::EntityMovementInterrupt;
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.into_packet::<EntityMovementInterrupt>().ok())
        .map(|packet| (packet.entity_id, packet.position.pos_x))
        .collect()
}

/// The client never says where it stands. Someone who clicks 100 m away twice, while the server
/// cannot take a step, sees another place than the server.
#[test]
fn a_client_that_lost_its_place_is_told_it_again_but_not_all_the_time() {
    let (mut app, runner, [own, seen]) = walkers_at_a_wall();
    click(&mut app, runner, 1400.);
    assert_eq!(told(&own), [], "one stop at a wall is an ordinary one");
    let here = app.world().get::<Position>(runner).unwrap().as_protocol().pos_x;
    assert!((595. ..600.).contains(&here), "{here}");
    let ordinary = told(&seen);
    assert_eq!(ordinary, [(1, here)]);
    click(&mut app, runner, 1400.);
    assert_eq!(told(&own), [(1, here)], "the place of the server");
    assert_eq!(told(&seen), ordinary, "the others see what they always see");
    for _ in 0..7 {
        click(&mut app, runner, 1400.);
    }
    assert_eq!(told(&own), [], "not again at once");
    for _ in 0..4 {
        click(&mut app, runner, 1400.);
    }
    assert_eq!(told(&own), [(1, here)], "after ten seconds");
    assert_eq!(app.world().get::<Position>(runner).unwrap().as_protocol().pos_x, here, "nobody moved");
}

#[test]
fn ordinary_clicks_at_a_wall_tell_the_own_client_no_place() {
    let (mut app, runner, [own, _]) = walkers_at_a_wall();
    for _ in 0..4 {
        click(&mut app, runner, 260.);
    }
    assert_eq!(told(&own), []);
    // A step away from the wall starts anew. It is short, so that the way back ends more than half a second before
    // the next click.
    click(&mut app, runner, 180.);
    for _ in 0..4 {
        click(&mut app, runner, 260.);
    }
    assert_eq!(told(&own), []);
    // Seven refusals in one place are more than that.
    for _ in 0..3 {
        click(&mut app, runner, 260.);
    }
    assert_eq!(told(&own).len(), 1, "someone less than 100 m off is not stuck for good either");
}

/// The client sends many clicks a second while the button is down.
#[test]
fn a_held_button_counts_once_in_half_a_second() {
    use silkroad_protocol::movement::{MovementTarget as Target, PlayerMovementRequest};
    let (mut app, runner, [own, _]) = walkers_at_a_wall();
    let point = at(260.).as_protocol();
    for _ in 0..40 {
        let kind = Target::targetlocation(point.region, point.pos_x as i32, 0, point.pos_z as i32);
        app.world_mut().write_message(PlayerInputEvent::new(runner, PlayerMovementRequest { kind }));
        step(&mut app, 50);
    }
    assert_eq!(told(&own), []);
}

#[cfg(feature = "riding-horses")]
#[test]
fn a_lost_rider_is_told_the_place_of_the_horse() {
    let (mut app, runner, [own, _]) = walkers_at_a_wall();
    app.world_mut().resource_mut::<crate::game::mounts::Rides>().mount_for_test(runner, 50.);
    for _ in 0..2 {
        click(&mut app, runner, 1400.);
    }
    let horse = 900;
    assert_eq!(told(&own).iter().map(|told| told.0).collect::<Vec<_>>(), [horse], "the client steers the horse");
}

#[test]
fn neither_the_dead_nor_the_rooted_are_told_a_place_for_their_clicks() {
    let (mut app, runner, [own, _]) = walkers_at_a_wall();
    app.world_mut().get_mut::<ActiveStatusEffects>(runner).unwrap().bad_status.apply(BadStatusType::Bind, 60_000, 0, 1, 2);
    for _ in 0..4 {
        click(&mut app, runner, 1400.);
    }
    assert_eq!(told(&own), []);
    let (mut app, runner, [own, _]) = walkers_at_a_wall();
    app.world_mut().entity_mut(runner).insert(Dead);
    for _ in 0..4 {
        click(&mut app, runner, 1400.);
    }
    assert_eq!(told(&own), []);
}

/// On 28 December 2026 a client stood at the camp place 172 of the Bandit fortress, while the
/// server ran on for 69 seconds. A direction (7021) from 747,956.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn nobody_runs_over_a_camp_place_even_if_no_camp_stands() {
    use silkroad_game_base::LocalPosition;
    let region: silkroad_definitions::Region = 17997u16.into();
    let field = client_field(&[region]);
    let place = |x, z| {
        let spot = LocalPosition(region, Vector3::new(x, 0., z)).to_global();
        spot.to_location().with_y(field.height_for(spot.to_location()).unwrap())
    };
    let runs = [(place(747., 956.), 81.88785, true), (place(747., 402.), 81.88785, false), (place(920., 956.), 90., false)];
    let mut app = world();
    app.add_systems(Update, movement);
    let runners = runs.map(|(from, heading, _)| {
        let who = spawn(&mut app, 1, 0.);
        app.world_mut().entity_mut(who).insert((
            Player::for_test("runner"),
            Position::new(from, Heading(0.)),
            Moving::new(MovementTarget::Direction(Heading(heading))),
        )).remove::<Idle>();
        who
    });
    app.insert_resource(field);
    for _ in 0..240 {
        step(&mut app, 50);
    }
    for (who, (from, _, stops)) in runners.into_iter().zip(runs) {
        let end = app.world().get::<Position>(who).unwrap().position().to_local();
        assert_eq!(app.world().entity(who).contains::<Idle>(), stops, "from {} to {end}", from.to_local());
        if stops {
            assert!(end.0 == region && (499. ..503.).contains(&end.1.z), "at the edge of the square: {end}");
        }
    }
}

/// On 28 December 2026 somebody seemed to be stuck at this hay bale south of Jangan. All clicks
/// in the log led into it.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn a_hay_bale_stops_only_the_clicks_that_lead_into_it() {
    use silkroad_game_base::{GlobalLocation, LocalPosition};
    let region: silkroad_definitions::Region = 24744u16.into();
    let field = client_field(&[region]);
    let spot = LocalPosition(region, Vector3::new(420.5625, -59.86142, 302.28125)).to_global();
    assert!(!field.trapped(spot));
    // Half a tick on foot and one on a horse.
    for length in [0.5f32, 1.2, 8.] {
        let goes = |x: f32, z: f32| {
            let way = LocalPosition(region, Vector3::new(x, 0., z)).to_global().to_location().0 - spot.to_location().0;
            let next = GlobalLocation(spot.to_location().0 + cgmath::InnerSpace::normalize(way) * length);
            field.player_stride(spot, next) != Stride::Blocked
        };
        for (x, z) in [(457., 282.), (395., 298.), (434., 205.)] {
            assert!(!goes(x, z), "{x},{z} lies behind the bale");
        }
        for (x, z) in [(384., 322.), (420., 340.), (457., 322.), (395., 304.)] {
            assert!(goes(x, z), "{x},{z} leads away, {length}");
        }
    }
}

/// The client puts whoever it stops 0.01 units in front of a wall (010D2560), and the server a
/// stride or less. From there some way must lead on.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn nobody_sticks_to_the_edge_of_an_obstacle() {
    use silkroad_game_base::GlobalLocation;
    let regions = [24744u16, 25000, 17997, 26265].map(silkroad_definitions::Region::from);
    let field = client_field(&regions);
    let (mut stops, mut stuck) = (0, Vec::new());
    for region in regions {
        for index in 0..400u32 {
            // A spread of starts and directions that is the same each time.
            let (x, z) = ((index * 97 % 1900 + 10) as f32, (index * 541 % 1900 + 10) as f32);
            let start = silkroad_game_base::LocalPosition(region, Vector3::new(x, 0., z)).to_global().to_location();
            let mut here = start.with_y(field.height_for(start).unwrap());
            if field.trapped(here) {
                continue;
            }
            let angle = index as f32 * 2.4;
            let way = cgmath::Vector2::new(angle.cos(), angle.sin());
            for (stride, count) in [(2.5f32, 120), (0.05, 60)] {
                for _ in 0..count {
                    let next = GlobalLocation(here.to_location().0 + way * stride);
                    let height = match field.player_stride(here, next) {
                        Stride::Blocked => break,
                        Stride::Object(height) => Some(height),
                        Stride::Ground | Stride::Unknown => field.ground_height(next),
                    };
                    here = next.with_y(height.unwrap_or(here.0.y));
                }
            }
            if field.player_stride(here, GlobalLocation(here.to_location().0 + way * 0.05)) != Stride::Blocked {
                continue;
            }
            stops += 1;
            let free = (0..16).filter(|turn| {
                let angle = *turn as f32 * std::f32::consts::TAU / 16.;
                let next = GlobalLocation(here.to_location().0 + cgmath::Vector2::new(angle.cos(), angle.sin()) * 2.5);
                field.player_stride(here, next) != Stride::Blocked
            });
            let free = free.count();
            if free < 3 {
                stuck.push(format!("{} has {free} ways", here.to_local()));
            }
        }
    }
    println!("{stops} stops at an edge");
    assert!(stops > 100 && stuck.is_empty(), "{stops}: {stuck:#?}");
}
