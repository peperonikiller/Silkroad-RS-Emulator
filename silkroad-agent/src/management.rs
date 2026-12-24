pub(crate) mod admin;

use crate::comp::net::Client;
use crate::comp::Playing;
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::ProgressionWrites;
use crate::population::LoginQueue;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

/// The second warning, for a grace period that is longer than this.
const LAST_WARNING: Duration = Duration::from_secs(10);
/// Sessions close within a frame or two after the deadline. Do not wait for a
/// slot that is never given back.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

#[derive(Resource, Clone, Default)]
pub(crate) struct ShutdownRequest(Arc<AtomicBool>);

impl ShutdownRequest {
    pub(crate) fn request(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn requested(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// When the shutdown began, and whether the second warning is still to come.
#[derive(Default)]
pub(crate) struct Countdown(Option<(Duration, bool)>);

/// Run after the normal frame so disconnected characters have queued their saves.
pub(crate) fn stop_when_idle(
    request: Res<ShutdownRequest>,
    queue: Res<LoginQueue>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut writes: ResMut<ProgressionWrites>,
    mut countdown: Local<Countdown>,
    sessions: Query<Entity, With<Playing>>,
    clients: Query<&Client>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut exit: MessageWriter<AppExit>,
) {
    if !request.requested() {
        return;
    }
    let now = time.elapsed();
    let grace = Duration::from_secs(settings.shutdown_grace);
    let warn = |left: Duration| {
        let text = format!("The server is shutting down in {} seconds. Please log out.", left.as_secs());
        for client in &clients {
            client.send(ChatUpdate::new(ChatSource::Notice, text.clone()));
        }
    };
    // From here on the queue refuses new reservations.
    let idle = queue.drain();
    let (started, remind) = countdown.0.get_or_insert_with(|| {
        tracing::info!(grace = grace.as_secs(), "Shutdown requested");
        writes.begin_shutdown();
        if !idle && !grace.is_zero() {
            warn(grace);
        }
        (now, grace > LAST_WARNING)
    });
    if idle {
        exit.write(AppExit::Success);
        return;
    }
    let passed = now.saturating_sub(*started);
    if passed >= grace + CLOSE_LIMIT {
        tracing::error!("Some sessions did not close in time. Stopping without them.");
        exit.write(AppExit::error());
    } else if passed >= grace {
        for entity in &sessions {
            disconnect.write(ClientDisconnectedEvent(entity));
        }
    } else if *remind && grace - passed <= LAST_WARNING {
        *remind = false;
        warn(LAST_WARNING);
    }
}

/// Wait a limited time for the saves that are still queued. Returns whether
/// everything was stored.
pub(crate) fn finish_saves(runtime: &Runtime, tasks: &TaskCreator, lost: &AtomicUsize, limit: Duration) -> bool {
    let drained = runtime.block_on(async { tokio::time::timeout(limit, tasks.drain()).await.is_ok() });
    if !drained {
        tracing::error!(limit = limit.as_secs(), "Saves were still unfinished at the end of the shutdown");
    }
    let lost = lost.load(Ordering::Acquire);
    if lost > 0 {
        tracing::error!(accounts = lost, "Progress could not be saved during the shutdown");
    }
    drained && lost == 0
}

#[cfg(test)]
#[path = "management_tests.rs"]
mod tests;
