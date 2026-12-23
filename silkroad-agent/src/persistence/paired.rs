//! One queue tail guards account reloads and character saves during
//! a wallet debit or a two-player exchange.
use super::{ProgressionWrites, TaskCreator, VitalWrites};
use std::future::Future;
use tokio::sync::{oneshot, watch};

pub(crate) type PairedWrite<T> = BalanceWrite<T, 2>;

#[must_use = "keep the write until all affected wallets are reconciled"]
pub(crate) struct BalanceWrite<T, const N: usize> {
    pub result: oneshot::Receiver<T>,
    characters: [u32; N],
}

impl<T, const N: usize> BalanceWrite<T, N> {
    /// Call after the result has been applied to the players, or their
    /// sessions have been discarded and can no longer save stale balances.
    pub fn release(self, vitals: &mut VitalWrites) {
        for id in self.characters {
            vitals.held_balances.remove(&id);
        }
    }
}

impl ProgressionWrites {
    /// Reserve four queue tails together before yielding to an async task.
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

    fn enqueue_balances<T: Send + 'static, const N: usize>(
        &mut self,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        accounts: [i32; N],
        characters: [u32; N],
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Option<BalanceWrite<T, N>> {
        if characters.iter().any(|id| vitals.held_balances.contains(id)) {
            return None;
        }
        let (done, tail) = watch::channel(false);
        let previous = accounts.map(|user| self.0.insert(user, tail.clone()));
        let saves = characters.map(|id| {
            vitals.held_balances.insert(id);
            let mut waiting = tail.clone();
            vitals.pending.insert(
                id,
                tasks.spawn(async move {
                    let _ = waiting.wait_for(|finished| *finished).await;
                }),
            )
        });
        let result = tasks.create_task(async move {
            for mut queue in previous.into_iter().flatten() {
                let _ = queue.wait_for(|finished| *finished).await;
            }
            for save in saves.into_iter().flatten() {
                let _ = save.await;
            }
            let result = operation.await;
            let _ = done.send(true);
            result
        });
        Some(BalanceWrite { result, characters })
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
            for (account, character) in [(1, 11), (2, 22)] {
                let (open, wait) = oneshot::channel();
                barriers.push(open);
                drop(writes.enqueue(&tasks, account, wait));
                let (open, wait) = oneshot::channel();
                barriers.push(open);
                vitals.pending.insert(
                    character,
                    tasks.spawn(async move {
                        wait.await.unwrap();
                    }),
                );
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
            assert_eq!(vitals.held_balances.len(), 2);
            pending.release(&mut vitals);
            assert!(vitals.held_balances.is_empty());
            tasks.drain().await;
        })
        .await
        .unwrap();
    });
}
