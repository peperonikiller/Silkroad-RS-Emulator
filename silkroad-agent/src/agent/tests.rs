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
use crate::sync::SynchronizationCollector;
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::skilldata::{RefSkillData, SkillParam, SkillType, TargetOption};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{BadStatusType, GlobalPosition, Heading};
use silkroad_navmesh::GlobalNavmesh;
use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction};
use std::time::Duration;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn strike() -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
    skill.requires_target = true;
    skill.target = TargetOption::ENEMY_MONSTER | TargetOption::ENEMY_PLAYER;
    skill.range = 50;
    skill.timings.duration = 0;
    skill.consumed_mp = 0;
    Box::leak(Box::new(skill))
}

fn monster() -> Monster {
    Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) }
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
