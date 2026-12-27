//! A player drop becomes public only after the source slot has been committed.
use super::*;
use crate::persistence::WriteOutcome;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(super) fn validate(inv: &Inventory, raw: u8) -> Result<(MainInventorySlot, Item), InventoryOperationError> {
    let Ok(slot @ MainInventorySlot::Bag(_)) = inv.slot_from_raw(raw) else {
        return Err(InventoryOperationError::InvalidTarget);
    };
    let item = *inv.get_item_at(slot).ok_or(InventoryOperationError::InvalidTarget)?;
    check(&item)?;
    Ok((slot, item))
}

/// Whether an item may lie on the ground for everybody.
pub(crate) fn check(item: &Item) -> Result<(), InventoryOperationError> {
    let reference = item.reference;
    if !reference.public_drop
        || !reference.allows_ground_loot()
        || !reference.common.service
        // The ground spawn layout for Fellow gear has not been verified.
        || matches!(ObjectType::from_type_id(&reference.common.type_id), Some(ObjectType::Item(ObjectItem::Pet(_))))
        || crate::game::quest::is_quest_item(item)
        || crate::game::companions::is_used_scroll(item)
        // They belong into a transport, and the ground spawn has one more field.
        || crate::game::companions::is_trade_goods(reference)
        || !matches!(
            item.type_data,
            ItemTypeData::Equipment { .. } | ItemTypeData::Consumable { amount: 1.. }
        )
        || item.stack_size() > reference.max_stack_size.max(1)
    {
        return Err(InventoryOperationError::Indisposable);
    }
    Ok(())
}

pub(super) async fn commit(pool: &sqlx::PgPool, character: u32, slot: u8, item: Item) -> WriteOutcome {
    // NULL is full condition on gear. Only legacy consumable grants may also use zero for no durability.
    let result = sqlx::query(
        "DELETE FROM character_items WHERE character_id=$1 AND slot=$2 AND item_obj_id=$3 AND amount=$4
         AND COALESCE(upgrade_level,0)=$5 AND COALESCE(variance,0)=$6
         AND (durability IS NOT DISTINCT FROM $7 OR ($11 AND durability=0))
         AND magic=$8 AND advanced=$9 AND sockets=$10",
    )
    .bind(character as i32)
    .bind(i16::from(silkroad_agent_persistence::storage_slot(slot)))
    .bind(item.reference.common.ref_id as i32)
    .bind(item.type_data.amount() as i16)
    .bind(item.type_data.upgrade_level().unwrap_or_default() as i16)
    .bind(item.variance.unwrap_or_default() as i64)
    .bind(item.type_data.durability().map(|v| v as i32))
    .bind(item.saved_magic())
    .bind(i16::from(item.advanced))
    .bind(item.sockets.as_slice())
    .bind(matches!(item.type_data, ItemTypeData::Consumable { .. }))
    .execute(pool)
    .await;
    WriteOutcome::of(result.map(|row| row.rows_affected()), character, "public item drop")
}

/// Unlock the bag after the drop. Returns nothing and keeps it locked if only a
/// reload can tell what is stored.
pub(super) fn settle(
    inventory: &mut PlayerInventory,
    slot: MainInventorySlot,
    outcome: WriteOutcome,
) -> Option<InventoryOperationResult> {
    let reply = match outcome {
        WriteOutcome::Stored => {
            // The slot is locked from validation through the DELETE. Do not queue another removal.
            let mut next = inventory.preview();
            next.remove_from_slot(slot);
            inventory.apply_quest_inventory(next);
            InventoryOperationResult::Success(InventoryOperationResponseData::DropItem { slot: slot.into() })
        },
        WriteOutcome::Rejected => InventoryOperationResult::Failure(InventoryOperationError::Busy),
        WriteOutcome::Uncertain => return None,
    };
    inventory.quest_pending = false;
    Some(reply)
}

struct Transfer {
    player: Entity,
    character: u32,
    slot: MainInventorySlot,
    spawn: SpawnDrop,
    result: Receiver<WriteOutcome>,
}

#[derive(Default)]
pub(crate) struct Pending(Vec<Transfer>);

impl Pending {
    pub(super) fn push(
        &mut self,
        player: Entity,
        character: u32,
        slot: MainInventorySlot,
        item: Item,
        position: Position,
        result: Receiver<WriteOutcome>,
    ) {
        let mut spawn = SpawnDrop::new(item, &position, None);
        spawn.fallback_y = position.as_protocol().pos_y;
        self.0.push(Transfer {
            player,
            character,
            slot,
            spawn,
            result,
        });
    }

    pub(super) fn finish(
        &mut self,
        out: &mut MessageWriter<SpawnDrop>,
        mut reply: impl FnMut(Entity, u32, MainInventorySlot, WriteOutcome),
    ) {
        let mut i = 0;
        while i < self.0.len() {
            let outcome = match self.0[i].result.try_recv() {
                Err(TryRecvError::Empty) => {
                    i += 1;
                    continue;
                },
                v => v.unwrap_or(WriteOutcome::Uncertain),
            };
            let transfer = self.0.swap_remove(i);
            reply(transfer.player, transfer.character, transfer.slot, outcome);
            // A disconnect after confirmation does not cancel a committed drop.
            // An unknown result publishes nothing, or the item could exist twice.
            if outcome == WriteOutcome::Stored {
                out.write(transfer.spawn);
            }
        }
    }
}
