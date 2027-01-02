use crate::agent::component::AgentGoalReachedEvent;
use crate::agent::state::{
    ActionParameter, AgentState, AgentStateQueue, Dead, Idle, MovementTarget, Moving, PerformingSkill, SkillParameter,
    SkillTarget, Transition, TransitionPriority,
};
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::ext::Navmesh;
use crate::game::attack::{Attack, monster_support};
use crate::game::recovery::Recovery;
use crate::game::macro_settings::MacroSession;
use crate::game::macro_settings::hunt::{Approach, Run};
use crate::input::PlayerInputEvent;
use crate::world::monster_data::is_town;
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::num_traits::Pow;
use cgmath::{InnerSpace, MetricSpace};
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{EquipmentSlot, GlobalPosition, Heading};
use silkroad_protocol::combat::{
    ActionTarget, DoActionResponseCode, DoActionType, PerformAction, PerformActionError, PerformActionResponse,
};
use std::time::Duration;

#[cfg(test)]
#[path = "monster_tests.rs"]
mod monster_tests;

pub struct AttackingGoal {
    pub(crate) target: Entity,
    pub(crate) skill: Option<&'static RefSkillData>,
    /// What a monster has chosen for its next blow. It keeps the choice while it walks up to the target.
    rolled: Option<&'static RefSkillData>,
    retry: Duration,
    acknowledged: bool,
}

#[derive(Clone, Copy)]
pub enum MovingGoal {
    Direction(Heading),
    Destination(GlobalPosition),
}

#[derive(Clone, Copy)]
pub struct PickingUpGoal {
    pub(crate) target: Entity,
}

#[derive(Clone, Copy)]
pub struct ActionGoal {
    pub(crate) action: u32,
}

#[derive(Clone)]
pub struct FollowingGoal {
    pub(crate) target: Entity,
    pub(crate) distance_squared: f32,
    /// No search for a way around a wall before this time.
    search_at: Duration,
}

/// Local choice: the pause after each search for a way around a wall.
const SEARCH_PAUSE: Duration = Duration::from_millis(500);

/// Local choice: followers come this much closer than they have to, and keep a leg until
/// its end is this far from the best place. A leg that ends in the tick of its start is never sent
/// (`collect_movement_starts`), and a new one with every tick would be a B021 with every tick.
const LEG: f32 = 10.;

/// Walk until a targeted skill reaches its recipient, then request it again.
pub struct CastingGoal {
    party_buff: bool,
    pub(crate) target: Entity,
    pub(crate) skill: &'static RefSkillData,
}

#[derive(Default)]
pub enum AgentGoal {
    #[default]
    None,
    Attacking(AttackingGoal),
    Moving(MovingGoal),
    PickingUp(PickingUpGoal),
    PerformingAction(ActionGoal),
    Following(FollowingGoal),
    Casting(CastingGoal),
}

impl AgentGoal {
    pub fn none() -> Self {
        Self::None
    }

    pub fn attacking(target: Entity) -> Self {
        Self::Attacking(AttackingGoal { target, skill: None, rolled: None, retry: Duration::ZERO, acknowledged: false })
    }

    pub fn attacking_with(target: Entity, skill: &'static RefSkillData) -> Self {
        Self::Attacking(AttackingGoal {
            target,
            skill: Some(skill),
            rolled: None,
            retry: Duration::ZERO,
            acknowledged: false,
        })
    }

    pub fn moving_to(destination: GlobalPosition) -> Self {
        Self::Moving(MovingGoal::Destination(destination))
    }

    pub fn moving_in_direction(heading: Heading) -> Self {
        Self::Moving(MovingGoal::Direction(heading))
    }

    pub fn picking_up(target: Entity) -> Self {
        Self::PickingUp(PickingUpGoal { target })
    }

    pub fn perform_action(action: u32) -> Self {
        Self::PerformingAction(ActionGoal { action })
    }

    pub fn follow(target: Entity, distance: f32) -> Self {
        Self::Following(FollowingGoal {
            target,
            distance_squared: distance * distance,
            search_at: Duration::ZERO,
        })
    }

    pub fn casting(target: Entity, skill: &'static RefSkillData) -> Self {
        Self::Casting(CastingGoal { target, skill, party_buff: false })
    }

    pub fn party_buff(target: Entity, skill: &'static RefSkillData) -> Self {
        Self::Casting(CastingGoal { target, skill, party_buff: true })
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[derive(Component, Default)]
pub struct GoalTracker {
    goal: AgentGoal,
    notify_reached: bool,
    // Survives goal changes, never shared between spawns. Monster group is usually zero.
    reuse: Vec<(u32, Duration)>,
}

impl GoalTracker {
    pub(crate) fn can_stop_movement(&self) -> bool {
        matches!(self.goal, AgentGoal::None | AgentGoal::Moving(_) | AgentGoal::Following(_))
    }

    pub fn switch_goal(&mut self, goal: AgentGoal) {
        self.goal = goal;
        self.notify_reached = false;
    }

    pub fn switch_goal_notified(&mut self, goal: AgentGoal) {
        self.goal = goal;
        self.notify_reached = true;
    }

    pub fn should_notify(&self) -> bool {
        self.notify_reached
    }

    pub fn reset(&mut self) {
        self.switch_goal(AgentGoal::None);
    }

    /// Only the last leg of a wander or return walk can finish beside an
    /// occupied destination. Preserve chase goals and intermediate waypoints.
    pub(super) fn redirect_walk(&mut self, original: GlobalPosition, free: GlobalPosition) {
        if let AgentGoal::Moving(MovingGoal::Destination(ref mut target)) = self.goal {
            if target.0.distance2(original.0) < 1. {
                *target = free;
            }
        }
    }

    /// A pickup is one request. Do not cancel input queued for another target.
    pub(crate) fn finish_pickup(&mut self, target: Entity) {
        if matches!(&self.goal, AgentGoal::PickingUp(args) if args.target == target) {
            self.reset();
        }
    }

    pub fn mark_notified(&mut self) {
        self.notify_reached = false;
    }

    pub fn is_attacking(&self) -> bool {
        self.attack_target().is_some()
    }

    pub(crate) fn waiting_for_skill(&self) -> bool {
        matches!(&self.goal, AgentGoal::Attacking(a) if a.skill.is_some())
    }

    /// Acknowledging a manual cast starts the wind-up. Only a paid release
    /// consumes it. A newer command owns a fresh goal, even on the same mob.
    pub(crate) fn finish_attack(&mut self, target: Entity, skill: u32) {
        if let AgentGoal::Attacking(attack) = &mut self.goal {
            if attack.acknowledged && attack.target == target && attack.skill.is_some_and(|s| s.ref_id == skill) {
                self.switch_goal(AgentGoal::attacking(target));
            }
        }
    }

    /// Record only released skills, never the roll or a cancelled approach.
    pub(super) fn released(&mut self, skill: &RefSkillData, now: Duration) {
        self.reuse.retain(|&(id, until)| until > now && id != skill.ref_id);
        if skill.timings.cooldown != 0 {
            self.reuse.push((skill.ref_id, now + Duration::from_millis(skill.timings.cooldown.into())));
        }
    }

    pub(super) fn ready(&self, id: u32, now: Duration) -> bool {
        Self::off_cooldown(&self.reuse, id, now)
    }

    fn cooling(&self, now: Duration) -> bool {
        self.reuse.iter().any(|&(_, until)| now < until)
    }

    fn off_cooldown(reuse: &[(u32, Duration)], id: u32, now: Duration) -> bool {
        !reuse.iter().any(|&(other, until)| other == id && now < until)
    }

    fn choose_blow(&mut self, monster: GameEntity, now: Duration, support: Option<&ActiveStatusEffects>) {
        if let AgentGoal::Attacking(attack) = &mut self.goal {
            if attack.skill.is_none() && attack.rolled.is_none() && now >= attack.retry {
                let reuse = &self.reuse;
                attack.rolled = Attack::roll_attack_for_monster(monster,
                    |skill| Self::off_cooldown(reuse, skill.ref_id, now), support);
                // Do not scan the data tables every tick while all choices are unavailable.
                if attack.rolled.is_none() {
                    let poll = now + Duration::from_millis(250);
                    attack.retry = reuse.iter().map(|&(_, until)| until)
                        .filter(|&until| until > now).min().unwrap_or(poll).min(poll);
                }
            }
        }
    }

    fn forget_blow(&mut self) {
        if let AgentGoal::Attacking(attack) = &mut self.goal {
            attack.rolled = None;
        }
    }

    pub fn attack_target(&self) -> Option<Entity> {
        match &self.goal {
            AgentGoal::Attacking(attack) => Some(attack.target),
            _ => None,
        }
    }

    pub(crate) fn follows(&self, target: Entity) -> bool {
        matches!(&self.goal, AgentGoal::Following(goal) if goal.target == target)
    }

    pub fn has_goal(&self) -> bool {
        !self.goal.is_none()
    }
}



#[test]
fn movement_release_does_not_cancel_combat_or_pickup() {
    let mut tracker = GoalTracker::default();
    tracker.switch_goal(AgentGoal::moving_in_direction(Heading::from(42u16)));
    assert!(tracker.can_stop_movement());
    tracker.switch_goal(AgentGoal::attacking(Entity::PLACEHOLDER));
    assert!(!tracker.can_stop_movement());
    tracker.switch_goal(AgentGoal::picking_up(Entity::PLACEHOLDER));
    assert!(!tracker.can_stop_movement());
}

pub(crate) fn apply_goal(
    mut query: Query<
        (
            Entity,
            &GameEntity,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &Position,
            Option<&Idle>,
            Option<&Moving>,
            Option<&PerformingSkill>,
            Option<&PlayerInventory>,
            Option<&RandomStroll>,
            Has<crate::game::companions::ambush::Raider>,
            Option<&MacroSession>,
            Option<&Client>,
            Option<&ActiveStatusEffects>,
        ),
        Without<Dead>,
    >,
    target_query: Query<(&Position, Option<&Dead>, Has<Monster>, Has<Player>), Without<Recovery>>,
    identities: Query<&GameEntity>,
    fighters: crate::game::free_pvp::Fighters,
    parties: Option<Res<crate::game::party::Parties>>,
    mut requests: MessageWriter<PlayerInputEvent<PerformAction>>,
    settings: Res<GameConfig>,
    navmesh: Res<Navmesh>,
    mut hunts: Query<&mut Run>,
    combos: Query<&crate::game::spawn::RatCombo>,
    origins: Query<&crate::comp::monster::SpawnedBy, With<Monster>>,
    time: Res<Time>,
) {
    let mut pursuit_budget = std::time::Duration::from_millis(3);
    for (entity, game_entity, mut goal, mut state, position, idle, moving, performing_skill, inventory, stroll, raider, macro_session, client, status) in query.iter_mut() {
        // Hold the goal while stunned. A rooted agent may still act in place.
        if goal.has_goal() && status.is_some_and(ActiveStatusEffects::is_action_blocked) {
            continue;
        }
        let rooted = status.is_some_and(ActiveStatusEffects::is_movement_blocked);
        let auto_hunt = macro_session.is_some_and(MacroSession::hunt_active);
        let wild = inventory.is_none() && goal.is_attacking() && !raider && !combos.contains(entity)
            && origins.get(entity).is_ok_and(monster_support::wild);
        if inventory.is_none() && performing_skill.is_none() && goal.is_attacking() && !combos.contains(entity) {
            goal.choose_blow(*game_entity, time.elapsed(), status.filter(|_| wild));
        }
        match &goal.goal {
            AgentGoal::Attacking(args) => {
                // A new target replaces the goal, never the swing already in progress.
                // Wait through recovery before validating or chasing the next target.
                // This also leaves the final B074 for a lethal shot to the action timer.
                if performing_skill.is_some() {
                    continue;
                }
                let Ok((target_pos, dead, target_monster, _)) = target_query.get(args.target) else {
                    if let Some(client) = client.filter(|_| goal.should_notify()) {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    goal.reset();
                    continue;
                };

                let zone_allows = !(stroll.is_some() || target_monster)
                    || (!is_town(position.location().region()) && !is_town(target_pos.location().region()));
                if dead.is_some() || !zone_allows || !fighters.allowed(entity, args.target) {
                    if inventory.is_some() {
                        tracing::info!(source = game_entity.unique_id, dead = dead.is_some(), zone_allows, "attack cancelled");
                    }
                    if let Some(client) = client.filter(|_| goal.should_notify()) {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    goal.reset();
                    continue;
                }

                // Players have to choose somebody else. A monster stands there until the fear is over.
                if status.is_some_and(|status| identities.get(args.target).is_ok_and(|object| status.bad_status.fears(object.unique_id))) {
                    if inventory.is_some() {
                        if let Some(client) = client.filter(|_| goal.should_notify()) {
                            client.reject_action(PerformActionError::InvalidTarget);
                        }
                        goal.reset();
                    }
                    continue;
                }

                if idle.is_none() && moving.is_none() {
                    continue;
                }

                let Some(skill) = args.skill.or_else(|| match inventory {
                    Some(inv) => Attack::find_attack_for_player(inv).ok(),
                    None => match combos.get(entity) {
                        Ok(combo) => WorldData::skills().find_id(combo.next()),
                        Err(_) => args.rolled,
                    },
                }) else {
                    // The victim is still valid. Wait for a cooldown or an active buff to end. Guards of a
                    // fortress or a key and robbers use no support skills, but their blows cool down too.
                    if wild || (inventory.is_none() && goal.cooling(time.elapsed())) {
                        continue;
                    }
                    if let Some(client) = client.filter(|_| goal.should_notify()) {
                        client.reject_action(PerformActionError::InvalidWeapon);
                    }
                    goal.reset();
                    continue;
                };
                let weapon = inventory.and_then(|inv| inv.get_equipment_item(EquipmentSlot::Weapon));
                if let Some(error) = inventory.and_then(|bag| crate::game::attack::check_hands(skill, bag).err()) {
                    if let Some(client) = client {
                        client.reject_action(error);
                    }
                    goal.reset();
                    continue;
                }
                let range = crate::game::training::attack_reach(status, skill, weapon.map(|item| item.reference)) + 15.0;
                let range_squared = range.pow(2);
                let aim = fighters.aim(args.target, position, target_pos);
                let range_to_target = position.distance_on_map(target_pos, aim);
                if range_to_target.is_infinite() {
                    // It is in another copy of the map.
                    if let Some(client) = client {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    goal.reset();
                    continue;
                }
                // A moving target can enter reach before the chase waypoint.
                // Keep the current leg until a strike can actually start.
                let pursuing = stroll.is_some() && moving.is_some();
                if pursuing && range_to_target > range_squared {
                    continue;
                }
                if wild && monster_support::kind(skill).is_some() {
                    if pursuing {
                        continue;
                    }
                    // Keep the hostile goal to resume after recovery. Support is centered on the caster.
                    let cast = AgentState::PerformSkill(SkillParameter::new(SkillTarget::Entity(args.target), skill));
                    state.push(Transition::create(cast, TransitionPriority::Default, true));
                    goal.forget_blow();
                    continue;
                }
                if target_monster && !rooted {
                    if let Ok(mut hunt) = hunts.get_mut(entity) {
                        match hunt.approach(&navmesh, position, args.target, target_pos, range,
                            moving, time.elapsed(), &mut pursuit_budget) {
                            Some(Approach::Walk(step)) => {
                                state.push(Transition::new(AgentState::Moving(MovementTarget::Location(step))));
                                continue;
                            },
                            Some(Approach::KeepWalking) => continue,
                            Some(result @ (Approach::Planning | Approach::Skip)) => {
                                if matches!(result, Approach::Skip) {
                                    goal.reset();
                                }
                                if moving.is_some() {
                                    state.push(Transition::force(AgentState::Idle));
                                }
                                continue;
                            },
                            Some(Approach::Attack) | None => {},
                        }
                    }
                }
                let can_reach = if raider {
                    navmesh.raider_walk(position.position(), target_pos.location(), |_| true).is_some()
                } else if stroll.is_none() {
                    !navmesh.separated(position, target_pos)
                } else {
                    navmesh.clear_segment(position, target_pos, |_| true)
                };

                if inventory.is_some() && goal.should_notify() && moving.is_none() {
                    tracing::info!(source = game_entity.unique_id, skill = skill.ref_id, distance = range_to_target.sqrt(), range, can_reach, "attack goal");
                }
                if range_to_target <= range_squared && can_reach {
                    let target_state =
                        AgentState::PerformSkill(SkillParameter::new(SkillTarget::Entity(args.target), skill));
                    state.push(Transition::create(target_state, TransitionPriority::Default, true));
                    goal.forget_blow();
                } else if pursuing {
                    // A wall still separates them. Follow the planned path around it.
                    continue;
                } else if rooted {
                    // It cannot walk up to the target. Another blow may reach further.
                    goal.forget_blow();
                } else {
                    let approach_range = (range - 5.0).max(5.0);
                    // Around a corner the point just before the target can lie inside the wall.
                    let destination = if range_to_target <= range_squared || (stroll.is_some() && !can_reach) {
                        target_pos.location()
                    } else {
                        position.location().point_in_line_with_range(aim, approach_range)
                    };
                    let new_target_position = if let Some(stroll) = stroll {
                        let allowed = |point| stroll.in_pursuit_area(point);
                        let waypoint = if raider {
                            navmesh.raider_waypoint(position.position(), destination, allowed)
                        } else {
                            navmesh.next_waypoint(position, destination.with_y(target_pos.position().y), allowed)
                        };
                        let Some(wp) = waypoint else {
                            goal.reset();
                            continue;
                        };
                        // Cap single chase leg to 220 units so monsters smoothly adjust to moving players without frequent snaps.
                        let delta = wp.0 - position.location().0;
                        let dist = delta.magnitude();
                        if dist > 220.0 {
                            silkroad_game_base::GlobalLocation(position.location().0 + delta * (220.0 / dist))
                        } else {
                            wp
                        }
                    } else {
                        destination
                    };
                    let new_height = if raider {
                        let Some(y) = navmesh.raider_walk(position.position(), new_target_position, |_| true) else {
                            goal.reset();
                            continue;
                        };
                        y
                    } else if stroll.is_some() {
                        navmesh
                            .footing(position.position(), new_target_position)
                            .unwrap_or(target_pos.position().y)
                    } else {
                        match navmesh.footing(position.position(), new_target_position) {
                            Some(terrain_y) => target_pos.position().y.max(terrain_y),
                            None => target_pos.position().y,
                        }
                    };
                    let final_position = new_target_position.with_y(new_height);
                    state.push(Transition::new(AgentState::Moving(MovementTarget::Location(
                        final_position,
                    ))));
                }
            },
            AgentGoal::Moving(target) => {
                if rooted {
                    continue;
                }
                let mut next_state: Option<AgentState> = None;
                match target {
                    MovingGoal::Direction(dir) => {
                        next_state = Some(AgentState::Moving(MovementTarget::Direction(*dir)))
                    },
                    MovingGoal::Destination(target_pos) => {
                        if position.location().distance2(target_pos.to_location().0) < 1.0 {
                            goal.reset();
                        } else if stroll.is_some() || auto_hunt {
                            if idle.is_none() {
                                continue;
                            }
                            if let Some(next) = navmesh.next_waypoint(position, *target_pos, |point| {
                                stroll.map_or(!is_town(point.region()), |stroll| {
                                    stroll.in_pursuit_area(point) || (stroll.returning && !is_town(point.region()))
                                })
                            }) {
                                let height = if next.region().is_dungeon() {
                                    navmesh.footing(position.position(), next)
                                } else {
                                    navmesh.walkable_height(next)
                                };
                                let height = height.unwrap_or(target_pos.0.y);
                                next_state = Some(AgentState::Moving(MovementTarget::Location(next.with_y(height))));
                            } else {
                                goal.reset();
                            }
                        } else {
                            next_state = Some(AgentState::Moving(MovementTarget::Location(*target_pos)));
                        }
                    },
                }

                if let Some(next_state) = next_state {
                    let priority = if stroll.is_none() && !auto_hunt {
                        TransitionPriority::Forced
                    } else {
                        TransitionPriority::Default
                    };
                    state.push(Transition::create(next_state, priority, true));
                }
            },
            AgentGoal::PickingUp(args) => {
                let Ok((target_pos, _, _, _)) = target_query.get(args.target) else {
                    // Somebody else was faster. Free the client for its next request.
                    if let Some(client) = client {
                        client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                    }
                    goal.reset();
                    continue;
                };

                let Some(character_data) = WorldData::characters().find_id(game_entity.ref_id) else {
                    goal.reset();
                    continue;
                };

                let Some(range) = character_data.pickup_range else {
                    goal.reset();
                    continue;
                };

                let range: f32 = range.get().into();
                if target_pos.distance_to(position).is_infinite() {
                    goal.reset();
                    continue;
                }

                // Use the hunt's bounded floor-aware route for its own pickups too.
                // A manual pickup or a pet without an active web hunt keeps its normal goal.
                if !rooted && position.location().region().is_dungeon() {
                    if let Ok(mut hunt) = hunts.get_mut(entity) {
                        match hunt.approach(&navmesh, position, args.target, target_pos, range,
                            moving, time.elapsed(), &mut pursuit_budget) {
                            Some(Approach::Walk(step)) => {
                                state.push(Transition::new(AgentState::Moving(MovementTarget::Location(step))));
                                continue;
                            },
                            Some(Approach::KeepWalking | Approach::Planning) => continue,
                            Some(Approach::Skip) => {
                                goal.reset();
                                if moving.is_some() { state.push(Transition::force(AgentState::Idle)); }
                                continue;
                            },
                            Some(Approach::Attack) | None => {},
                        }
                    }
                }
                if target_pos.distance_to(position) <= range.powf(2.0) && !navmesh.separated(position, target_pos) {
                    if idle.is_some() || moving.is_some() {
                        let next_state = AgentState::PickingUp((*args).into());
                        state.push(Transition::create(next_state, TransitionPriority::Default, true));
                    }
                } else if !rooted {
                    let my_location = position.location();
                    let target_movement_pos = my_location.point_in_line_with_range(target_pos.location(), range - 0.1);

                    let target_height = match navmesh.footing(position.position(), target_movement_pos) {
                        Some(terrain_y) => target_pos.position().y.max(position.position().y).max(terrain_y),
                        None => target_pos.position().y,
                    };
                    state.push(Transition::new(AgentState::Moving(MovementTarget::Location(
                        target_movement_pos.with_y(target_height),
                    ))));
                }
            },
            AgentGoal::PerformingAction(args) => {
                if idle.is_none() {
                    let next_state = AgentState::PerformingAction(ActionParameter::new(args.action));
                    state.push(Transition::create(next_state, TransitionPriority::Default, true))
                }
            },
            AgentGoal::Following(args) => {
                let Some((target_pos, _, _, _)) = target_query.get(args.target).ok()
                    .filter(|_| fighters.sees(entity, args.target))
                else {
                    goal.reset();
                    continue;
                };

                let distance_to_target = position.distance_to(target_pos);
                if distance_to_target > settings.max_follow_distance.pow(2) {
                    goal.reset();
                } else if !rooted && distance_to_target > args.distance_squared {
                    let distance = args.distance_squared.sqrt();
                    let behind = (distance - LEG).max(distance / 2.);
                    let mut target_location = position.location().point_in_line_with_range(target_pos.location(), behind);
                    // Nobody else leads those without a client around the walls of a dungeon.
                    if client.is_none() && position.location().region().is_dungeon() && navmesh.separated(position, target_pos) {
                        let now = time.elapsed();
                        if idle.is_none() || now < args.search_at {
                            continue;
                        }
                        let corner = navmesh.next_waypoint(position, target_pos, |_| true);
                        if let AgentGoal::Following(args) = &mut goal.goal {
                            args.search_at = now + SEARCH_PAUSE;
                        }
                        let Some(corner) = corner else { continue };
                        target_location = corner;
                    }
                    let good = |leg: &Moving| matches!(leg.parameter, MovementTarget::Location(end)
                        if end.to_location().0.distance2(target_location.0) < LEG * LEG);
                    if moving.is_some_and(good) {
                        continue;
                    }
                    let height = match navmesh.footing(position.position(), target_location) {
                        Some(terrain_y) => target_pos.position().y.max(terrain_y),
                        None => target_pos.position().y,
                    };
                    state.push(Transition::new(AgentState::Moving(MovementTarget::Location(
                        target_location.with_y(height),
                    ))));
                }
            },
            AgentGoal::Casting(args) => {
                let target = target_query.get(args.target).ok().filter(|(target_pos, dead, monster, player)| {
                    if dead.is_some() { return false; }
                    if args.party_buff {
                        *player && fighters.sees(entity, args.target)
                            && parties.as_ref().and_then(|p| p.members(entity)).is_some_and(|m| m.contains(&args.target))
                            && crate::game::party::in_range(position, target_pos)
                    } else {
                        (*monster || *player && fighters.allowed(entity, args.target))
                            && !is_town(position.location().region())
                            && !is_town(target_pos.location().region())
                    }
                });
                let (Some((target_pos, ..)), Ok(identity)) = (target, identities.get(args.target)) else {
                    if args.party_buff && moving.is_some() {
                        state.push(Transition::force(AgentState::Idle));
                    }
                    if let Some(client) = client {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    goal.reset();
                    continue;
                };
                // Let a running swing or pickup end first.
                if idle.is_none() && moving.is_none() {
                    continue;
                }
                let weapon = inventory.and_then(|bag| bag.weapon()).map(|item| item.reference);
                let range = if args.party_buff {
                    f32::from(args.skill.range)
                } else {
                    crate::game::training::curse_reach(status, args.skill, weapon) + 15.0
                };
                if position.distance_to(target_pos).is_infinite() {
                    if let Some(client) = client {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    goal.reset();
                    continue;
                }
                if position.distance_to(target_pos) <= range * range && (args.party_buff || !navmesh.separated(position, target_pos)) {
                    // This walk was only the way to the ally. An instant buff does not
                    // end a walk by itself, so it has to end here.
                    if args.party_buff && moving.is_some() {
                        state.push(Transition::force(AgentState::Idle));
                    }
                    // Nothing is paid yet. The ordinary request path checks everything again.
                    requests.write(PlayerInputEvent::new(entity, PerformAction::Do(DoActionType::UseSkill {
                        ref_id: args.skill.ref_id,
                        target: ActionTarget::Entity(identity.unique_id),
                    })));
                    goal.reset();
                } else if !rooted {
                    let destination = position.location().point_in_line_with_range(target_pos.location(), (range - 5.0).max(5.0));
                    let height = match navmesh.footing(position.position(), destination) {
                        Some(terrain_y) => target_pos.position().y.max(terrain_y),
                        None => target_pos.position().y,
                    };
                    state.push(Transition::new(AgentState::Moving(MovementTarget::Location(
                        destination.with_y(height),
                    ))));
                }
            },
            _ => {
                if idle.is_none() {
                    state.push(Transition::new(AgentState::Idle));
                }
            },
        }
    }
}

pub(crate) fn handle_state_reached_notification(
    mut reader: MessageReader<AgentGoalReachedEvent>,
    mut query: Query<(&Client, &mut GoalTracker)>,
) {
    for event in reader.read() {
        let Ok((client, mut goal)) = query.get_mut(event.entity) else {
            continue;
        };

        if goal.notify_reached {
            goal.notify_reached = false;
            match event.state {
                AgentState::PerformSkill(performing) => {
                    if let AgentGoal::Attacking(attack) = &mut goal.goal {
                        attack.acknowledged = performing.target.is_entity(attack.target)
                            && attack.skill.is_some_and(|s| s.ref_id == performing.skill.ref_id);
                    }

                    client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                },
                AgentState::Sitting => {},
                AgentState::PerformingAction(_) => {
                    client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                },
                AgentState::PickingUp(_) => {},
                _ => {},
            }
        }
    }
}
