//! One ordered save queue per account. A save is retried in place, so nothing
//! queued behind it can reach the database first. If it cannot be stored, the
//! queue is failed: later saves are dropped and the session is ended, which
//! leaves the database at the last consistent state.
use crate::comp::gold::GoldPouch;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::VitalWrites;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_agent_persistence::{CharacterReadError, CharacterWriteError};
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tracing::{error, warn};

const FIRST_RETRY: Duration = Duration::from_millis(100);
const LONGEST_RETRY: Duration = Duration::from_secs(5);
/// How long one save may keep failing before its session is ended.
const RETRY_BUDGET: Duration = Duration::from_secs(30);
/// How long a rejoin waits for the previous session before it is refused.
const JOIN_WAIT: Duration = Duration::from_secs(20);
/// Tries for a small transaction that the player is not waiting for.
const ROLLED_BACK_ATTEMPTS: u32 = 5;
/// A stalled database must not collect snapshots without bound.
const MAX_QUEUED_SAVES: usize = 512;

/// Whether repeating the same save can succeed without intervention.
pub(crate) trait SaveError: Display + Send {
    fn retryable(&self) -> bool;
}

impl SaveError for sqlx::Error {
    fn retryable(&self) -> bool {
        match self {
            // Invalid data, a violated constraint or a missing table or column.
            sqlx::Error::Database(error) => !error
                .code()
                .is_some_and(|code| ["22", "23", "42"].iter().any(|class| code.starts_with(class))),
            sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
            | sqlx::Error::Protocol(_)
            | sqlx::Error::PoolTimedOut
            | sqlx::Error::WorkerCrashed => true,
            _ => false,
        }
    }
}

impl SaveError for CharacterReadError {
    fn retryable(&self) -> bool {
        matches!(self, Self::Database(error) if error.retryable())
    }
}

impl SaveError for CharacterWriteError {
    fn retryable(&self) -> bool {
        matches!(self, Self::Database(error) if error.retryable())
    }
}

/// The result of a single statement that must not be repeated blindly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteOutcome {
    Stored,
    /// Nothing changed in the database.
    Rejected,
    /// The connection was lost before the answer. Only a reload can tell.
    Uncertain,
}

impl WriteOutcome {
    /// `changed` holds the affected rows of a statement that needs exactly one.
    pub(crate) fn of(changed: Result<u64, sqlx::Error>, character: u32, what: &str) -> Self {
        let outcome = match &changed {
            Ok(1) => Self::Stored,
            Ok(_) => Self::Rejected,
            // The statement was never sent.
            Err(sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed) => Self::Rejected,
            // The server rolled it back, unless it was going away itself.
            Err(sqlx::Error::Database(error))
                if !error.code().is_some_and(|code| code.starts_with("08") || code.starts_with("57P")) =>
            {
                Self::Rejected
            },
            Err(_) => Self::Uncertain,
        };
        if let Err(error) = changed {
            error!(%error, character, what, ?outcome, "Item or gold write failed");
        }
        outcome
    }
}

#[derive(Default)]
pub(super) struct QueueState {
    failed: AtomicBool,
    queued: AtomicUsize,
}

impl QueueState {
    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}

struct AccountQueue {
    tail: watch::Receiver<bool>,
    state: Arc<QueueState>,
}

impl AccountQueue {
    fn finished(&self) -> bool {
        // A closed channel means that the last job ended without reporting.
        *self.tail.borrow() || self.tail.has_changed().is_err()
    }
}

/// Every durable change of an account goes through here, including the load for
/// the next session, so that a rejoin sees everything the last one saved.
#[derive(Resource, Default)]
pub(crate) struct ProgressionWrites {
    accounts: HashMap<i32, AccountQueue>,
    joins_closed: bool,
    lost: Arc<AtomicUsize>,
}

pub(super) async fn finished(previous: Option<watch::Receiver<bool>>) {
    if let Some(mut previous) = previous {
        let _ = previous.wait_for(|finished| *finished).await;
    }
}

impl ProgressionWrites {
    /// Replace the tail of an account queue and return the one to wait for.
    pub(super) fn reserve(
        &mut self,
        account: i32,
        tail: watch::Receiver<bool>,
    ) -> (Option<watch::Receiver<bool>>, Arc<QueueState>) {
        match self.accounts.get_mut(&account) {
            Some(queue) => (Some(std::mem::replace(&mut queue.tail, tail)), queue.state.clone()),
            None => {
                let state = Arc::<QueueState>::default();
                self.accounts.insert(account, AccountQueue { tail, state: state.clone() });
                (None, state)
            },
        }
    }

    /// Queue an operation that validates the stored state itself and reports a
    /// result. It is never repeated. The receiver closes without a value when
    /// an earlier save of this account was lost.
    pub(crate) fn enqueue<T: Send + 'static>(
        &mut self,
        tasks: &TaskCreator,
        user_id: i32,
        work: impl Future<Output = T> + Send + 'static,
    ) -> oneshot::Receiver<T> {
        let (done, tail) = watch::channel(false);
        let (previous, state) = self.reserve(user_id, tail);
        let (reply, receiver) = oneshot::channel();
        tasks.spawn(async move {
            finished(previous).await;
            let result = if state.failed() { None } else { Some(work.await) };
            let _ = done.send(true);
            if let Some(result) = result {
                let _ = reply.send(result);
            }
        });
        receiver
    }

    /// Queue a save that is repeated until it is stored. A lost acknowledgement
    /// is also repeated, so `attempt` must write absolute values, not deltas.
    pub(crate) fn save<F, Fut, E>(&mut self, tasks: &TaskCreator, account: i32, what: &'static str, attempt: F)
    where
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), E>> + Send + 'static,
        E: SaveError + 'static,
    {
        self.save_within(tasks, account, what, RETRY_BUDGET, attempt);
    }

    fn save_within<F, Fut, E>(
        &mut self,
        tasks: &TaskCreator,
        account: i32,
        what: &'static str,
        budget: Duration,
        attempt: F,
    ) where
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), E>> + Send + 'static,
        E: SaveError + 'static,
    {
        let lost = self.lost.clone();
        if let Some(queue) = self.accounts.get(&account) {
            if queue.state.failed() {
                return;
            }
            if queue.state.queued.load(Ordering::Acquire) >= MAX_QUEUED_SAVES {
                fail(&queue.state, &lost, account, what);
                return;
            }
        }
        let (done, tail) = watch::channel(false);
        let (previous, state) = self.reserve(account, tail);
        state.queued.fetch_add(1, Ordering::AcqRel);
        tasks.spawn(async move {
            finished(previous).await;
            if !state.failed() {
                let work = store(&state, account, what, attempt);
                tokio::pin!(work);
                // Never cancel an attempt. Its statement could still arrive at
                // the database after a later save.
                let saved = match tokio::time::timeout(budget, &mut work).await {
                    Ok(saved) => saved,
                    Err(_) => {
                        fail(&state, &lost, account, what);
                        work.await
                    },
                };
                if !saved {
                    fail(&state, &lost, account, what);
                }
            }
            state.queued.fetch_sub(1, Ordering::AcqRel);
            let _ = done.send(true);
        });
    }

    /// Load a character only after everything that its previous session saved.
    /// The receiver closes without a value if that takes too long, if a save
    /// was lost and its session is not over yet, or if the server is stopping.
    pub(crate) fn enqueue_join<T: Send + 'static>(
        &mut self,
        tasks: &TaskCreator,
        account: i32,
        load: impl Future<Output = T> + Send + 'static,
    ) -> oneshot::Receiver<T> {
        self.join_within(tasks, account, JOIN_WAIT, load)
    }

    fn join_within<T: Send + 'static>(
        &mut self,
        tasks: &TaskCreator,
        account: i32,
        patience: Duration,
        load: impl Future<Output = T> + Send + 'static,
    ) -> oneshot::Receiver<T> {
        let (reply, receiver) = oneshot::channel();
        if self.joins_closed {
            return receiver;
        }
        let (done, tail) = watch::channel(false);
        let (previous, state) = self.reserve(account, tail);
        tasks.spawn(async move {
            let earlier = finished(previous);
            tokio::pin!(earlier);
            let in_time = tokio::time::timeout(patience, &mut earlier).await.is_ok();
            if in_time && !state.failed() {
                let loaded = load.await;
                let _ = done.send(true);
                let _ = reply.send(loaded);
            } else {
                warn!(account, "Refused a join while earlier saves were incomplete");
                drop(reply);
                if !in_time {
                    // Later work must still wait for the saves ahead of it.
                    earlier.await;
                }
                let _ = done.send(true);
            }
        });
        receiver
    }

    /// A ground gold pickup has no inventory row. Queue its balance on
    /// the same account tail as trades, even when the periodic save is far
    /// away. Never overwrite an unrelated balance to make a trade succeed.
    pub(crate) fn ground_gold(
        &mut self,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        pool: &PgPool,
        account: i32,
        character: u32,
        pouch: &mut GoldPouch,
        after: u64,
        monster_gold: bool,
    ) -> bool {
        let (Ok(old), Ok(new)) = (i64::try_from(pouch.amount()), i64::try_from(after)) else {
            return false;
        };
        if old == new || vitals.held(character) {
            return false;
        }
        let pool = pool.clone();
        self.save(tasks, account, "ground gold", move || {
            let pool = pool.clone();
            async move {
                let result = sqlx::query(
                    "UPDATE characters SET gold=$1 WHERE id=$2 AND user_id=$3 AND gold IN ($4, $1) RETURNING id",
                )
                .bind(new)
                .bind(character as i32)
                .bind(account)
                .bind(old)
                .fetch_optional(&pool)
                .await?;
                if result.is_none() {
                    error!(character, "Ground gold save did not match the stored wallet");
                }
                Ok::<_, sqlx::Error>(())
            }
        });
        if monster_gold {
            pouch.payment(after);
        } else {
            pouch.transfer(after);
        }
        true
    }

    pub(super) fn forget_finished(&mut self) {
        self.accounts.retain(|_, queue| queue.state.failed() || !queue.finished());
    }

    /// The server is stopping. Count the sessions that lose progress from here on.
    pub(crate) fn begin_shutdown(&mut self) {
        self.joins_closed = true;
        self.lost.store(0, Ordering::Release);
    }

    pub(crate) fn lost_sessions(&self) -> Arc<AtomicUsize> {
        self.lost.clone()
    }
}

fn fail(state: &QueueState, lost: &AtomicUsize, account: i32, what: &str) {
    if !state.failed.swap(true, Ordering::AcqRel) {
        lost.fetch_add(1, Ordering::AcqRel);
        error!(account, what, "Could not save, dropping later saves and ending the session");
    }
}

async fn store<F, Fut, E>(state: &QueueState, account: i32, what: &str, mut attempt: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<(), E>>,
    E: SaveError,
{
    let mut delay = FIRST_RETRY;
    loop {
        match attempt().await {
            Ok(()) => return true,
            Err(error) if error.retryable() => warn!(%error, account, what, "Save failed, retrying"),
            Err(error) => {
                error!(%error, account, what, "Save was rejected");
                return false;
            },
        }
        if state.failed() {
            return false;
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(LONGEST_RETRY);
        if state.failed() {
            return false;
        }
    }
}

/// Repeat a transaction that reported a temporary error before its commit, and
/// so changed nothing. The caller must report an unknown commit as a success
/// value, because repeating that could apply the change twice.
pub(crate) async fn retry_rolled_back<T, F, Fut, E>(mut attempt: F) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
    E: SaveError,
{
    let mut delay = FIRST_RETRY;
    for _ in 1..ROLLED_BACK_ATTEMPTS {
        match attempt().await {
            Err(error) if error.retryable() => warn!(%error, "Transaction was rolled back, retrying"),
            result => return result,
        }
        tokio::time::sleep(delay).await;
        delay *= 2;
    }
    attempt().await
}

/// A session whose saves were lost would drift further from the database with
/// every action. End it, then let the account load the stored state again.
pub(super) fn end_failed_sessions(
    mut writes: ResMut<ProgressionWrites>,
    players: Query<(Entity, &Player, Option<&Client>)>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    if !writes.accounts.values().any(|queue| queue.state.failed()) {
        return;
    }
    let mut online = HashSet::new();
    for (entity, player, client) in &players {
        let account = player.user.id;
        if writes.accounts.get(&account).is_some_and(|queue| queue.state.failed()) {
            online.insert(account);
            if let Some(client) = client {
                client.send(ChatUpdate::new(
                    ChatSource::Notice,
                    "Your progress could not be saved. Please sign in again.".to_owned(),
                ));
            }
            disconnect.write(ClientDisconnectedEvent(entity));
        }
    }
    writes
        .accounts
        .retain(|account, queue| !queue.state.failed() || online.contains(account) || !queue.finished());
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
