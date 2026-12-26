//! Split only after the source and new slot have been committed together.
use super::*;
use crate::persistence::WriteOutcome;
use silkroad_agent_persistence::storage_slot;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[derive(Clone, Copy)]
pub(super) struct Split {
    pub source: u8,
    pub target: u8,
    pub amount: u16,
}

impl Split {
    pub(super) async fn commit(self, pool: &sqlx::PgPool, character: u32, item: Item) -> WriteOutcome {
        let ItemTypeData::Consumable { amount: total } = item.type_data else {
            return WriteOutcome::Rejected;
        };
        if self.amount == 0 || self.amount >= total || total > i16::MAX as u16 {
            return WriteOutcome::Rejected;
        }
        // A split copies the live consumable into both slots. Match the bag
        // checkout rules, including old grants with zero durability.
        // One statement. A stale source produces no rows, and a conflict on
        // the new slot rolls back the decrement without replacing anything.
        let result = sqlx::query(
            "WITH moved AS (
                UPDATE character_items SET amount = amount - $4::smallint
                 WHERE character_id = $1 AND slot = $2 AND item_obj_id = $3
                   AND amount = $5 AND variance IS NOT DISTINCT FROM $6
                   AND upgrade_level = 0 AND COALESCE(durability, 0) = 0
                   AND magic = $8 AND advanced = $9 AND sockets = $10
                 RETURNING character_id, item_obj_id, variance, durability, magic, advanced, sockets
             )
             INSERT INTO character_items
                 (character_id, item_obj_id, upgrade_level, variance, durability, slot, amount, magic, advanced, sockets)
             SELECT character_id, item_obj_id, 0, variance, durability, $7, $4, magic, advanced, sockets FROM moved",
        )
        .bind(character as i32)
        .bind(i16::from(storage_slot(self.source)))
        .bind(item.reference.common.ref_id as i32)
        .bind(self.amount as i16)
        .bind(total as i16)
        .bind(item.variance.map(|v| v as i64))
        .bind(i16::from(storage_slot(self.target)))
        .bind(item.saved_magic())
        .bind(i16::from(item.advanced))
        .bind(item.sockets.as_slice())
        .execute(pool)
        .await;
        WriteOutcome::of(result.map(|row| row.rows_affected()), character, "stack split")
    }
}

pub(crate) struct Pending {
    pub(super) player: Entity,
    pub(super) character: u32,
    split: Split,
    next: Option<Inventory>,
    result: Receiver<WriteOutcome>,
}

impl Pending {
    pub(super) fn new(
        player: Entity, character: u32, split: Split, next: Inventory, result: Receiver<WriteOutcome>,
    ) -> Self {
        Self { player, character, split, next: Some(next), result }
    }

    pub(super) fn poll(&mut self) -> Option<WriteOutcome> {
        match self.result.try_recv() {
            Err(TryRecvError::Empty) => None,
            result => Some(result.unwrap_or(WriteOutcome::Uncertain)),
        }
    }

    /// Unlock the bag with the settled content. Returns nothing and keeps it
    /// locked if only a reload can tell what is stored.
    pub(super) fn settle(&mut self, inventory: &mut PlayerInventory, outcome: WriteOutcome) -> Option<InventoryOperationResult> {
        let reply = match outcome {
            WriteOutcome::Stored => {
                inventory.apply_quest_inventory(self.next.take()?);
                InventoryOperationResult::Success(self.reply())
            },
            WriteOutcome::Rejected => InventoryOperationResult::Failure(InventoryOperationError::Busy),
            WriteOutcome::Uncertain => return None,
        };
        inventory.quest_pending = false;
        Some(reply)
    }

    fn reply(&self) -> InventoryOperationResponseData {
        InventoryOperationResponseData::move_item(self.split.source, self.split.target, self.split.amount)
    }
}
