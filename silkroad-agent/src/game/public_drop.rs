//! A player drop becomes public only after the source slot has been committed.
use super::*;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(super) fn validate(inv: &Inventory, raw: u8) -> Result<(MainInventorySlot, Item), InventoryOperationError> {
    let Ok(slot @ MainInventorySlot::Bag(_)) = inv.slot_from_raw(raw) else {
        return Err(InventoryOperationError::InvalidTarget);
    };
    let item = *inv.get_item_at(slot).ok_or(InventoryOperationError::InvalidTarget)?;
    let reference = item.reference;
    if !reference.public_drop
        || !reference.common.service
        // The ground spawn layout for Fellow gear has not been verified.
        || matches!(ObjectType::from_type_id(&reference.common.type_id), Some(ObjectType::Item(ObjectItem::Pet(_))))
        || crate::game::quest::is_quest_item(&item)
        || !matches!(
            item.type_data,
            ItemTypeData::Equipment { .. } | ItemTypeData::Consumable { amount: 1.. }
        )
        || item.stack_size() > reference.max_stack_size.max(1)
    {
        return Err(InventoryOperationError::Indisposable);
    }
    Ok((slot, item))
}

pub(super) async fn commit(pool: &sqlx::PgPool, character: u32, slot: u8, item: Item) -> bool {
    let result = sqlx::query(
        "DELETE FROM character_items WHERE character_id=$1 AND slot=$2 AND item_obj_id=$3 AND amount=$4
         AND COALESCE(upgrade_level,0)=$5 AND COALESCE(variance,0)=$6 AND COALESCE(durability,0)=$7 AND magic=$8 AND advanced=$9 AND sockets=$10",
    )
    .bind(character as i32)
    .bind(i16::from(silkroad_agent_persistence::storage_slot(slot)))
    .bind(item.reference.common.ref_id as i32)
    .bind(item.type_data.amount() as i16)
    .bind(item.type_data.upgrade_level().unwrap_or_default() as i16)
    .bind(item.variance.unwrap_or_default() as i64)
    .bind(item.type_data.durability().unwrap_or_default() as i32)
    .bind(item.saved_magic())
    .bind(i16::from(item.advanced))
    .bind(item.sockets.as_slice())
    .execute(pool)
    .await;
    match result {
        Ok(row) => row.rows_affected() == 1,
        Err(error) => {
            tracing::error!(%error, "Could not commit public item drop");
            false
        },
    }
}

struct Transfer {
    player: Entity,
    character: u32,
    slot: MainInventorySlot,
    spawn: SpawnDrop,
    result: Receiver<bool>,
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
        result: Receiver<bool>,
    ) {
        let mut spawn = SpawnDrop::new(item, position.location(), None);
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
        mut reply: impl FnMut(Entity, u32, MainInventorySlot, bool),
    ) {
        let mut i = 0;
        while i < self.0.len() {
            let ok = match self.0[i].result.try_recv() {
                Err(TryRecvError::Empty) => {
                    i += 1;
                    continue;
                },
                v => v.unwrap_or(false),
            };
            let transfer = self.0.swap_remove(i);
            reply(transfer.player, transfer.character, transfer.slot, ok);
            // A disconnect after confirmation does not cancel a committed drop.
            if ok {
                out.write(transfer.spawn);
            }
        }
    }
}
