use super::*;
use crate::agent::{
    component::AgentGoalReachedEvent,
    goal::GoalTracker,
    state::{run_transitions, AgentStateQueue, Moving, StateTransitionEvent},
    system::movement_input,
};
use crate::comp::{
    player::{Player, ReturnKind},
    pos::Position,
    visibility::Visibility,
    Health,
};
use crate::game::{inventory::tick_pending_return_scrolls, recovery::Recovery};
use silkroad_game_base::{GlobalPosition, Heading};
use silkroad_protocol::movement::{MovementTarget, PlayerMovementRequest};
use std::time::Duration;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(x, 0., 10000.)), Heading(0.))
}

fn fixture(kind: ReturnKind) -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<crate::config::GameConfig>()
        .init_resource::<SynchronizationCollector>()
        .insert_resource(crate::ext::Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<PlayerInputEvent<CancelReturn>>()
        .add_message::<PlayerInputEvent<PlayerMovementRequest>>()
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_systems(
            bevy::prelude::Update,
            (
                movement_input,
                cancel_return,
                tick_pending_return_scrolls,
                run_transitions,
            )
                .chain(),
        );
    let (conn, _peer) = skrillax_server::Connection::detached();
    let id = app
        .world_mut()
        .spawn((
            Client(conn),
            GameEntity {
                unique_id: 1,
                ref_id: 1907,
            },
            Player::for_test("town"),
            Health::new(100),
            at(10000.),
            Visibility::with_radius(500.),
            GoalTracker::default(),
            AgentStateQueue::default(),
            PendingReturnScroll {
                destination: at(20000.),
                expires_at: Duration::from_secs(30),
                kind,
            },
        ))
        .id();
    (app, id)
}

fn walk(app: &mut App, id: Entity) {
    app.world_mut().write_message(PlayerInputEvent::new(
        id,
        PlayerMovementRequest {
            kind: MovementTarget::direction(1, 123),
        },
    ));
    app.update();
}

#[test]
fn hits_and_walking_do_not_change_town_return_deadline_or_origin() {
    let (mut app, id) = fixture(ReturnKind::Town);
    app.world_mut()
        .entity_mut(id)
        .insert(Moving::new(crate::agent::state::MovementTarget::Direction(Heading(
            90.,
        ))));
    for (seconds, hp) in [(1, 90), (14, 50), (14, 1)] {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(seconds));
        app.world_mut().get_mut::<Health>(id).unwrap().current_health = hp;
        walk(&mut app, id);
        let actor = app.world().entity(id);
        assert!(!actor.contains::<Moving>());
        assert!(!actor.get::<GoalTracker>().unwrap().has_goal());
        assert_eq!(actor.get::<Position>().unwrap().position().0, at(10000.).position().0);
        assert_eq!(
            actor.get::<PendingReturnScroll>().unwrap().expires_at,
            Duration::from_secs(30)
        );
    }
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs(1));
    app.update();
    assert!(app.world().get::<PendingReturnScroll>(id).is_none());
    assert_eq!(
        app.world()
            .get::<Recovery>(id)
            .unwrap()
            .destination()
            .unwrap()
            .position()
            .0,
        at(20000.).position().0
    );
}

#[test]
fn cancellation_releases_movement_and_lethal_damage_still_interrupts() {
    let (mut app, id) = fixture(ReturnKind::Town);
    app.world_mut().write_message(PlayerInputEvent::new(id, CancelReturn));
    app.update();
    walk(&mut app, id);
    assert!(app.world().get::<GoalTracker>(id).unwrap().has_goal());
    for (kind, hp) in [(ReturnKind::Town, 0), (ReturnKind::Recall { start_hp: 100 }, 99)] {
        let (mut app, id) = fixture(kind);
        app.world_mut().get_mut::<Health>(id).unwrap().current_health = hp;
        app.update();
        assert!(app.world().get::<PendingReturnScroll>(id).is_none());
        assert!(app.world().get::<Recovery>(id).is_none());
    }
}
