use crate::mall::system::{clean_tokens, open_mall};
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use std::time::Duration;

pub(crate) mod catalog;
mod db;
mod system;

pub(crate) struct MallPlugin;

impl Plugin for MallPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<system::Openings>()
            .init_resource::<system::Shops>()
            .add_systems(PostUpdate, system::renew.run_if(on_timer(Duration::from_secs(2))))
            .add_systems(Startup, catalog::publish)
            .add_systems(Update, system::deliveries.run_if(on_timer(Duration::from_secs(5))))
            .add_systems(Update, (open_mall, system::finish))
            .add_systems(PostUpdate, system::credit.run_if(on_timer(Duration::from_secs(1))))
            .add_systems(PostUpdate, clean_tokens.run_if(on_timer(Duration::from_secs(60))));
    }
}
