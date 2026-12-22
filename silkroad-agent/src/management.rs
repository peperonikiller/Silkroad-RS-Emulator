use crate::population::LoginQueue;
use bevy::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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

/// Run after the normal frame so disconnected characters have queued their saves.
pub(crate) fn stop_when_idle(request: Res<ShutdownRequest>, queue: Res<LoginQueue>, mut exit: MessageWriter<AppExit>) {
    if request.requested() && queue.drain() {
        exit.write(AppExit::Success);
    }
}
