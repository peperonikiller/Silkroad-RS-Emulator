use crate::agent::component::AgentGoalReachedEvent;
use crate::agent::goal::{apply_goal, handle_state_reached_notification};
use crate::agent::state::{run_transitions, StateTransitionEvent};
use crate::agent::system::{action, movement, movement_input, movement_mode, pickup, turning};
use bevy::prelude::*;

pub mod component;
pub mod goal;
pub mod state;
pub(crate) mod system;
pub(crate) mod chain;
pub(crate) mod area;
pub(crate) mod lost;
pub(crate) mod spacing;
#[cfg(test)]
mod tests;

pub(crate) struct AgentPlugin;

#[derive(SystemSet, Debug, PartialEq, Eq, Hash, Copy, Clone)]
pub(crate) enum AgentSet {
    Input,
    Transition,
    Execute,
    Broadcast,
}

impl Plugin for AgentPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(PreUpdate, AgentSet::Input)
            .configure_sets(Update, (AgentSet::Transition, AgentSet::Execute).chain())
            .configure_sets(PostUpdate, AgentSet::Broadcast)
            .add_systems(PreUpdate, (movement_input, movement_mode, turning).in_set(AgentSet::Input))
            .add_systems(
                Update,
                (crate::game::target_limit::admit, apply_goal, run_transitions, handle_state_reached_notification)
                    .chain()
                    .in_set(AgentSet::Transition),
            )
            .add_systems(Update, (
                pickup,
                movement.after(crate::world::spawning::spawn_monsters).after(crate::game::spawn::do_spawn_mobs),
                action,
            ).in_set(AgentSet::Execute));
        app.add_message::<StateTransitionEvent>()
            .add_message::<AgentGoalReachedEvent>()
            .add_observer(system::cancel_draw);
    }
}
