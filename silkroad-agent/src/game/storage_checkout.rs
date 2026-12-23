//! Personal storage uses a shared account inventory. Check the affected cells
//! under the same transaction as the character's backpack and deposit fee.
use super::*;
use crate::game::chest::{apply_chest_slots, ChestGold, ChestSlotDbOp};

#[derive(Clone)]
pub(super) enum StorageEdit {
    Gold(ChestGold),
    Items {
        capacity: u8,
        slots: Vec<i16>,
        expected: Vec<Stored>,
        ops: Vec<ChestSlotDbOp>,
        bag_slot: Option<i16>,
        fee: u64,
    },
}

impl Draft {
    pub(in crate::game::inventory) fn storage_items(
        inventory: &PlayerInventory,
        gold: GoldPouch,
        chest: &AccountChest,
        request: InventoryOperationRequest,
        highest_level: u8,
    ) -> Result<(Self, Receipt), InventoryOperationError> {
        use InventoryOperationError::InvalidTarget;

        let mut draft = Self::new(inventory, gold);
        let mut preview = chest.clone();
        let (reply, ops, bag_slot) = match request {
            InventoryOperationRequest::MoveChest {
                source, target, amount, ..
            } => {
                let (moved, ops) = preview.move_within(source, target, amount)?;
                let reply = InventoryOperationResponseData::MoveChest {
                    source_slot: source,
                    target_slot: target,
                    amount: moved,
                };
                (reply, ops, None)
            },
            InventoryOperationRequest::DepositItem {
                inventory_slot,
                chest_slot,
                ..
            } => {
                let bag = inventory.slot_from_raw(inventory_slot).map_err(|_| InvalidTarget)?;
                let ops =
                    preview.deposit_with_fee(&mut draft.inventory, bag, chest_slot, &mut draft.gold, highest_level)?;
                let reply = InventoryOperationResponseData::DepositItem {
                    inventory_slot,
                    chest_slot,
                };
                (reply, ops, Some(i16::from(storage_slot(inventory_slot))))
            },
            InventoryOperationRequest::WithdrawItem {
                inventory_slot,
                chest_slot,
                ..
            } => {
                let bag = inventory.slot_from_raw(inventory_slot).map_err(|_| InvalidTarget)?;
                let ops = preview.withdraw_to_inventory(&mut draft.inventory, chest_slot, bag)?;
                let reply = InventoryOperationResponseData::WithdrawItem {
                    chest_slot,
                    inventory_slot,
                };
                (reply, ops, Some(i16::from(storage_slot(inventory_slot))))
            },
            _ => return Err(InvalidTarget),
        };
        // Include empty targets in the query. A new occupant since the
        // snapshot must prevent the upsert just as a changed source does.
        if ops.iter().any(|op| {
            matches!(op, ChestSlotDbOp::Upsert { item, .. }
            if !(1..=i16::MAX as u32).contains(&item.type_data.amount()))
        }) {
            return Err(InvalidTarget);
        }
        let mut slots: Vec<_> = ops.iter().map(|op| i16::from(op.slot())).collect();
        slots.sort_unstable();
        let expected = observed(chest, &slots);
        draft.storage = Some(StorageEdit::Items {
            capacity: chest.capacity(),
            slots,
            expected,
            ops,
            bag_slot,
            fee: gold.amount() - draft.gold.amount(),
        });
        Ok((draft, Receipt::Trade(reply)))
    }
}

fn observed(chest: &AccountChest, slots: &[i16]) -> Vec<Stored> {
    slots
        .iter()
        .filter_map(|&slot| chest.get_item(slot as u8).map(|item| Stored::at(slot, item)))
        .collect()
}

impl StorageEdit {
    pub(super) fn valid(&self, bag: &[i16], before: u64, after: u64) -> bool {
        match self {
            Self::Gold(gold) => bag.is_empty() && gold.conserves(before, after),
            Self::Items { bag_slot, fee, .. } => bag_slot.as_slice() == bag && before.checked_sub(*fee) == Some(after),
        }
    }

    pub(super) fn matches(&self, chest: &AccountChest) -> bool {
        match self {
            Self::Gold(gold) => gold.matches(chest),
            Self::Items {
                capacity,
                slots,
                expected,
                ..
            } => *capacity == chest.capacity() && observed(chest, slots) == *expected,
        }
    }

    pub(super) fn apply(self, chest: &mut AccountChest) {
        match self {
            Self::Gold(gold) => gold.apply(chest),
            Self::Items { ops, .. } => chest.accept_slots(ops),
        }
    }

    pub(super) async fn write(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        account: i32,
    ) -> Result<bool, sqlx::Error> {
        match self {
            Self::Gold(gold) => gold.write(tx, account).await,
            Self::Items {
                capacity,
                slots,
                expected,
                ops,
                ..
            } => {
                let size =
                    sqlx::query_scalar::<_, i16>("SELECT capacity FROM account_chest WHERE user_id=$1 FOR UPDATE")
                        .bind(account)
                        .fetch_optional(&mut **tx)
                        .await?;
                if size != Some(i16::from(*capacity)) {
                    return Ok(false);
                }
                let actual = sqlx::query_as::<_, Stored>(
                    "SELECT slot, item_obj_id, amount, upgrade_level, variance, durability, magic, advanced, sockets
                     FROM account_chest_items WHERE user_id=$1 AND slot = ANY($2) ORDER BY slot FOR UPDATE",
                )
                .bind(account)
                .bind(slots)
                .fetch_all(&mut **tx)
                .await?;
                if actual != *expected {
                    return Ok(false);
                }
                apply_chest_slots(tx, account, ops).await?;
                Ok(true)
            },
        }
    }
}
