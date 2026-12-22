use crate::agent::component::MovementState;
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::{AgentState, AgentStateQueue, Dead, Idle, Transition};
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Invisible;
use crate::comp::Health;
use crate::ext::Navmesh;
use crate::game::recovery::Recovery;
use bevy::prelude::*;
use cgmath::MetricSpace;
use rand::{rng, RngExt};
use silkroad_game_base::{GlobalLocation, MovementSpeed, Vector2Ext};
use std::time::Duration;

pub(crate) fn movement_monster(
    mut monsters: Query<
        (
            &Position,
            &mut RandomStroll,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &mut MovementState,
            &mut Monster,
            &mut Health,
            &mut DamageReceiver,
            Has<Idle>,
        ),
        (Without<Dead>, Without<Player>),
    >,
    players: Query<(Entity, &Position, &Health, &Player), (Without<Monster>, Without<Recovery>, Without<Invisible>)>,
    delta: Res<Time>,
    navmesh: Res<Navmesh>,
    settings: Res<crate::config::GameConfig>,
    mut scan_elapsed: Local<Duration>,
) {
    *scan_elapsed += delta.delta();
    let scan = *scan_elapsed >= Duration::from_millis(250);
    if scan {
        *scan_elapsed = Duration::ZERO;
    }
    for (pos, mut stroll, mut goal, mut states, mut speed, mut monster, mut health, mut damage_receiver, idle) in &mut monsters {
        let target = goal.attack_target();
        if monster.target.is_some() && target.is_none() {
            stroll.returning = true;
        }
        if monster.target != target {
            monster.target = target;
        }
        if let Some(target) = goal.attack_target() {
            let valid = players
                .get(target)
                .is_ok_and(|(_, position, health, p)| {
                    p.character.state == silkroad_game_base::SpawningState::Finished
                        && !health.is_dead() && stroll.in_pursuit_area(position.location())
                });
            if valid && stroll.in_pursuit_area(pos.location()) {
                if **speed != MovementSpeed::Running {
                    **speed = MovementSpeed::Running;
                }
                continue;
            }
            stroll.returning = true;
            monster.target = None;
            goal.reset();
            if !idle {
                states.push(Transition::force(AgentState::Idle));
            }
        }

        if stroll.returning {
            if pos.location().0.distance2(stroll.home.0) <= 4.0 {
                stroll.returning = false;
                goal.reset();
                // Restore full HP and clear threat when a leashed monster returns home.
                if health.current_health < health.max_health {
                    let missing = health.max_health - health.current_health;
                    health.regenerate(missing);
                }
                *damage_receiver = DamageReceiver::default();
            } else if !goal.has_goal() {
                if **speed != MovementSpeed::Running {
                    **speed = MovementSpeed::Running;
                }
                if let Some(height) = navmesh.walkable_height(stroll.home) {
                    goal.switch_goal(AgentGoal::moving_to(stroll.home.with_y(height)));
                }
            }
            continue;
        }

        if scan && stroll.sight > 0.0 && stroll.in_pursuit_area(pos.location()) {
            let target = players
                .iter()
                .filter_map(|(entity, player, health, p)| {
                    if p.character.state != silkroad_game_base::SpawningState::Finished {
                        return None;
                    }
                    let distance = pos.distance_to(player);
                    (distance <= stroll.sight * stroll.sight
                        && !health.is_dead()
                        && stroll.in_pursuit_area(player.location())
                        && navmesh
                            .clear_segment(pos.location(), player.location(), |point| stroll.in_pursuit_area(point)))
                    .then_some((entity, distance))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((entity, _)) = target {
                if **speed != MovementSpeed::Running {
                    **speed = MovementSpeed::Running;
                }
                goal.switch_goal(AgentGoal::attacking(entity));
                if !idle {
                    states.push(Transition::force(AgentState::Idle));
                }
                continue;
            }
        }

        if !idle || goal.has_goal() || !stroll.check_timer.tick(delta.delta()).is_finished() {
            continue;
        }
        // Natural short wander (40..140 units from current spot, staying inside nest radius)
        // instead of 800-unit cross-field marches that look robotic and desync around obstacles.
        let wander_radius = stroll.radius.min(140.0).max(40.0);
        let destination = (0..8).find_map(|_| {
            let location = GlobalLocation(pos.location().0.random_in_radius(wander_radius));
            let in_nest = stroll.center.0.distance2(location.0) <= stroll.radius * stroll.radius;
            if !in_nest
                || settings.disabled_regions.contains(&location.region().id())
                || !stroll.in_pursuit_area(location)
                || !navmesh.clear_segment(pos.location(), location, |point| stroll.in_pursuit_area(point))
            {
                return None;
            }
            navmesh.walkable_height(location).map(|height| location.with_y(height))
        });
        if let Some(destination) = destination {
            if **speed != MovementSpeed::Walking {
                **speed = MovementSpeed::Walking;
            }
            goal.switch_goal(AgentGoal::moving_to(destination));
        }
        let seconds = rng().random_range(stroll.movement_timer_range.clone());
        stroll.check_timer = Timer::new(Duration::from_secs(seconds), TimerMode::Once);
    }
}
