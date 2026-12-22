use crate::comp::net::Client;
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::auth::{CancelLogoutResponse, LogoutFinished, LogoutMode, LogoutResponse, LogoutResult};
use std::time::Duration;

pub(crate) enum ExitCommand {
    Begin(LogoutMode),
    Cancel,
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub(crate) struct Logout(Timer);

impl Logout {
    pub(crate) fn new(logout_duration: Duration) -> Self {
        Logout(Timer::new(logout_duration, TimerMode::Once))
    }

    pub(crate) fn from_seconds(seconds: u64) -> Self {
        Self::new(Duration::from_secs(seconds))
    }
}

pub(crate) fn handle_logout(
    query: Query<(Entity, &Client)>,
    settings: Res<GameConfig>,
    mut cmd: Commands,
    mut reader: MessageReader<PlayerInputEvent<ExitCommand>>,
) {
    for event in reader.read() {
        let Ok((entity, client)) = query.get(event.player) else {
            continue;
        };
        match event.input {
            ExitCommand::Begin(mode) => {
                client.send(LogoutResponse::new(LogoutResult::success(
                    settings.logout_duration as u32,
                    mode,
                )));
                cmd.entity(entity)
                    .try_insert(Logout::from_seconds(settings.logout_duration as u64));
            }
            ExitCommand::Cancel => {
                // Idempotent, including when both requests are still deferred.
                cmd.entity(entity).try_remove::<Logout>();
                client.send(CancelLogoutResponse::Success);
            }
        }
    }
}

pub(crate) fn tick_logout(
    mut query: Query<(Entity, &Client, &mut Logout)>,
    time: Res<Time>,
    mut writer: MessageWriter<ClientDisconnectedEvent>,
) {
    let delta = time.delta();
    for (entity, client, mut logout) in query.iter_mut() {
        logout.0.tick(delta);
        if logout.0.just_finished() {
            client.send(LogoutFinished);
            writer.write(ClientDisconnectedEvent(entity));
        }
    }
}
