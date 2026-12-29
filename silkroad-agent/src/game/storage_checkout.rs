//! Personal storage uses a shared account inventory. Check the affected cells
//! under the same transaction as the character's backpack and deposit fee.
use super::*;
use crate::game::chest::{apply_chest_slots, ChestGold, ChestSlotDbOp};
use crate::game::guild_storage::GuildStorage;

/// Personal storage is free at this level. Whether guild storage has a fee is
/// unknown, so nobody pays one.
const NO_FEE_LEVEL: u8 = 1;

#[derive(Clone)]
pub(super) enum StorageEdit {
    Gold(ChestGold),
    Items {
        capacity: u8,
        slots: Vec<i16>,
        expected: Vec<ExpectedItem>,
        ops: Vec<ChestSlotDbOp>,
        bag_slot: Option<i16>,
        fee: u64,
    },
}

impl Draft {
    /// Guild storage keeps the Media restrictions even when the account
    /// chest accepts character-bound items. Guild deposits are free.
    pub(in crate::game::inventory) fn guild_storage(
        inventory: &PlayerInventory,
        gold: GoldPouch,
        storage: &GuildStorage,
        request: InventoryOperationRequest,
    ) -> Result<(Self, Receipt), InventoryOperationError> {
        use InventoryOperationRequest as Ask;
        use InventoryOperationResponseData as Done;
        let request = match request {
            Ask::MoveGuild { source, target, amount, npc_unique_id } => {
                Ask::MoveChest { source, target, amount, npc_unique_id }
            },
            Ask::DepositGuildItem { inventory_slot, chest_slot, npc_unique_id } => {
                Ask::DepositItem { inventory_slot, chest_slot, npc_unique_id }
            },
            Ask::WithdrawGuildItem { chest_slot, inventory_slot, npc_unique_id } => {
                Ask::WithdrawItem { chest_slot, inventory_slot, npc_unique_id }
            },
            Ask::DepositGuildGold { amount } => Ask::DepositGold { amount },
            Ask::WithdrawGuildGold { amount } => Ask::WithdrawGold { amount },
            _ => return Err(InventoryOperationError::InvalidTarget),
        };
        // Withdrawing onto a different or full stack deposits the bag item too.
        if let Ask::DepositItem { inventory_slot, chest_slot, .. }
        | Ask::WithdrawItem { inventory_slot, chest_slot, .. } = request
        {
            let slot = inventory.slot_from_raw(inventory_slot).map_err(|_| InventoryOperationError::InvalidTarget)?;
            if let Some(item) = inventory.get_item_at(slot) {
                let deposit = matches!(request, Ask::DepositItem { .. })
                    || storage.room.get_item(chest_slot).is_some_and(|stored| {
                        !AccountChest::can_stack(stored, item) || item.is_max_stacked()
                    });
                if deposit && (!item.reference.can_store || crate::game::quest::is_quest_item(item)) {
                    return Err(InventoryOperationError::InvalidStorageItem);
                }
            }
        }
        let (mut draft, receipt) = match request {
            Ask::DepositGold { .. } | Ask::WithdrawGold { .. } => {
                Self::storage_gold(inventory, gold, &storage.room, request)?
            },
            _ => Self::storage_at(inventory, gold, &storage.room, request, NO_FEE_LEVEL)?,
        };
        if draft.pet_transfer.is_some() {
            return Err(InventoryOperationError::InvalidStorageItem);
        }
        draft.guild = Some(storage.guild);
        let Receipt::Trade(reply) = receipt else { return Err(InventoryOperationError::InvalidTarget) };
        let reply = match reply {
            Done::MoveChest { source_slot, target_slot, amount } => Done::MoveGuild { source_slot, target_slot, amount },
            Done::DepositItem { inventory_slot, chest_slot } => Done::DepositGuildItem { inventory_slot, chest_slot },
            Done::WithdrawItem { chest_slot, inventory_slot } => Done::WithdrawGuildItem { chest_slot, inventory_slot },
            Done::DepositGold { amount } => Done::DepositGuildGold { amount },
            Done::WithdrawGold { amount } => Done::WithdrawGuildGold { amount },
            _ => return Err(InventoryOperationError::InvalidTarget),
        };
        Ok((draft, Receipt::Trade(reply)))
    }

    pub(in crate::game::inventory) fn storage_items(
        inventory: &PlayerInventory,
        gold: GoldPouch,
        chest: &AccountChest,
        request: InventoryOperationRequest,
        highest_level: u8,
    ) -> Result<(Self, Receipt), InventoryOperationError> {
        let mut request = request;
        if let InventoryOperationRequest::DepositItem { inventory_slot, ref mut chest_slot, .. } = request {
            // 1.696 Ctrl-click scans only the current 30-cell tab. On a full
            // tab it sends the first cell, indistinguishable from a drag there.
            const PAGE: u8 = 30;
            let start = *chest_slot;
            let end = start.saturating_add(PAGE).min(chest.capacity());
            if start % PAGE == 0 && start < end && (start..end).all(|s| chest.get_item(s).is_some()) {
                let bag = inventory.slot_from_raw(inventory_slot).map_err(|_| InventoryOperationError::InvalidTarget)?;
                let item = inventory.get_item_at(bag).ok_or(InventoryOperationError::InvalidTarget)?;
                let merges = chest.get_item(start).is_some_and(|stored|
                    AccountChest::can_stack(item, stored) && !stored.is_max_stacked());
                if !merges {
                    *chest_slot = (end..chest.capacity()).chain(0..start)
                        .find(|&s| chest.get_item(s).is_none())
                        .ok_or(InventoryOperationError::InventoryFull)?;
                }
            }
        }
        Self::storage_at(inventory, gold, chest, request, highest_level)
    }

    fn storage_at(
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
        // Either direction can exchange two occupied slots. Capture both
        // scrolls before writing the chest or changing the live keeper.
        if let InventoryOperationRequest::DepositItem { inventory_slot, .. }
        | InventoryOperationRequest::WithdrawItem { inventory_slot, .. } = request
        {
            let slot = inventory.slot_from_raw(inventory_slot).map_err(|_| InvalidTarget)?;
            draft.pet_transfer = pet_storage::Transfer::plan(
                inventory.get_item_at(slot),
                draft.inventory.get_item_at(slot),
            )?;
        }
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

fn observed(chest: &AccountChest, slots: &[i16]) -> Vec<ExpectedItem> {
    slots
        .iter()
        .filter_map(|&slot| chest.get_item(slot as u8).map(|item| ExpectedItem::at(slot, item)))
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
        vault: Vault,
    ) -> Result<bool, sqlx::Error> {
        match self {
            Self::Gold(gold) => gold.write(tx, vault).await,
            Self::Items {
                capacity,
                slots,
                expected,
                ops,
                ..
            } => {
                // The lease check already locked the row of a guild storage.
                if let Vault::Account(account) = vault {
                    let size =
                        sqlx::query_scalar::<_, i16>("SELECT capacity FROM account_chest WHERE user_id=$1 FOR UPDATE")
                            .bind(account)
                            .fetch_optional(&mut **tx)
                            .await?;
                    if size != Some(i16::from(*capacity)) {
                        return Ok(false);
                    }
                }
                let (_, items, key) = vault.tables();
                let actual = sqlx::query_as::<_, Stored>(&format!(
                    "SELECT slot, item_obj_id, amount, upgrade_level, variance, durability, magic, advanced, sockets
                     FROM {items} WHERE {key}=$1 AND slot = ANY($2) ORDER BY slot FOR UPDATE",
                ))
                .bind(vault.id())
                .bind(slots)
                .fetch_all(&mut **tx)
                .await?;
                if !ExpectedItem::matches_all(expected, actual) {
                    return Ok(false);
                }
                apply_chest_slots(tx, vault, ops).await?;
                Ok(true)
            },
        }
    }
}
