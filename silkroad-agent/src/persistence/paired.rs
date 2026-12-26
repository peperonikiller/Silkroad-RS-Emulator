//! One queue tail guards account reloads and character saves during
//! a wallet debit or a two-player exchange.
use super::queue::finished;
use super::{ProgressionWrites, TaskCreator, VitalWrites};
use std::collections::HashSet;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{oneshot, watch};

pub(crate) type PairedWrite<T> = BalanceWrite<T, 2>;

#[must_use = "keep the write until all affected wallets are reconciled"]
pub(crate) struct BalanceWrite<T, const N: usize> {
    pub result: oneshot::Receiver<T>,
    hold: BalanceHold,
}

impl<T, const N: usize> BalanceWrite<T, N> {
    /// Call after the result has been applied to the players, or their
    /// sessions have been discarded and can no longer save stale balances.
    pub fn release(self, _vitals: &mut VitalWrites) {
        drop(self.hold);
    }

    pub fn into_parts(self) -> (oneshot::Receiver<T>, BalanceHold) {
        (self.result, self.hold)
    }
}

/// Keeps snapshots from saving a balance that a transaction is changing.
/// Dropping it lets go, so it can live on the player until the final save.
#[must_use = "dropping the hold lets snapshots save this balance again"]
pub(crate) struct BalanceHold {
    held: HeldBalances,
    characters: Vec<u32>,
}

/// Keeps the wallet held until the player is gone, because only the next login
/// can tell which balance is stored.
#[derive(bevy::prelude::Component)]
pub(crate) struct HeldForReload(#[allow(dead_code)] pub BalanceHold);

impl Drop for BalanceHold {
    fn drop(&mut self) {
        let mut held = self.held.lock();
        for id in &self.characters {
            held.remove(id);
        }
    }
}

/// Includes the interval between COMMIT and applying its result in the world.
#[derive(Clone, Default)]
pub(super) struct HeldBalances(Arc<Mutex<HashSet<u32>>>);

impl HeldBalances {
    pub(super) fn contains(&self, character: u32) -> bool {
        self.lock().contains(&character)
    }

    fn lock(&self) -> MutexGuard<'_, HashSet<u32>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hold(&self, characters: &[u32]) -> Option<BalanceHold> {
        let mut held = self.lock();
        if characters.iter().any(|id| held.contains(id)) {
            return None;
        }
        held.extend(characters);
        Some(BalanceHold { held: self.clone(), characters: characters.to_vec() })
    }
}

impl ProgressionWrites {
    /// Reserve both queue tails together before yielding to an async task.
    /// Always collect old tails first to avoid waiting on our own barrier.
    pub(crate) fn enqueue_pair<T: Send + 'static>(
        &mut self,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        accounts: [i32; 2],
        characters: [u32; 2],
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Option<PairedWrite<T>> {
        if accounts[0] == accounts[1] || characters[0] == characters[1] {
            return None;
        }
        self.enqueue_balances(vitals, tasks, accounts, characters, operation)
    }

    pub(crate) fn enqueue_wallet<T: Send + 'static>(
        &mut self,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        account: i32,
        character: u32,
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Option<BalanceWrite<T, 1>> {
        self.enqueue_balances(vitals, tasks, [account], [character], operation)
    }

    /// A sale changes one wallet and may advance several accounts' job levels.
    pub(crate) fn enqueue_sale<T: Send + 'static>(
        &mut self, vitals: &mut VitalWrites, tasks: &TaskCreator, accounts: Vec<i32>, seller: u32,
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Option<BalanceWrite<T, 1>> {
        let accounts: HashSet<_> = accounts.into_iter().collect();
        self.enqueue_balances(vitals, tasks, accounts, [seller], operation)
    }

    fn enqueue_balances<T: Send + 'static, const N: usize>(
        &mut self,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        accounts: impl IntoIterator<Item = i32>,
        characters: [u32; N],
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Option<BalanceWrite<T, N>> {
        let hold = vitals.held_balances.hold(&characters)?;
        let (done, tail) = watch::channel(false);
        let previous: Vec<_> = accounts.into_iter().map(|user| self.reserve(user, tail.clone())).collect();
        let (reply, result) = oneshot::channel();
        tasks.spawn(async move {
            let mut lost = false;
            for (queue, state) in previous {
                finished(queue).await;
                lost |= state.failed();
            }
            // Never build on a balance or bag whose own save was lost.
            let outcome = if lost { None } else { Some(operation.await) };
            let _ = done.send(true);
            if let Some(outcome) = outcome {
                let _ = reply.send(outcome);
            }
        });
        Some(BalanceWrite { result, hold })
    }
}

#[test]
fn pair_joins_all_queues_and_holds_both_balances_until_reconciliation() {
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::runtime::Runtime;

    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut writes = ProgressionWrites::default();
            let mut vitals = VitalWrites::default();
            let mut barriers = Vec::new();
            for account in [1, 2] {
                let (open, wait) = oneshot::channel();
                barriers.push(open);
                drop(writes.enqueue(&tasks, account, wait));
            }
            let (allow, wait) = oneshot::channel();
            let (begin, mut started) = oneshot::channel();
            let mut pending = writes
                .enqueue_pair(&mut vitals, &tasks, [1, 2], [11, 22], async move {
                    begin.send(()).unwrap();
                    wait.await.unwrap();
                    123u32
                })
                .unwrap();
            assert!(writes
                .enqueue_pair(&mut vitals, &tasks, [2, 3], [22, 33], async {})
                .is_none());
            let mut later = [1, 2].map(|key| writes.enqueue(&tasks, key, async { 42 }));
            let unrelated = writes.enqueue(&tasks, 3, async { 7 });
            assert_eq!(unrelated.await.unwrap(), 7);
            for open in barriers {
                assert!(matches!(started.try_recv(), Err(oneshot::error::TryRecvError::Empty)));
                open.send(()).unwrap();
            }
            started.await.unwrap();
            assert!(later
                .iter_mut()
                .all(|r| matches!(r.try_recv(), Err(oneshot::error::TryRecvError::Empty))));
            allow.send(()).unwrap();
            for r in later {
                assert_eq!(r.await.unwrap(), 42);
            }
            assert_eq!((&mut pending.result).await.unwrap(), 123);
            assert!([11, 22].iter().all(|&id| vitals.held(id)));
            pending.release(&mut vitals);
            assert!(![11, 22].iter().any(|&id| vitals.held(id)));
            tasks.drain().await;
        })
        .await
        .unwrap();
    });
}

#[test]
fn a_wallet_stays_held_until_the_player_that_carries_the_hold_is_gone() {
    use bevy::prelude::*;
    use tokio::runtime::Runtime;

    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    let mut writes = ProgressionWrites::default();
    let mut vitals = VitalWrites::default();
    let (open, gate) = oneshot::channel();
    let write = writes.enqueue_wallet(&mut vitals, &tasks, 1, 11, gate).unwrap();
    let (mut result, hold) = write.into_parts();
    // The game loop only polls. It never waits for the database.
    assert!(matches!(result.try_recv(), Err(oneshot::error::TryRecvError::Empty)));
    let mut world = World::new();
    let player = world.spawn(HeldForReload(hold)).id();
    open.send(5).unwrap();
    assert_eq!(runtime.block_on(result).unwrap(), Ok(5));
    assert!(vitals.held(11), "the stored balance is not in the live pouch yet");
    assert!(writes.enqueue_wallet(&mut vitals, &tasks, 1, 11, async {}).is_none());
    world.despawn(player);
    assert!(!vitals.held(11));
}
