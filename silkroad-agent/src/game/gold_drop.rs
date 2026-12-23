//! Publish a public pile only after the matching wallet has paid for it.
use super::*;
use crate::persistence::{BalanceHold, BalanceWrite, WriteOutcome};
use silkroad_protocol::inventory::{InventoryOperationError as Error, GOLD_DROP_MAX};
use tokio::sync::oneshot::error::TryRecvError;

#[derive(Clone, Copy)]
pub(super) struct Request {
    pub player: Entity,
    pub account: i32,
    pub character: u32,
    pub position: Position,
    pub amount: u64,
}

struct Transfer {
    request: Request,
    write: BalanceWrite<WriteOutcome, 1>,
}

#[derive(Default)]
pub(crate) struct Pending(Vec<Transfer>);

fn debit(balance: u64, amount: u64) -> Result<i64, Error> {
    if !(1..=GOLD_DROP_MAX).contains(&amount) || balance > i64::MAX as u64 {
        return Err(Error::InvalidTarget);
    }
    balance
        .checked_sub(amount)
        .map(|after| after as i64)
        .ok_or(Error::NotEnoughGold)
}

impl Pending {
    pub(super) fn start(
        &mut self,
        request: Request,
        balance: u64,
        writes: &mut ProgressionWrites,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        db: &sqlx::PgPool,
    ) -> Result<(), Error> {
        let after = debit(balance, request.amount)?;
        let Request { account, character, .. } = request;
        let db = db.clone();
        let write = writes
            .enqueue_wallet(vitals, tasks, account, character, async move {
                // A stale wallet, wrong owner or replay must never produce another pile.
                let result = sqlx::query("UPDATE characters SET gold=$1 WHERE id=$2 AND user_id=$3 AND gold=$4")
                    .bind(after)
                    .bind(character as i32)
                    .bind(account)
                    .bind(balance as i64)
                    .execute(&db)
                    .await;
                WriteOutcome::of(result.map(|row| row.rows_affected()), character, "gold drop")
            })
            .ok_or(Error::Busy)?;
        self.0.push(Transfer { request, write });
        Ok(())
    }

    /// `reconcile` receives the hold on the wallet. Keep it with the player
    /// if the outcome is unknown.
    pub(super) fn finish(
        &mut self,
        mut publish: impl FnMut(Position, u32),
        mut reconcile: impl FnMut(Request, WriteOutcome, BalanceHold),
    ) {
        let mut index = 0;
        while index < self.0.len() {
            let outcome = match self.0[index].write.result.try_recv() {
                Err(TryRecvError::Empty) => {
                    index += 1;
                    continue;
                },
                result => result.unwrap_or(WriteOutcome::Uncertain),
            };
            let Transfer { request, write } = self.0.swap_remove(index);
            // A player may have disconnected since the debit. Use the original
            // position and keep publication independent of the client handle.
            if outcome == WriteOutcome::Stored {
                publish(request.position, request.amount as u32);
            }
            let (_, hold) = write.into_parts();
            reconcile(request, outcome, hold);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_game_base::{GlobalPosition, Heading};

    #[test]
    fn gold_drop_validates_native_bounds_before_subtracting() {
        assert!(matches!(debit(100, 0), Err(Error::InvalidTarget)));
        assert!(matches!(debit(100, 101), Err(Error::NotEnoughGold)));
        assert!(matches!(debit(u64::MAX, 1), Err(Error::InvalidTarget)));
        assert!(matches!(
            debit(GOLD_DROP_MAX + 1, GOLD_DROP_MAX + 1),
            Err(Error::InvalidTarget)
        ));
        assert_eq!(debit(1, 1).unwrap(), 0);
        assert_eq!(debit(GOLD_DROP_MAX + 7, GOLD_DROP_MAX).unwrap(), 7);
    }

    #[test]
    fn an_unknown_debit_publishes_no_pile_and_keeps_the_wallet_held() {
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let tasks = TaskCreator::from(runtime.clone());
        let mut vitals = VitalWrites::default();
        let mut writes = ProgressionWrites::default();
        let mut pending = Pending::default();
        let request = Request {
            player: Entity::PLACEHOLDER,
            account: 1,
            character: 11,
            amount: 25,
            position: Position::new(GlobalPosition(cgmath::Vector3::new(1., 2., 3.)), Heading(0.)),
        };
        for outcome in [WriteOutcome::Uncertain, WriteOutcome::Rejected, WriteOutcome::Stored] {
            let write = writes.enqueue_wallet(&mut vitals, &tasks, 1, 11, async move { outcome }).unwrap();
            runtime.block_on(writes.enqueue(&tasks, 1, async {})).unwrap();
            // The reply is sent right after the queue moves on.
            pending.0.push(Transfer { request, write });
            let (mut piles, mut replies) = (0, vec![]);
            while replies.is_empty() {
                pending.finish(|_, _| piles += 1, |_, outcome, hold| replies.push((outcome, hold)));
            }
            assert_eq!(replies[0].0, outcome);
            assert_eq!(piles, usize::from(outcome == WriteOutcome::Stored));
            assert!(vitals.held(11));
            drop(replies);
            assert!(!vitals.held(11));
        }
    }

    #[test]
    #[ignore = "requires disposable SILKROAD_TEST_DATABASE_URL, temporary wallet only"]
    fn gold_drop_serializes_saves_and_never_publishes_a_failed_or_duplicate_debit() {
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let tasks = TaskCreator::from(runtime.clone());
        runtime.block_on(async {
            let db = sqlx::postgres::PgPoolOptions::new()
                .max_connections(1)
                .after_connect(|conn, _| {
                    Box::pin(async move {
                        sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                        Ok(())
                    })
                })
                .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
                .await
                .unwrap();
            sqlx::raw_sql(
                "CREATE TEMP TABLE characters(id int PRIMARY KEY, user_id int, gold bigint CHECK(gold <> 9));
                INSERT INTO characters VALUES (11, 1, 40)",
            )
            .execute(&db)
            .await
            .unwrap();
            let mut vitals = VitalWrites::default();
            let mut writes = ProgressionWrites::default();
            let mut pending = Pending::default();
            let req = Request {
                player: Entity::PLACEHOLDER,
                account: 1,
                character: 11,
                amount: 25,
                position: Position::new(GlobalPosition(cgmath::Vector3::new(1., 2., 3.)), Heading(0.)),
            };
            let mut piles = vec![];
            // A preceding save must be visible to the debit. There is no
            // connected player in this test, including on the success path.
            let prior = db.clone();
            let _ = writes.enqueue(&tasks, 1, async move {
                sqlx::query("UPDATE characters SET gold=50")
                    .execute(&prior)
                    .await
                    .unwrap();
            });
            for (account, before, amount, paid) in [
                (1, 50, 25, true),
                (1, 50, 25, false),
                (2, 25, 10, false),
                (1, 25, 16, false),
            ] {
                let request = Request { account, amount, ..req };
                pending
                    .start(request, before, &mut writes, &mut vitals, &tasks, &db)
                    .unwrap();
                assert!(matches!(
                    pending.start(request, before, &mut writes, &mut vitals, &tasks, &db),
                    Err(Error::Busy)
                ));
                assert!(writes
                    .enqueue_pair(&mut vitals, &tasks, [1, 2], [11, 22], async {})
                    .is_none());
                let reconnect = db.clone();
                let balance = writes.enqueue(&tasks, account, async move {
                    sqlx::query_scalar::<_, i64>("SELECT gold FROM characters WHERE id=11")
                        .fetch_one(&reconnect)
                        .await
                        .unwrap()
                });
                assert_eq!(balance.await.unwrap(), 25);
                let mut replies = vec![];
                tokio::time::timeout(Duration::from_secs(5), async {
                    while replies.is_empty() {
                        pending.finish(|_, n| piles.push(n), |_, outcome, _| replies.push(outcome));
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
                assert_eq!(replies, [if paid { WriteOutcome::Stored } else { WriteOutcome::Rejected }]);
                pending.finish(
                    |_, _| panic!("duplicate pile"),
                    |_, _, _| panic!("duplicate reply"),
                );
                assert_eq!(piles, [25]);
            }
        });
    }
}
