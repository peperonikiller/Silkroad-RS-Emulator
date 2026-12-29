use crate::login::charselect::{close_replaced_sessions, handle_auth, handle_character_join_received, handle_join, handle_list_request, SessionGuesses};
use crate::login::job_distribution::{update_job_distribution, JobDistribution};
use crate::login::jobs::{
    handle_character_create, handle_character_delete, handle_character_list_received, handle_character_name_check,
    handle_character_restore,
};
use crate::LoginQueue;
use bevy::prelude::*;

pub(crate) mod charselect;
mod components;
pub mod job_distribution;
mod jobs;
pub(crate) mod names;
pub mod web;
pub(crate) mod portal;

pub(crate) use components::*;

pub(crate) struct LoginPlugin {
    login_queue: LoginQueue,
}

impl Plugin for LoginPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.login_queue.clone())
            .insert_resource(JobDistribution::default())
            .init_resource::<SessionGuesses>()
            .add_systems(PostUpdate, update_job_distribution)
            .add_systems(
                Update,
                (
                    handle_character_create,
                    jobs::finish_job_assignment,
                    handle_character_restore,
                    handle_character_delete,
                    handle_character_name_check,
                    handle_character_list_received,
                    handle_character_join_received,
                    portal::admit.before(handle_join),
                    portal::monitor,
                    portal::loading,
                    handle_join,
                    handle_auth,
                    close_replaced_sessions,
                    handle_list_request,
                ),
            );
    }
}

impl LoginPlugin {
    pub fn new(login_queue: LoginQueue) -> Self {
        Self { login_queue }
    }
}
