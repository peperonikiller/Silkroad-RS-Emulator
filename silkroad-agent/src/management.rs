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
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

/// The second warning, for a grace period that is longer than this.
const LAST_WARNING: Duration = Duration::from_secs(10);
/// Sessions close within a frame or two after the deadline. Do not wait for a
/// slot that is never given back.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

#[derive(Resource, Clone, Default)]
pub(crate) struct ShutdownRequest {
    requested: Arc<AtomicBool>,
    offline_pause: Arc<Mutex<Option<Instant>>>,
}

impl ShutdownRequest {
    pub(crate) fn request(&self) {
        self.requested.store(true, Ordering::Release);
    }

    pub(crate) fn requested(&self) -> bool {
        self.requested.load(Ordering::Acquire)
    }

    // Only the trusted shard sends these notices. A warning must never
    // request shutdown itself. Expire the guard if maintenance is abandoned.
    pub(crate) fn observe_notice(&self, text: &str, now: Instant) {
        let text = text.trim().to_ascii_lowercase();
        let mut pause = self.offline_pause.lock().unwrap();
        if matches!(text.trim_end_matches('.'), "server restart cancelled" | "server restart canceled"
            | "scheduled server restart cancelled" | "scheduled server restart canceled") {
            *pause = None;
            return;
        }
        let Some(rest) = ["scheduled server restart in ", "rusty will restart in ", "rustyroad will restart in ",
            "server restart in ", "server will restart in ", "server restarting in ", "the server is shutting down in "]
            .iter().find_map(|prefix| text.strip_prefix(prefix)) else { return };
        let mut parts = rest.split_ascii_whitespace();
        let Some(count) = parts.next().and_then(|s| s.parse::<u64>().ok()) else { return };
        let secs = match parts.next().unwrap_or("").trim_end_matches(['.', ',', '!', ':']) {
            "second" | "seconds" | "sec" | "secs" => count,
            "minute" | "minutes" | "min" | "mins" => count.saturating_mul(60),
            _ => return,
        };
        if (1..=3600).contains(&secs) {
            *pause = Some(now + Duration::from_secs(secs + 30));
        }
    }

    pub(crate) fn offline_paused(&self, now: Instant) -> bool {
        self.requested() || self.offline_pause.lock().unwrap().is_some_and(|until| now < until)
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
