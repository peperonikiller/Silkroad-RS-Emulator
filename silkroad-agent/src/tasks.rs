use bevy::prelude::*;
use std::future::Future;
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::oneshot::Receiver;
use tokio::task::JoinHandle;
use tokio_util::task::TaskTracker;

#[derive(Resource, Clone)]
pub(crate) struct TaskCreator(Arc<Runtime>, TaskTracker);

impl From<Arc<Runtime>> for TaskCreator {
    fn from(runtime: Arc<Runtime>) -> Self {
        TaskCreator(runtime, TaskTracker::new())
    }
}

impl TaskCreator {
    pub(crate) fn idle(&self) -> bool {
        self.1.is_empty()
    }

    pub fn spawn<F>(&self, task: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send,
    {
        self.1.spawn_on(task, self.0.handle())
    }

    pub async fn drain(&self) {
        self.1.close();
        self.1.wait().await;
    }

    pub fn create_task<F>(&self, task: F) -> Receiver<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send,
    {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.spawn(async move {
            let result = task.await;
            let _ = sender.send(result);
        });
        receiver
    }
}
