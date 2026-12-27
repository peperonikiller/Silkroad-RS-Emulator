use crate::agent::component::AgentGoalReachedEvent;
use crate::agent::goal::{MovingGoal, PickingUpGoal};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading};
use std::mem;

#[derive(Copy, Clone, PartialEq)]
pub enum SkillTarget {
    Entity(Entity),
    None,
    Own,
    Location(GlobalLocation),
}

impl SkillTarget {
    pub fn is_entity(&self, entity: Entity) -> bool {
        if let SkillTarget::Entity(target) = self {
            *target == entity
        } else {
            false
        }
    }

    pub fn entity(self) -> Option<Entity> {
        if let SkillTarget::Entity(entity) = self {
            Some(entity)
        } else {
            None
        }
    }
}

#[derive(Copy, Clone)]
pub struct SkillParameter {
    pub(crate) target: SkillTarget,
    pub(crate) skill: &'static RefSkillData,
}

impl PartialEq for SkillParameter {
    fn eq(&self, other: &Self) -> bool {
        self.target == other.target && self.skill.ref_id == other.skill.ref_id
    }
}

impl SkillParameter {
    pub fn new(target: SkillTarget, skill: &'static RefSkillData) -> Self {
        Self { target, skill }
    }
}

#[derive(Copy, Clone, PartialEq)]
pub enum MovementTarget {
    Location(GlobalPosition),
    Direction(Heading),
}

impl MovementTarget {
    fn is_similar(&self, other: &MovementTarget) -> bool {
        match (self, other) {
            (MovementTarget::Location(loc), MovementTarget::Location(loc2)) => loc.distance2(loc2.0) < 0.25,
            (MovementTarget::Direction(loc), MovementTarget::Direction(loc2)) => loc.difference(loc2) <= 0.5,
            _ => false,
        }
    }
}

impl From<MovingGoal> for MovementTarget {
    fn from(value: MovingGoal) -> Self {
        match value {
            MovingGoal::Direction(dir) => MovementTarget::Direction(dir),
            MovingGoal::Destination(loc) => MovementTarget::Location(loc),
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub struct ActionParameter {
    pub(crate) action: u32,
}

impl ActionParameter {
    pub fn new(action: u32) -> Self {
        Self { action }
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub struct PickupParameter {
    pub(crate) target: Entity,
}

impl From<PickingUpGoal> for PickupParameter {
    fn from(value: PickingUpGoal) -> Self {
        PickupParameter { target: value.target }
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct PickingUp {
    pub(crate) parameter: PickupParameter,
    pub(crate) cooldown: Option<Timer>,
    /// The client already got the end of this pickup.
    pub(crate) answered: bool,
}

impl PickingUp {
    pub fn new(parameter: PickupParameter) -> Self {
        Self {
            parameter,
            cooldown: None,
            answered: false,
        }
    }
}

impl AsState for PickingUp {
    fn as_state(&self) -> AgentState {
        AgentState::PickingUp(self.parameter)
    }
}

#[derive(Copy, Clone, PartialEq)]
pub enum AgentState {
    Idle,
    Moving(MovementTarget),
    PerformSkill(SkillParameter),
    Sitting,
    PerformingAction(ActionParameter),
    PickingUp(PickupParameter),
    Dead,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum AgentStateType {
    Idle,
    Moving,
    PerformSkill,
    Sitting,
    PerformingAction,
    PickingUp,
    Dead,
}

impl From<AgentState> for AgentStateType {
    fn from(value: AgentState) -> Self {
        match value {
            AgentState::Idle => AgentStateType::Idle,
            AgentState::Moving(_) => AgentStateType::Moving,
            AgentState::PerformSkill(_) => AgentStateType::PerformSkill,
            AgentState::Sitting => AgentStateType::Sitting,
            AgentState::PerformingAction(_) => AgentStateType::PerformingAction,
            AgentState::PickingUp(_) => AgentStateType::PickingUp,
            AgentState::Dead => AgentStateType::Dead,
        }
    }
}

impl TryFrom<AgentStateType> for AgentState {
    type Error = ();
    fn try_from(value: AgentStateType) -> Result<Self, Self::Error> {
        match value {
            AgentStateType::Idle => Ok(AgentState::Idle),
            AgentStateType::Sitting => Ok(AgentState::Sitting),
            AgentStateType::Dead => Ok(AgentState::Dead),
            _ => Err(()),
        }
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct Idle;

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Default)]
pub enum SkillProgressState {
    #[default]
    Preparation,
    Casting,
    Execution,
    Teardown,
}

impl SkillProgressState {
    pub fn next(&self) -> Option<SkillProgressState> {
        match self {
            SkillProgressState::Preparation => Some(SkillProgressState::Casting),
            SkillProgressState::Casting => Some(SkillProgressState::Execution),
            SkillProgressState::Execution => Some(SkillProgressState::Teardown),
            SkillProgressState::Teardown => None,
        }
    }

    pub fn get_time_for(&self, skill: &RefSkillData) -> Option<i32> {
        let value = match self {
            SkillProgressState::Preparation => skill.timings.preparation_time as i32,
            SkillProgressState::Casting => skill.timings.cast_time as i32,
            SkillProgressState::Execution => skill.timings.duration,
            // SkillData column 15 (`Action_Overlap`) is a bitflag (e.g. 0x02000000 = 33,554,432),
            // NOT a teardown delay in ms. Never sleep on it.
            SkillProgressState::Teardown => 0,
        };

        if value > 0 {
            Some(value)
        } else {
            None
        }
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct PerformingSkill {
    pub(crate) parameter: SkillParameter,
    pub(crate) progress: SkillProgressState,
    pub(crate) chain_depth: u8,
    pub(crate) pending_release: Option<u32>,
    pub(crate) timer: Timer,
}

impl PerformingSkill {
    pub fn new(parameter: SkillParameter) -> Self {
        Self {
            parameter,
            progress: SkillProgressState::default(),
            chain_depth: 0,
            pending_release: None,
            timer: Timer::default(),
        }
    }
}

/// Displacement uses the existing position correction. Only walking is
/// restricted while the target recovers. Skills and death still transition.
#[derive(Component)]
#[component(storage = "SparseSet")]
pub(crate) struct Pushback {
    pub until: std::time::Duration,
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct Moving {
    pub(crate) parameter: MovementTarget,
    /// Tracks how far along a continuous sky-click (`Direction`) leg we have walked before
    /// seamlessly projecting the next `0xB021` `Location` waypoint to `sro_client.exe`.
    pub(crate) direction_leg_remaining: f32,
}

impl Moving {
    pub fn new(parameter: MovementTarget) -> Self {
        Self {
            parameter,
            direction_leg_remaining: 240.0,
        }
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct Sitting;

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct PerformingAction {
    pub(crate) parameter: ActionParameter,
}

impl PerformingAction {
    pub fn new(parameter: ActionParameter) -> Self {
        Self { parameter }
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct Dead;

#[derive(Message)]
pub struct StateTransitionEvent {
    pub entity: Entity,
    pub from: AgentState,
    pub to: AgentState,
}

trait AsState {
    fn as_state(&self) -> AgentState;
}

impl AsState for Idle {
    fn as_state(&self) -> AgentState {
        AgentState::Idle
    }
}

impl AsState for PerformingSkill {
    fn as_state(&self) -> AgentState {
        AgentState::PerformSkill(self.parameter)
    }
}

impl AsState for Moving {
    fn as_state(&self) -> AgentState {
        AgentState::Moving(self.parameter)
    }
}

impl AsState for Sitting {
    fn as_state(&self) -> AgentState {
        AgentState::Sitting
    }
}

impl AsState for PerformingAction {
    fn as_state(&self) -> AgentState {
        AgentState::PerformingAction(self.parameter)
    }
}

impl AsState for Dead {
    fn as_state(&self) -> AgentState {
        AgentState::Dead
    }
}

#[derive(PartialEq)]
pub struct Transition {
    priority: TransitionPriority,
    target: AgentState,
    notify_success: bool,
}

impl Transition {
    pub fn new(target: AgentState) -> Self {
        Transition {
            priority: TransitionPriority::Default,
            target,
            notify_success: false,
        }
    }

    pub fn important(target: AgentState) -> Self {
        Transition {
            priority: TransitionPriority::Important,
            target,
            notify_success: false,
        }
    }

    pub fn force(target: AgentState) -> Self {
        Transition {
            priority: TransitionPriority::Forced,
            target,
            notify_success: false,
        }
    }

    pub fn create(target: AgentState, priority: TransitionPriority, notify_success: bool) -> Self {
        Transition {
            priority,
            target,
            notify_success,
        }
    }
}

#[derive(Component, Default)]
pub struct AgentStateQueue {
    next_states: Vec<Transition>,
}

#[derive(PartialOrd, PartialEq, Ord, Eq, Copy, Clone)]
pub enum TransitionPriority {
    Default,
    Important,
    Forced,
}

impl AgentStateQueue {
    pub fn push(&mut self, transition: Transition) {
        self.next_states.push(transition);
    }

    pub(crate) fn clear(&mut self) {
        self.next_states.clear();
    }
}

impl AgentState {
    fn max_importance() -> u8 {
        4
    }

    fn importance(&self) -> u8 {
        match self {
            AgentState::Idle => 0,
            AgentState::PerformSkill(_) => 3,
            AgentState::Moving(_) => 2,
            AgentState::Sitting => 3,
            AgentState::PerformingAction(_) => 3,
            AgentState::PickingUp(_) => 3,
            AgentState::Dead => Self::max_importance(),
        }
    }

    fn apply_to<'a, 'b>(&self, commands: &'a mut EntityCommands<'b>) -> &'a mut EntityCommands<'b> {
        match self {
            AgentState::Idle => commands.try_insert(Idle),
            AgentState::PerformSkill(args) => commands.try_insert(PerformingSkill::new(*args)),
            AgentState::Moving(args) => commands.try_insert(Moving::new(*args)),
            AgentState::Sitting => commands.try_insert(Sitting),
            AgentState::PerformingAction(args) => commands.try_insert(PerformingAction::new(*args)),
            AgentState::PickingUp(args) => commands.try_insert(PickingUp::new(*args)),
            AgentState::Dead => commands.try_insert(Dead),
        }
    }

    fn is_similar_to(&self, other: &AgentState) -> bool {
        match (self, other) {
            (AgentState::Idle, AgentState::Idle) => true,
            (AgentState::PerformSkill(param), AgentState::PerformSkill(param2)) => param.eq(param2),
            (AgentState::Moving(param), AgentState::Moving(param2)) => param.is_similar(param2),
            (AgentState::Sitting, AgentState::Sitting) => true,
            (AgentState::PerformingAction(param), AgentState::PerformingAction(param2)) => param.eq(param2),
            (AgentState::PickingUp(param), AgentState::PickingUp(param2)) => param.eq(param2),
            (AgentState::Dead, AgentState::Dead) => true,
            _ => false,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            AgentState::Idle => "Idle",
            AgentState::PerformSkill(_) => "PerformingSkill",
            AgentState::Moving(_) => "Moving",
            AgentState::Sitting => "Sitting",
            AgentState::PerformingAction(_) => "PerformingAction",
            AgentState::PickingUp(_) => "PickingUp",
            AgentState::Dead => "Dead",
        }
    }
}

#[test]
fn pushback_stops_pursuit_but_permits_other_transitions() {
    let mut app = App::new();
    app.add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_systems(Update, run_transitions);
    let id = app.world_mut().spawn((AgentStateQueue::default(), Idle,
        Pushback { until: std::time::Duration::from_secs(2) })).id();
    let target = MovementTarget::Direction(Heading(90.));
    let walk = || Transition::force(AgentState::Moving(target));
    app.world_mut().get_mut::<AgentStateQueue>(id).unwrap().push(walk());
    app.update();
    assert!(app.world().entity(id).contains::<Idle>());
    app.world_mut().get_mut::<AgentStateQueue>(id).unwrap().push(Transition::force(AgentState::Sitting));
    app.update();
    assert!(app.world().entity(id).contains::<Sitting>());
    app.world_mut().entity_mut(id).remove::<Pushback>();
    app.world_mut().get_mut::<AgentStateQueue>(id).unwrap().push(walk());
    app.update();
    assert!(app.world().entity(id).contains::<Moving>());
}

#[test]
fn stop_sit_stand_and_resume_movement() {
    let mut app = App::new();
    app.add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_systems(Update, run_transitions);
    let target = MovementTarget::Direction(Heading(90.0));
    let id = app.world_mut().spawn((AgentStateQueue::default(), Moving::new(target))).id();
    let mut step = |transition, expected| {
        app.world_mut().get_mut::<AgentStateQueue>(id).unwrap().push(transition);
        app.update();
        let actor = app.world().entity(id);
        assert_eq!((actor.contains::<Idle>(), actor.contains::<Sitting>(), actor.contains::<Moving>()), expected);
    };
    step(Transition::force(AgentState::Idle), (true, false, false));
    step(Transition::new(AgentState::Sitting), (false, true, false));
    step(Transition::new(AgentState::Idle), (false, true, false));
    step(Transition::force(AgentState::Idle), (true, false, false));
    step(Transition::new(AgentState::Sitting), (false, true, false));
    step(Transition::force(AgentState::Moving(target)), (false, false, true));
}

pub(crate) fn run_transitions(
    commands: ParallelCommands,
    mut query: Query<(
        Entity,
        &mut AgentStateQueue,
        Option<&Dead>,
        Option<&Idle>,
        Option<&PerformingSkill>,
        Option<&Moving>,
        Option<&Sitting>,
        Option<&PerformingAction>,
        Option<&PickingUp>,
        Has<Pushback>,
    )>,
) {
    query.par_iter_mut().for_each(
        |(entity, mut state_queue, dead, idle, skill, moving, sitting, action, pickup, pushed)| {
            if pushed {
                // Keep combat and cancel only movement queued during recovery.
                state_queue.next_states.retain(|next| !matches!(next.target, AgentState::Moving(_)));
            }
            commands.command_scope(|mut commands| {
                let current_state = match (dead, idle, skill, moving, sitting, action, pickup) {
                    (Some(dead), _, _, _, _, _, _) => dead.as_state(),
                    (_, Some(idle), _, _, _, _, _) => idle.as_state(),
                    (_, _, Some(skill), _, _, _, _) => skill.as_state(),
                    (_, _, _, Some(moving), _, _, _) => moving.as_state(),
                    (_, _, _, _, Some(sitting), _, _) => sitting.as_state(),
                    (_, _, _, _, _, Some(action), _) => action.as_state(),
                    (_, _, _, _, _, _, Some(pickup)) => pickup.as_state(),
                    _ => {
                        commands.entity(entity).try_insert(Idle);
                        AgentState::Idle
                    },
                };

                let current_importance = current_state.importance();
                let mut incoming_transitions = mem::take(&mut state_queue.next_states);
                incoming_transitions.sort_by(|trans_a, trans_b| {
                    trans_a
                        .priority
                        .cmp(&trans_b.priority)
                        .reverse()
                        .then_with(|| trans_b.target.importance().cmp(&trans_a.target.importance()))
                });
                for next_state in incoming_transitions.into_iter() {
                    if current_state == AgentState::Dead && next_state.target != AgentState::Idle {
                        continue;
                    }
                    let allow_move_cancel = matches!(next_state.target, AgentState::Moving(_))
                        && next_state.priority >= TransitionPriority::Important;
                    let allow_target_switch = matches!(next_state.target, AgentState::PerformSkill(_))
                        && skill.is_some_and(|active| {
                            active.progress >= SkillProgressState::Execution && active.timer.elapsed_secs() >= 0.35
                        });
                    if next_state.priority == TransitionPriority::Forced
                        || allow_move_cancel
                        || allow_target_switch
                        || (next_state.target.importance() > current_importance
                            && next_state.priority == TransitionPriority::Important)
                        || next_state.target.importance() >= current_importance
                    {
                        if !next_state.target.is_similar_to(&current_state) {
                            let mut entity_commands = commands.entity(entity);
                            entity_commands
                                .try_remove::<Dead>()
                                .try_remove::<PerformingSkill>()
                                .try_remove::<Moving>()
                                .try_remove::<Sitting>()
                                .try_remove::<PerformingAction>()
                                .try_remove::<PickingUp>()
                                .try_remove::<Idle>();

                            next_state.target.apply_to(&mut entity_commands);

                            if next_state.notify_success {
                                commands.write_message(AgentGoalReachedEvent {
                                    entity,
                                    state: next_state.target,
                                });
                            }

                            commands.write_message(StateTransitionEvent {
                                entity,
                                from: current_state,
                                to: next_state.target,
                            });
                        }
                        break;
                    }
                }
            });
        },
    );
}
