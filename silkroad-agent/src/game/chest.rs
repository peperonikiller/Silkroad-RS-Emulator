use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_data::DataEntry;
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::inventory::{
    EquipmentItemContentData, ExpendableItemContentData, InventoryItemBindingData, InventoryItemData,
    InventoryOperationError, ItemContentData, RentInfo, StorageDataChunk, StorageDataPayload, StorageOpenBegin,
    StorageOpenEnd, StorageOpenRequest, StorageOpenResponse,
};
use silkroad_protocol::world::{NpcTalkResponse, NPC_MENU_BIT_STORAGE, NPC_OPTION_STORAGE};
use sqlx::PgPool;
use std::collections::BTreeMap;

pub(crate) const DEFAULT_CHEST_CAPACITY: u8 = 150;
pub(crate) const MAX_CHEST_CAPACITY: u8 = 240;

const STORAGE_ERR_INVALID_NPC: u16 = 0x1C0B;

#[derive(Clone, Debug)]
pub(crate) struct ChestSavedItem {
    pub(crate) durability: Option<u32>,
    pub(crate) slot: u8,
    pub(crate) reference_id: u32,
    pub(crate) upgrade_level: u8,
    pub(crate) variance: Option<u64>,
    pub(crate) amount: u16,
}

#[derive(Clone, Debug)]
pub(crate) struct LoadedAccountChest {
    pub(crate) capacity: u8,
    pub(crate) gold: u64,
    pub(crate) items: Vec<ChestSavedItem>,
}

impl Default for LoadedAccountChest {
    fn default() -> Self {
        Self {
            capacity: DEFAULT_CHEST_CAPACITY,
            gold: 0,
            items: Vec::new(),
        }
    }
}

pub(crate) async fn load_account_chest(pool: &PgPool, user_id: i32) -> Result<LoadedAccountChest, sqlx::Error> {
    sqlx::query("INSERT INTO account_chest (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
        .bind(user_id)
        .execute(pool)
        .await?;

    let (capacity, gold): (i16, i64) =
        sqlx::query_as("SELECT capacity, gold FROM account_chest WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;

    let rows: Vec<(i16, i32, i16, Option<i64>, i16, Option<i32>)> = sqlx::query_as(
        "SELECT slot, item_obj_id, upgrade_level, variance, amount, durability \
         FROM account_chest_items WHERE user_id = $1 ORDER BY slot ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let capacity = capacity.clamp(30, i16::from(MAX_CHEST_CAPACITY)) as u8;
    let items = rows
        .into_iter()
        .filter_map(|(slot, item_obj_id, upgrade_level, variance, amount, durability)| {
            let slot = u8::try_from(slot).ok()?;
            if slot >= capacity {
                return None;
            }
            Some(ChestSavedItem {
                durability: durability.map(|d| d.max(0) as u32),
                slot,
                reference_id: u32::try_from(item_obj_id).ok()?,
                upgrade_level: u8::try_from(upgrade_level).unwrap_or(0),
                variance: variance.map(|v| v as u64),
                amount: u16::try_from(amount).unwrap_or(1).max(1),
            })
        })
        .collect();

    Ok(LoadedAccountChest {
        capacity,
        gold: gold.max(0) as u64,
        items,
    })
}

#[derive(Clone)]
pub(crate) enum ChestSlotDbOp {
    Upsert { slot: u8, item: Item },
    Delete { slot: u8 },
}

pub(crate) fn persist_chest_ops(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    user_id: i32,
    ops: Vec<ChestSlotDbOp>,
) {
    if ops.is_empty() {
        return;
    }
    let pool = pool.clone();
    let _ = writes.enqueue(tasks, user_id, async move {
        if let Err(error) = apply_chest_ops_tx(&pool, user_id, &ops).await {
            tracing::error!(%error, user_id, "Failed to persist account chest item changes");
        }
    });
}

async fn apply_chest_ops_tx(
    pool: &PgPool,
    user_id: i32,
    ops: &[ChestSlotDbOp],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    apply_chest_slots(&mut tx, user_id, ops).await?;
    tx.commit().await
}

/// Both inventories and the deposit fee form one transfer. Keep preceding
/// unsaved changes (including combat wear) in the order they occurred.
pub(super) async fn save_storage_transfer(
    pool: &PgPool,
    user_id: i32,
    character_id: u32,
    changes: &[silkroad_game_base::InventoryChange],
    balance: Option<u64>,
    ops: &[ChestSlotDbOp],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM characters WHERE id = $1 AND user_id = $2 FOR UPDATE")
        .bind(character_id as i32)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    crate::comp::inventory::apply_inventory_tx(&mut tx, character_id, changes, balance).await?;
    apply_chest_slots(&mut tx, user_id, ops).await?;
    tx.commit().await
}

async fn apply_chest_slots(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i32,
    ops: &[ChestSlotDbOp],
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO account_chest (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

    for op in ops {
        match op {
            ChestSlotDbOp::Upsert { slot, item } => {
                let upgrade_level = item.type_data.upgrade_level().map(i16::from).unwrap_or(0);
                let amount = item.type_data.amount().clamp(1, i16::MAX as u32) as i16;
                let variance = item.variance.map(|v| v as i64);
                sqlx::query(
                    "INSERT INTO account_chest_items (user_id, slot, item_obj_id, upgrade_level, variance, amount, durability) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7) \
                     ON CONFLICT (user_id, slot) DO UPDATE SET \
                       item_obj_id = EXCLUDED.item_obj_id, \
                       upgrade_level = EXCLUDED.upgrade_level, \
                       variance = EXCLUDED.variance, \
                       amount = EXCLUDED.amount, durability = EXCLUDED.durability",
                )
                .bind(user_id)
                .bind(i16::from(*slot))
                .bind(item.reference.common.ref_id as i32)
                .bind(upgrade_level)
                .bind(variance)
                .bind(amount)
                .bind(item.type_data.durability().map(|v| v as i32))
                .execute(&mut **tx)
                .await?;
            },
            ChestSlotDbOp::Delete { slot } => {
                sqlx::query("DELETE FROM account_chest_items WHERE user_id = $1 AND slot = $2")
                    .bind(user_id)
                    .bind(i16::from(*slot))
                    .execute(&mut **tx)
                    .await?;
            },
        }
    }
    Ok(())
}

pub(crate) fn persist_chest_gold_transfer(
    writes: &mut ProgressionWrites,
    vitals: &mut crate::persistence::VitalWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    user_id: i32,
    character_id: u32,
    new_chest_gold: u64,
    new_char_gold: u64,
) {
    let pool = pool.clone();
    let previous = vitals.take_pending(character_id);
    let _ = writes.enqueue(tasks, user_id, async move {
        if let Some(task) = previous { let _ = task.await; }
        if let Err(error) = save_storage_gold(&pool, user_id, character_id, new_chest_gold, new_char_gold).await {
            tracing::error!(%error, user_id, character_id, "Failed to persist chest gold transfer");
        }
    });
}

async fn save_storage_gold(
    pool: &PgPool,
    user_id: i32,
    character_id: u32,
    stored: u64,
    wallet: u64,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO account_chest (user_id, gold) VALUES ($1, $2) \
         ON CONFLICT (user_id) DO UPDATE SET gold = EXCLUDED.gold",
    )
    .bind(user_id)
    .bind(i64::try_from(stored).map_err(|e| sqlx::Error::Encode(Box::new(e)))?)
    .execute(&mut *tx)
    .await?;
    // A deleted character or a mismatched owner must roll back the chest write.
    sqlx::query("UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 RETURNING id")
        .bind(i64::try_from(wallet).map_err(|e| sqlx::Error::Encode(Box::new(e)))?)
        .bind(character_id as i32)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await
}

pub(crate) fn persist_chest_capacity(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    user_id: i32,
    new_capacity: u8,
) {
    let pool = pool.clone();
    let _ = writes.enqueue(tasks, user_id, async move {
        if let Err(error) = sqlx::query(
            "INSERT INTO account_chest (user_id, capacity) VALUES ($1, $2) \
             ON CONFLICT (user_id) DO UPDATE SET capacity = EXCLUDED.capacity",
        )
        .bind(user_id)
        .bind(i16::from(new_capacity))
        .execute(&pool)
        .await
        {
            tracing::error!(%error, user_id, "Failed to persist chest capacity");
        }
    });
}

#[derive(Component)]
pub(crate) struct AccountChest {
    capacity: u8,
    gold: u64,
    items: BTreeMap<u8, Item>,
    open_npc: Option<Entity>,
    client_loaded: bool,
    client_dirty: bool,
}

impl Default for AccountChest {
    fn default() -> Self {
        Self {
            capacity: DEFAULT_CHEST_CAPACITY,
            gold: 0,
            items: BTreeMap::new(),
            open_npc: None,
            client_loaded: false,
            client_dirty: false,
        }
    }
}

impl AccountChest {
    pub(crate) fn from_loaded(loaded: &LoadedAccountChest) -> Self {
        Self::from_loaded_with_items(loaded, WorldData::items())
    }

    fn from_loaded_with_items(
        loaded: &LoadedAccountChest,
        item_map: &'static silkroad_data::DataMap<silkroad_data::itemdata::RefItemData>,
    ) -> Self {
        let mut items = BTreeMap::new();
        for saved in &loaded.items {
            let Some(item_def) = item_map.find_id(saved.reference_id) else {
                tracing::warn!(
                    ref_id = saved.reference_id,
                    slot = saved.slot,
                    "Skipping unknown item in account_chest_items"
                );
                continue;
            };
            let Some(obj_type) = ObjectType::from_type_id(&item_def.common.type_id) else {
                continue;
            };
            let type_data = match obj_type {
                ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_)) => ItemTypeData::Equipment {
                    durability: saved.durability,
                    upgrade_level: saved.upgrade_level,
                },
                ObjectType::Item(_) => ItemTypeData::Consumable {
                    amount: saved.amount.min(item_def.max_stack_size).max(1),
                },
                _ => continue,
            };
            items.insert(
                saved.slot,
                Item {
                    reference: item_def,
                    variance: saved.variance,
                    type_data,
                },
            );
        }
        Self {
            capacity: loaded.capacity,
            gold: loaded.gold,
            items,
            open_npc: None,
            client_loaded: false,
            client_dirty: false,
        }
    }

    pub(crate) fn capacity(&self) -> u8 {
        self.capacity
    }

    pub(crate) fn gold(&self) -> u64 {
        self.gold
    }

    pub(crate) fn open_npc(&self) -> Option<Entity> {
        self.open_npc
    }

    pub(crate) fn set_open_npc(&mut self, npc: Option<Entity>) {
        self.open_npc = npc;
    }

    pub(crate) fn is_client_loaded(&self) -> bool {
        self.client_loaded
    }

    pub(crate) fn mark_dirty_if_loaded(&mut self) {
        if self.client_loaded {
            self.client_dirty = true;
        }
    }

    pub(crate) fn is_client_dirty(&self) -> bool {
        self.client_dirty
    }

    pub(crate) fn get_item(&self, slot: u8) -> Option<&Item> {
        self.items.get(&slot)
    }

    fn first_empty_slot(&self) -> Option<u8> {
        (0..self.capacity).find(|slot| !self.items.contains_key(slot))
    }

    fn can_stack(a: &Item, b: &Item) -> bool {
        a.reference.ref_id() == b.reference.ref_id()
            && a.reference.max_stack_size > 1
            && a.variance == b.variance
            && matches!(a.type_data, ItemTypeData::Consumable { .. })
            && matches!(b.type_data, ItemTypeData::Consumable { .. })
    }

    /// Atomically adds `item` to the chest, merging into existing matching stacks first
    /// and placing any remainder into empty slots. If the entire item cannot fit, the chest
    /// is left completely unmodified and `None` is returned.
    pub(crate) fn add_item(&mut self, item: Item) -> Option<Vec<ChestSlotDbOp>> {
        if item.reference.max_stack_size > 1 && matches!(item.type_data, ItemTypeData::Consumable { .. }) {
            let mut remaining = item.stack_size();
            let max_stack = item.reference.max_stack_size;
            let mut planned: Vec<(u8, u16)> = Vec::new();

            for (&slot, existing) in &self.items {
                if remaining == 0 {
                    break;
                }
                if Self::can_stack(existing, &item) && existing.stack_size() < max_stack {
                    let space = max_stack - existing.stack_size();
                    let add = remaining.min(space);
                    planned.push((slot, existing.stack_size() + add));
                    remaining -= add;
                }
            }

            let mut new_slots: Vec<(u8, u16)> = Vec::new();
            if remaining > 0 {
                let mut candidate_slot = 0u8;
                while remaining > 0 {
                    while candidate_slot < self.capacity && self.items.contains_key(&candidate_slot) {
                        candidate_slot += 1;
                    }
                    if candidate_slot >= self.capacity {
                        return None;
                    }
                    let put = remaining.min(max_stack);
                    new_slots.push((candidate_slot, put));
                    remaining -= put;
                    candidate_slot += 1;
                }
            }

            let mut ops = Vec::with_capacity(planned.len() + new_slots.len());
            for (slot, new_amount) in planned {
                let existing = self.items.get_mut(&slot).expect("planned slot exists");
                existing.type_data = ItemTypeData::Consumable { amount: new_amount };
                ops.push(ChestSlotDbOp::Upsert { slot, item: *existing });
            }
            for (slot, amount) in new_slots {
                let placed = Item {
                    reference: item.reference,
                    variance: item.variance,
                    type_data: ItemTypeData::Consumable { amount },
                };
                self.items.insert(slot, placed);
                ops.push(ChestSlotDbOp::Upsert { slot, item: placed });
            }
            return Some(ops);
        }

        let free_slot = self.first_empty_slot()?;
        self.items.insert(free_slot, item);
        Some(vec![ChestSlotDbOp::Upsert { slot: free_slot, item }])
    }

    /// Handles `0x7034` op `0x01` (intra-chest move, split, merge, or swap).
    pub(crate) fn move_within(
        &mut self,
        source: u8,
        target: u8,
        requested_amount: u16,
    ) -> Result<(u16, Vec<ChestSlotDbOp>), InventoryOperationError> {
        if source >= self.capacity || target >= self.capacity || source == target {
            return Err(InventoryOperationError::InvalidTarget);
        }

        let Some(mut src_item) = self.items.get(&source).copied() else {
            return Err(InventoryOperationError::InvalidTarget);
        };

        let src_stack = src_item.stack_size();
        let amount = match src_item.type_data {
            // Equipment can carry zero in its native overlap field.
            ItemTypeData::Equipment { .. } if requested_amount <= 1 => 1,
            ItemTypeData::Consumable { .. }
                if requested_amount > 0 && requested_amount <= src_stack
                    && src_stack <= src_item.reference.max_stack_size && src_stack <= i16::MAX as u16 =>
                requested_amount,
            _ => return Err(InventoryOperationError::InvalidTarget),
        };
        // 1.696 combines occupied cells by capacity, ignoring a partial count.
        // Never interpret a split whose destination filled up as a merge or swap.
        if amount < src_stack && self.items.contains_key(&target) {
            return Err(InventoryOperationError::InvalidTarget);
        }
        self.items.remove(&source);

        match self.items.remove(&target) {
            None => {
                if amount < src_stack && src_item.reference.max_stack_size > 1 {
                    let left = src_stack - amount;
                    src_item.type_data = ItemTypeData::Consumable { amount: left };
                    let split = Item {
                        reference: src_item.reference,
                        variance: src_item.variance,
                        type_data: ItemTypeData::Consumable { amount },
                    };
                    self.items.insert(source, src_item);
                    self.items.insert(target, split);
                    Ok((
                        amount,
                        vec![
                            ChestSlotDbOp::Upsert {
                                slot: source,
                                item: src_item,
                            },
                            ChestSlotDbOp::Upsert {
                                slot: target,
                                item: split,
                            },
                        ],
                    ))
                } else {
                    self.items.insert(target, src_item);
                    Ok((
                        src_stack,
                        vec![
                            ChestSlotDbOp::Delete { slot: source },
                            ChestSlotDbOp::Upsert {
                                slot: target,
                                item: src_item,
                            },
                        ],
                    ))
                }
            },
            Some(mut dst_item) => {
                if Self::can_stack(&src_item, &dst_item) {
                    let available = dst_item.reference.max_stack_size.saturating_sub(dst_item.stack_size());
                    if available == 0 {
                        // Both full or destination full: swap slots cleanly (matches client 0xD990E0).
                        self.items.insert(source, dst_item);
                        self.items.insert(target, src_item);
                        return Ok((
                            src_stack,
                            vec![
                                ChestSlotDbOp::Upsert {
                                    slot: source,
                                    item: dst_item,
                                },
                                ChestSlotDbOp::Upsert {
                                    slot: target,
                                    item: src_item,
                                },
                            ],
                        ));
                    }
                    let moved = amount.min(available);
                    dst_item.type_data = ItemTypeData::Consumable {
                        amount: dst_item.stack_size() + moved,
                    };
                    let mut ops = Vec::with_capacity(2);
                    if moved == src_stack {
                        ops.push(ChestSlotDbOp::Delete { slot: source });
                    } else {
                        src_item.type_data = ItemTypeData::Consumable {
                            amount: src_stack - moved,
                        };
                        self.items.insert(source, src_item);
                        ops.push(ChestSlotDbOp::Upsert {
                            slot: source,
                            item: src_item,
                        });
                    }
                    self.items.insert(target, dst_item);
                    ops.push(ChestSlotDbOp::Upsert {
                        slot: target,
                        item: dst_item,
                    });
                    Ok((moved, ops))
                } else {
                    self.items.insert(source, dst_item);
                    self.items.insert(target, src_item);
                    Ok((
                        src_stack,
                        vec![
                            ChestSlotDbOp::Upsert {
                                slot: source,
                                item: dst_item,
                            },
                            ChestSlotDbOp::Upsert {
                                slot: target,
                                item: src_item,
                            },
                        ],
                    ))
                }
            },
        }
    }

    /// A transfer reply names just the two slots. Plan both final contents
    /// using the same whole-stack rule as the native 00D990E0 handler.
    fn transfer_pair(mut source: Item, target: Option<Item>) -> (Option<Item>, Item) {
        let Some(mut other) = target else { return (None, source) };
        if !Self::can_stack(&source, &other) || other.is_max_stacked() {
            return (Some(other), source);
        }
        let moved = source.stack_size().min(other.reference.max_stack_size - other.stack_size());
        let remainder = source.stack_size() - moved;
        other.type_data = ItemTypeData::Consumable { amount: other.stack_size() + moved };
        source.type_data = ItemTypeData::Consumable { amount: remainder };
        ((remainder > 0).then_some(source), other)
    }

    fn check_storage_item(item: &Item) -> Result<(), InventoryOperationError> {
        if !item.reference.can_store || crate::game::quest::is_quest_item(item) {
            return Err(InventoryOperationError::InvalidStorageItem);
        }
        Ok(())
    }

    /// 7034/02 deposits and 7034/03 withdrawals can both put a bag item
    /// into storage. Validate the reverse direction before touching either slot.
    fn transfer(
        &mut self,
        inventory: &mut PlayerInventory,
        inv_slot: MainInventorySlot,
        chest_slot: u8,
        deposit: bool,
    ) -> Result<Vec<ChestSlotDbOp>, InventoryOperationError> {
        use InventoryOperationError::InvalidTarget;
        if !matches!(inv_slot, MainInventorySlot::Bag(_)) {
            return Err(InventoryOperationError::CannotBeStored);
        }
        if chest_slot >= self.capacity || inventory.slot_from_raw(inv_slot.as_raw()).is_err() {
            return Err(InvalidTarget);
        }

        let bag = inventory.get_item_at(inv_slot).copied();
        let stored = self.items.get(&chest_slot).copied();
        for item in bag.iter().chain(stored.iter()) {
            if let ItemTypeData::Consumable { amount } = item.type_data {
                if amount == 0 || amount > item.reference.max_stack_size || amount > i16::MAX as u16 {
                    return Err(InvalidTarget);
                }
            }
        }

        let (new_bag, new_chest) = if deposit {
            let item = bag.ok_or(InvalidTarget)?;
            Self::check_storage_item(&item)?;
            let (remaining, placed) = Self::transfer_pair(item, stored);
            (remaining, Some(placed))
        } else {
            let item = stored.ok_or(InvalidTarget)?;
            if let Some(other) = bag {
                // Withdrawing onto a different item or a full stack swaps
                // the bag item into storage. A merge only removes stored units.
                if !Self::can_stack(&item, &other) || other.is_max_stacked() {
                    Self::check_storage_item(&other)?;
                }
            }
            let (remaining, placed) = Self::transfer_pair(item, bag);
            (Some(placed), remaining)
        };
        if new_bag.iter().chain(new_chest.iter()).any(|item| item.stack_size() > i16::MAX as u16) {
            return Err(InvalidTarget);
        }

        if let Some(item) = new_bag {
            inventory.put_item_at(inv_slot, item).map_err(|_| InvalidTarget)?;
        } else {
            inventory.remove_from_slot(inv_slot);
        }
        let op = if let Some(item) = new_chest {
            self.items.insert(chest_slot, item);
            ChestSlotDbOp::Upsert { slot: chest_slot, item }
        } else {
            self.items.remove(&chest_slot);
            ChestSlotDbOp::Delete { slot: chest_slot }
        };
        Ok(vec![op])
    }

    pub(crate) fn deposit_with_fee(
        &mut self,
        inventory: &mut PlayerInventory,
        inv_slot: MainInventorySlot,
        chest_slot: u8,
        wallet: &mut GoldPouch,
        highest_level: u8,
    ) -> Result<Vec<ChestSlotDbOp>, InventoryOperationError> {
        let item = inventory.get_item_at(inv_slot).ok_or(InventoryOperationError::InvalidTarget)?;
        Self::check_storage_item(item)?;
        let fee = silkroad_data::itemdata::storage_deposit_fee(
            highest_level, item.reference.storage_unit_price, item.stack_size(),
        );
        if fee > wallet.amount() {
            return Err(InventoryOperationError::NotEnoughGold);
        }
        let ops = self.deposit_from_inventory(inventory, inv_slot, chest_slot)?;
        if fee > 0 {
            wallet.spend(fee);
        }
        Ok(ops)
    }

    fn deposit_from_inventory(
        &mut self,
        inventory: &mut PlayerInventory,
        inv_slot: MainInventorySlot,
        chest_slot: u8,
    ) -> Result<Vec<ChestSlotDbOp>, InventoryOperationError> {
        self.transfer(inventory, inv_slot, chest_slot, true)
    }

    pub(crate) fn withdraw_to_inventory(
        &mut self,
        inventory: &mut PlayerInventory,
        chest_slot: u8,
        inv_slot: MainInventorySlot,
    ) -> Result<Vec<ChestSlotDbOp>, InventoryOperationError> {
        self.transfer(inventory, inv_slot, chest_slot, false)
    }

    /// Handles `0x7034` op `0x0C` (Deposit Gold from character pouch into chest).
    pub(crate) fn deposit_gold(
        &mut self,
        pouch: &mut GoldPouch,
        amount: u64,
    ) -> Result<u64, InventoryOperationError> {
        if amount == 0 || amount > silkroad_protocol::inventory::STORAGE_GOLD_TRANSFER_MAX || pouch.amount() < amount {
            return Err(InventoryOperationError::NotEnoughGold);
        }
        let Some(new_chest_gold) = self.gold.checked_add(amount) else {
            return Err(InventoryOperationError::NotEnoughGold);
        };
        if new_chest_gold > i64::MAX as u64 {
            return Err(InventoryOperationError::NotEnoughGold);
        }
        pouch.spend(amount);
        self.gold = new_chest_gold;
        Ok(new_chest_gold)
    }

    /// Handles `0x7034` op `0x0B` (Withdraw Gold from chest into character pouch).
    pub(crate) fn withdraw_gold(
        &mut self,
        pouch: &mut GoldPouch,
        amount: u64,
    ) -> Result<u64, InventoryOperationError> {
        if amount == 0 || amount > silkroad_protocol::inventory::STORAGE_GOLD_TRANSFER_MAX || self.gold < amount {
            return Err(InventoryOperationError::NotEnoughGold);
        }
        let Some(new_pouch_gold) = pouch.amount().checked_add(amount) else {
            return Err(InventoryOperationError::NotEnoughGold);
        };
        if new_pouch_gold > i64::MAX as u64 {
            return Err(InventoryOperationError::NotEnoughGold);
        }
        self.gold -= amount;
        pouch.gain(amount);
        Ok(self.gold)
    }

    pub(crate) fn expand_capacity(&mut self, add_slots: u8) -> Option<u8> {
        if self.capacity >= MAX_CHEST_CAPACITY {
            return None;
        }
        let new_cap = self.capacity.saturating_add(add_slots).min(MAX_CHEST_CAPACITY);
        self.capacity = new_cap;
        Some(new_cap)
    }

    pub(crate) fn to_protocol_payload(&self) -> StorageDataPayload {
        let items = self
            .items
            .iter()
            .map(|(&slot, item)| InventoryItemData::new(slot, RentInfo::Empty, build_item_content_data(item)))
            .collect();
        StorageDataPayload {
            capacity: self.capacity,
            items,
        }
    }

    pub(crate) fn send_snapshot(&mut self, client: &Client) {
        client.send(StorageOpenBegin { gold: self.gold });
        match StorageDataChunk::chunks_from_payload(&self.to_protocol_payload()) {
            Ok(chunks) => {
                for chunk in chunks {
                    client.send(chunk);
                }
            },
            Err(error) => {
                tracing::error!(?error, "Failed to serialize personal chest snapshot");
            },
        }
        client.send(StorageOpenEnd);
        self.client_loaded = true;
        self.client_dirty = false;
    }
}

pub(crate) fn build_item_content_data(item: &Item) -> ItemContentData {
    match item.type_data {
        ItemTypeData::Equipment { upgrade_level, .. } => ItemContentData::new_equipment(
            item.reference.ref_id(),
            EquipmentItemContentData::new(
                upgrade_level,
                item.variance.unwrap_or_default(),
                item.durability(),
                vec![],
                InventoryItemBindingData::new(1, 0),
                InventoryItemBindingData::new(2, 0),
                InventoryItemBindingData::new(3, 0),
                InventoryItemBindingData::new(4, 0),
            ),
        ),
        _ => ItemContentData::new_expendable(
            item.reference.ref_id(),
            ExpendableItemContentData::new(item.stack_size()),
        ),
    }
}

pub(crate) fn is_valid_storage_npc(
    npc_unique_id: u32,
    player_pos: &Position,
    lookup: &EntityLookup,
    npcs: &Query<(&Position, &NPC)>,
) -> Option<Entity> {
    let npc_entity = lookup.get_entity_for_id(npc_unique_id)?;
    let (npc_pos, npc) = npcs.get(npc_entity).ok()?;
    if (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) == 0 {
        return None;
    }
    if npc_pos.position().distance2(player_pos.position().0) >= MAX_TARGET_DISTANCE {
        return None;
    }
    Some(npc_entity)
}

pub(crate) fn handle_storage_open_request(
    mut requests: MessageReader<PlayerInputEvent<StorageOpenRequest>>,
    mut players: Query<(&Client, &Player, &Position, &mut AccountChest)>,
    npcs: Query<(&Position, &NPC)>,
    lookup: Res<EntityLookup>,
) {
    for event in requests.read() {
        let Ok((client, player, pos, mut chest)) = players.get_mut(event.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let Some(npc_entity) = is_valid_storage_npc(event.input.npc_unique_id, pos, &lookup, &npcs) else {
            tracing::warn!(
                player = ?event.player,
                npc_unique_id = event.input.npc_unique_id,
                flag = event.input.flag,
                "Rejected StorageOpenRequest for invalid or distant NPC"
            );
            client.send(StorageOpenResponse::Failure {
                error_code: STORAGE_ERR_INVALID_NPC,
            });
            continue;
        };

        chest.set_open_npc(Some(npc_entity));
        chest.send_snapshot(client);
        client.send(StorageOpenResponse::Success);
    }
}

/// Called from `open_npc_shop` (`0x7046` with `NPC_OPTION_STORAGE`).
/// If the chest was modified by the server (e.g. Attendance reward claimed) while the
/// client already cached `CIFStorageRoom`, pushes a fresh `0x3047`/`0x3049`/`0x3048`
/// snapshot so the client updates immediately before opening the window.
pub(crate) fn on_npc_storage_talk(client: &Client, chest: &mut AccountChest, npc_entity: Entity) {
    chest.set_open_npc(Some(npc_entity));
    if chest.is_client_dirty() {
        chest.send_snapshot(client);
    } else {
        client.send(NpcTalkResponse::Success {
            option: NPC_OPTION_STORAGE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
    use silkroad_definitions::TypeId;
    use std::time::Duration;

    fn make_item_def(id: u32, type_id: TypeId, max_stack: u16, max_durability: u32) -> &'static RefItemData {
        let def = RefItemData {
            common: RefCommon {
                service: true,
                ref_id: id,
                id: format!("ITEM_TEST_{id}"),
                type_id,
                country: RefOrigin::General,
                despawn_time: Duration::from_secs(0),
            },
            price: 100,
            npc_sell_price: None,
            repair_cost: 0,
            broken_repair_cost: 0,
            rarity: RefItemRarity::General,
            can_drop: true,
            public_drop: false,
            can_store: true,
            storage_unit_price: 24,
            standard_exchange_flags: false,
            max_stack_size: max_stack,
            durability_range: [max_durability; 2],
            range: None,
            required_level: None,
            equip_requirements: Default::default(),
            biological_type: RefBiologicalType::Both,
            params: [0; 4],
            linked_skill: None,
            combat: Default::default(),
        };
        Box::leak(Box::new(def))
    }

    fn consumable_def(id: u32, max_stack: u16) -> &'static RefItemData {
        make_item_def(id, TypeId(3, 3, 1, 1), max_stack, 0)
    }

    fn equipment_def(id: u32) -> &'static RefItemData {
        make_item_def(id, TypeId(3, 1, 6, 2), 1, 50)
    }

    fn stack_item(def: &'static RefItemData, amount: u16) -> Item {
        Item {
            reference: def,
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        }
    }

    fn equip_item(def: &'static RefItemData) -> Item {
        Item {
            reference: def,
            variance: Some(123),
            type_data: ItemTypeData::Equipment { upgrade_level: 3, durability: None },
        }
    }

    #[tokio::test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 and disposable SILKROAD_TEST_DATABASE_URL"]
    async fn worn_gear_storage_transaction_and_reload() -> Result<(), sqlx::Error> {
        use crate::comp::inventory::save_inventory;
        use crate::game::damage::wear_hit;
        use silkroad_game_base::ChangeTracked;

        let items = crate::world::packed_test_items();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            }))
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
            .await?;
        // The last constraint deliberately fails after the inventory and wallet writes.
        sqlx::raw_sql("
            CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, gold bigint);
            CREATE TEMP TABLE character_items (
                character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
                variance bigint, amount smallint, durability int, PRIMARY KEY(character_id, slot));
            CREATE TEMP TABLE account_chest (
                user_id int PRIMARY KEY, capacity smallint DEFAULT 150, gold bigint DEFAULT 0);
            CREATE TEMP TABLE account_chest_items (
                user_id int, slot smallint, item_obj_id int, upgrade_level smallint,
                variance bigint, amount smallint, durability int, PRIMARY KEY(user_id, slot),
                CONSTRAINT fail_write CHECK (slot <> 2));
            INSERT INTO characters VALUES(11, 7, 150);
        ").execute(&pool).await?;

        let mut inv = PlayerInventory::for_test(30);
        let weapon = inv.slot_from_raw(6).unwrap();
        let bag = inv.slot_from_raw(17).unwrap();
        let mut sword = equip_item(items.find_id(10775).unwrap());
        sword.variance = Some(95);
        assert_eq!(sword.durability(), 70);
        inv.put_item_at(weapon, sword).unwrap();
        save_inventory(&pool, 11, &inv.changes(), None).await?;
        for _ in 0..9 {
            assert!(wear_hit(&mut inv, true).is_none());
        }
        assert_eq!(wear_hit(&mut inv, true).unwrap().durability, 69);
        inv.move_item(weapon, bag, 0).unwrap();
        let mut storage = AccountChest::default();
        let ops = storage.deposit_from_inventory(&mut inv, bag, 2).unwrap();
        let changes = inv.changes();
        for (owner, character) in [(8, 11), (7, 12)] {
            assert!(matches!(
                save_storage_transfer(&pool, owner, character, &changes, Some(50), &ops).await,
                Err(sqlx::Error::RowNotFound)
            ));
        }
        let failed = save_storage_transfer(&pool, 7, 11, &changes, Some(50), &ops).await.unwrap_err();
        assert_eq!(failed.as_database_error().unwrap().constraint(), Some("fail_write"));
        let state = || sqlx::query_as::<_, (i64, i16, i32, i16, i64, Option<i32>)>(
            "SELECT gold, slot, item_obj_id, upgrade_level, variance, durability
             FROM characters JOIN character_items ON characters.id = character_id WHERE characters.id=11"
        ).fetch_all(&pool);
        assert_eq!(state().await?, [(150, 6, 10775, 3, 95, None)]);
        assert!(load_account_chest(&pool, 7).await?.items.is_empty());

        sqlx::query("ALTER TABLE pg_temp.account_chest_items DROP CONSTRAINT fail_write")
            .execute(&pool).await?;
        save_storage_transfer(&pool, 7, 11, &changes, Some(50), &ops).await?;
        assert!(state().await?.is_empty());
        let loaded = load_account_chest(&pool, 7).await?;
        let mut storage = AccountChest::from_loaded_with_items(&loaded, items);
        let snapshot = storage.to_protocol_payload();
        assert_eq!(snapshot.items.len(), 1);
        let row = &snapshot.items[0];
        let gear = row.content_data.equipment_data.as_ref().unwrap();
        assert_eq!((row.slot, row.content_data.res_id, gear.plus_level, gear.variance, gear.durability),
                   (2, 10775, 3, 95, 69));
        let (_, ops) = storage.move_within(2, 63, 1).unwrap();
        sqlx::query("ALTER TABLE pg_temp.account_chest_items ADD CONSTRAINT refuse_move CHECK (slot <> 63)")
            .execute(&pool).await?;
        assert!(apply_chest_ops_tx(&pool, 7, &ops).await.is_err());
        let unchanged = load_account_chest(&pool, 7).await?;
        assert_eq!(unchanged.items.len(), 1);
        assert_eq!(unchanged.items[0].slot, 2);
        sqlx::query("ALTER TABLE pg_temp.account_chest_items DROP CONSTRAINT refuse_move")
            .execute(&pool).await?;
        apply_chest_ops_tx(&pool, 7, &ops).await?;
        let loaded = load_account_chest(&pool, 7).await?;
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].slot, 63);
        let mut storage = AccountChest::from_loaded_with_items(&loaded, items);
        let mut fresh = PlayerInventory::for_test(30);
        let ops = storage.withdraw_to_inventory(&mut fresh, 63, bag).unwrap();
        save_storage_transfer(&pool, 7, 11, &fresh.changes(), None, &ops).await?;
        assert_eq!(state().await?, [(50, 17, 10775, 3, 95, Some(69))]);
        assert!(load_account_chest(&pool, 7).await?.items.is_empty());
        assert!(storage.withdraw_to_inventory(&mut fresh, 63, bag).is_err());
        assert!(fresh.changes().is_empty());

        // A withdrawal onto occupied gear returns the displaced gear to
        // storage, preserving both rolls and the worn sword's durability.
        let dagger = equip_item(items.find_id(10739).unwrap());
        storage.items.insert(33, dagger);
        apply_chest_ops_tx(&pool, 7, &[ChestSlotDbOp::Upsert { slot: 33, item: dagger }]).await?;
        let swap = storage.withdraw_to_inventory(&mut fresh, 33, bag).unwrap();
        save_storage_transfer(&pool, 7, 11, &fresh.changes(), None, &swap).await?;
        assert_eq!(state().await?, [(50, 17, 10739, 3, 123, None)]);
        let loaded = load_account_chest(&pool, 7).await?;
        assert_eq!(loaded.items.len(), 1);
        let saved = &loaded.items[0];
        assert_eq!((saved.slot, saved.reference_id, saved.upgrade_level, saved.variance, saved.durability),
                   (33, 10775, 3, Some(95), Some(69)));
        Ok(())
    }

    #[test]
    fn add_item_stacks_splits_and_rejects_atomically_when_full() {
        let potion = consumable_def(12, 50);
        let mut chest = AccountChest {
            capacity: 2,
            ..Default::default()
        };

        let ops1 = chest.add_item(stack_item(potion, 30)).expect("fits in slot 0");
        assert_eq!(ops1.len(), 1);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 30);

        // Adds 40 -> fills slot 0 to 50 and puts 20 in slot 1.
        let ops2 = chest.add_item(stack_item(potion, 40)).expect("merges and overflows");
        assert_eq!(ops2.len(), 2);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 50);
        assert_eq!(chest.get_item(1).unwrap().stack_size(), 20);

        // Adding 31 exceeds remaining 30 space -> must reject without mutating slot 1.
        assert!(chest.add_item(stack_item(potion, 31)).is_none());
        assert_eq!(chest.get_item(1).unwrap().stack_size(), 20);

        // Adding 30 fits exactly.
        let ops3 = chest.add_item(stack_item(potion, 30)).expect("fits exactly");
        assert_eq!(ops3.len(), 1);
        assert_eq!(chest.get_item(1).unwrap().stack_size(), 50);
    }

    #[test]
    fn move_within_supports_move_split_merge_and_swap() {
        let potion = consumable_def(5, 50);
        let sword = equipment_def(71);
        let mut chest = AccountChest::default();

        chest.add_item(stack_item(potion, 40)).unwrap();
        chest.add_item(equip_item(sword)).unwrap();

        // Split 15 from slot 0 into empty slot 2.
        let (moved, ops) = chest.move_within(0, 2, 15).unwrap();
        assert_eq!(moved, 15);
        assert_eq!(ops.len(), 2);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 25);
        assert_eq!(chest.get_item(2).unwrap().stack_size(), 15);

        for (from, to, amount) in [(2, 0, 10), (2, 1, 10), (2, 2, 15), (2, 4, 0), (2, 4, 16),
            (2, 150, 15), (3, 4, 1), (1, 3, 2)] {
            assert!(chest.move_within(from, to, amount).is_err());
            assert_eq!(chest.items.len(), 3);
            assert_eq!(chest.get_item(0).unwrap().stack_size(), 25);
            assert_eq!(chest.get_item(1).unwrap().reference.ref_id(), 71);
            assert_eq!(chest.get_item(2).unwrap().stack_size(), 15);
        }

        // Whole-stack drag, including a merge that can fit only part of the source.
        let (moved, _) = chest.move_within(2, 0, 15).unwrap();
        assert_eq!(moved, 15);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 40);
        assert!(chest.get_item(2).is_none());
        chest.items.insert(32, stack_item(potion, 25));
        assert_eq!(chest.move_within(32, 0, 25).unwrap().0, 10);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 50);
        assert_eq!(chest.get_item(32).unwrap().stack_size(), 15);
        assert_eq!(chest.move_within(32, 0, 15).unwrap().0, 15);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 15);
        assert_eq!(chest.get_item(32).unwrap().stack_size(), 50);

        // Swap slot 0 (potion) and slot 1 (sword).
        let (_, _) = chest.move_within(0, 1, 15).unwrap();
        assert_eq!(chest.get_item(0).unwrap().reference.ref_id(), 71);
        assert_eq!(chest.get_item(1).unwrap().reference.ref_id(), 5);
        assert_eq!(chest.move_within(0, 149, 0).unwrap().0, 1);
        assert_eq!(chest.get_item(149).unwrap().reference.ref_id(), 71);
        assert!(chest.get_item(0).is_none());
    }

    #[test]
    fn gold_deposit_and_withdraw_validate_bounds() {
        let mut chest = AccountChest::default();
        let mut pouch = GoldPouch::new(1000);

        assert!(chest.deposit_gold(&mut pouch, 0).is_err());
        assert!(chest.deposit_gold(&mut pouch, 1001).is_err());
        assert_eq!(chest.deposit_gold(&mut pouch, 600).unwrap(), 600);
        assert_eq!(pouch.amount(), 400);
        assert_eq!(chest.gold(), 600);

        assert!(chest.withdraw_gold(&mut pouch, 0).is_err());
        assert!(chest.withdraw_gold(&mut pouch, 601).is_err());
        assert_eq!(chest.withdraw_gold(&mut pouch, 250).unwrap(), 350);
        assert_eq!(pouch.amount(), 650);
        assert_eq!(chest.gold(), 350);

        let limit = silkroad_protocol::inventory::STORAGE_GOLD_TRANSFER_MAX;
        let mut pouch = GoldPouch::new(limit + 1);
        assert!(chest.deposit_gold(&mut pouch, limit + 1).is_err());
        assert_eq!(chest.deposit_gold(&mut pouch, limit).unwrap(), limit + 350);
        assert!(chest.withdraw_gold(&mut pouch, limit + 1).is_err());
        assert_eq!((chest.gold(), pouch.amount()), (limit + 350, 1));
        assert_eq!(chest.withdraw_gold(&mut pouch, limit).unwrap(), 350);
        assert_eq!(pouch.amount(), limit + 1);
    }

    #[tokio::test]
    #[ignore = "requires local Postgres, uses temporary tables only"]
    async fn storage_gold_transaction_and_reload() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            }))
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE account_chest (user_id int PRIMARY KEY, capacity smallint DEFAULT 150, gold bigint DEFAULT 0);
             CREATE TEMP TABLE account_chest_items (user_id int, slot smallint, item_obj_id int,
                  upgrade_level smallint, variance bigint, amount smallint, durability int);
             CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, gold bigint CHECK (gold >= 0 AND gold <= 1000));
             INSERT INTO characters VALUES (1, 10, 1000), (2, 11, 100);"
        ).execute(&pool).await?;
        let balances = || sqlx::query_as::<_, (i64, i64)>(
            "SELECT c.gold, a.gold FROM characters c JOIN account_chest a USING(user_id) WHERE c.id=1"
        ).fetch_one(&pool);
        assert_eq!(load_account_chest(&pool, 10).await?.gold, 0);
        save_storage_gold(&pool, 10, 1, 600, 400).await?;
        assert_eq!(balances().await?, (400, 600));
        assert!(save_storage_gold(&pool, 10, 2, 0, 700).await.is_err());
        assert!(save_storage_gold(&pool, 10, 99, 0, 1000).await.is_err());
        assert!(save_storage_gold(&pool, 10, 1, 0, 1001).await.is_err());
        assert_eq!(balances().await?, (400, 600));
        save_storage_gold(&pool, 10, 1, 350, 650).await?;
        assert_eq!(load_account_chest(&pool, 10).await?.gold, 350);
        assert_eq!(balances().await?, (650, 350));
        Ok(())
    }

    #[test]
    fn charged_deposits_spend_only_on_success_and_free_tier_accepts_empty_wallet() {
        let mut chest = AccountChest::default();
        let mut inv = PlayerInventory::for_test(18);
        let bag = inv.slot_from_raw(17).unwrap();
        let mut wallet = GoldPouch::new(71);
        inv.put_item_at(bag, stack_item(consumable_def(4, 50), 3)).unwrap();
        assert!(matches!(chest.deposit_with_fee(&mut inv, bag, 5, &mut wallet, 73),
                         Err(InventoryOperationError::NotEnoughGold)));
        assert!(chest.get_item(5).is_none());
        assert_eq!(inv.get_item_at(bag).unwrap().stack_size(), 3);
        assert_eq!(wallet.amount(), 71);
        wallet.gain(1);
        assert!(chest.deposit_with_fee(&mut inv, bag, 250, &mut wallet, 73).is_err());
        assert_eq!(wallet.amount(), 72);
        chest.deposit_with_fee(&mut inv, bag, 5, &mut wallet, 73).unwrap();
        assert_eq!(wallet.amount(), 0);
        assert!(chest.deposit_with_fee(&mut inv, bag, 5, &mut wallet, 73).is_err());
        inv.put_item_at(bag, equip_item(equipment_def(80))).unwrap();
        chest.deposit_with_fee(&mut inv, bag, 6, &mut wallet, 72).unwrap();
        assert_eq!(chest.get_item(6).unwrap().reference.ref_id(), 80);
        assert_eq!(wallet.amount(), 0);
    }

    #[test]
    fn blocked_storage_items_cannot_enter_via_a_swap_or_leave_partial_changes() {
        use silkroad_game_base::ChangeTracked;
        let mut inv = PlayerInventory::for_test(18);
        let bag = inv.slot_from_raw(17).unwrap();
        let invalid = MainInventorySlot::from_raw(18).unwrap();
        let mut chest = AccountChest::default();
        chest.items.insert(4, equip_item(equipment_def(15)));
        let mut blocked = consumable_def(10, 50).clone();
        blocked.can_store = false;
        let quest = make_item_def(11, TypeId(3, 3, 9, 0), 50, 0);
        for definition in [Box::leak(Box::new(blocked)) as &RefItemData, quest] {
            inv.put_item_at(bag, stack_item(definition, 8)).unwrap();
            let _ = inv.changes();
            for result in [
                chest.deposit_from_inventory(&mut inv, bag, 3),
                chest.deposit_from_inventory(&mut inv, bag, 4),
                chest.withdraw_to_inventory(&mut inv, 4, bag),
            ] {
                assert!(matches!(result, Err(InventoryOperationError::InvalidStorageItem)));
            }
            assert!(chest.withdraw_to_inventory(&mut inv, 4, invalid).is_err());
            assert!(chest.get_item(3).is_none());
            assert_eq!(chest.get_item(4).unwrap().reference.ref_id(), 15);
            assert_eq!(inv.get_item_at(bag).unwrap().stack_size(), 8);
            assert!(inv.changes().is_empty());
        }
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_storage_rules_and_capped_swaps() {
        let items = crate::world::packed_test_items();
        let mut inv = PlayerInventory::for_test(18);
        let bag = inv.slot_from_raw(17).unwrap();
        let mut chest = AccountChest::default();
        assert!(!items.find_id(2147).unwrap().can_store);
        assert!(!items.find_id(2200).unwrap().can_store);
        let scroll = items.find_id(24423).unwrap();
        assert_eq!(items.find_id(10739).unwrap().storage_unit_price, 24);
        assert_eq!(scroll.storage_unit_price, 0);
        assert!(!scroll.public_drop && scroll.can_store);
        inv.put_item_at(bag, stack_item(scroll, 1)).unwrap();
        chest.deposit_from_inventory(&mut inv, bag, 32).unwrap();
        assert!(chest.deposit_from_inventory(&mut inv, bag, 32).is_err());
        let potion = items.find_id(4).unwrap();
        inv.put_item_at(bag, stack_item(potion, 50)).unwrap();
        chest.withdraw_to_inventory(&mut inv, 32, bag).unwrap();
        assert_eq!(inv.get_item_at(bag).unwrap().reference.ref_id(), 24423);
        inv.put_item_at(bag, stack_item(potion, 7)).unwrap();
        chest.deposit_from_inventory(&mut inv, bag, 32).unwrap();
        assert_eq!(inv.get_item_at(bag).unwrap().stack_size(), 50);
        assert_eq!(chest.get_item(32).unwrap().stack_size(), 7);
        chest.withdraw_to_inventory(&mut inv, 32, bag).unwrap();
        assert_eq!(inv.get_item_at(bag).unwrap().stack_size(), 7);
        assert_eq!(chest.get_item(32).unwrap().stack_size(), 50);
    }

    #[test]
    fn deposit_and_withdraw_support_move_merge_swap_and_block_equipment_slots() {
        let potion = consumable_def(12, 50);
        let sword = equipment_def(71);
        let mut chest = AccountChest::default();
        let mut inv = PlayerInventory::for_test(49);

        let equip_slot = inv.slot_from_raw(6).unwrap();
        let bag_slot = inv.slot_from_raw(17).unwrap();
        inv.put_item_at(equip_slot, equip_item(sword)).unwrap();
        inv.put_item_at(bag_slot, stack_item(potion, 30)).unwrap();

        // Equipment slots (< 17) must be rejected.
        assert!(matches!(
            chest.deposit_from_inventory(&mut inv, equip_slot, 0),
            Err(InventoryOperationError::CannotBeStored)
        ));

        // Deposit 30 potions into empty chest slot 0.
        chest.deposit_from_inventory(&mut inv, bag_slot, 0).unwrap();
        assert!(inv.get_item_at(bag_slot).is_none());
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 30);

        // Put 35 potions into bag slot 17 and deposit onto chest slot 0 (max 50 -> 50 in chest, 15 left in bag).
        inv.put_item_at(bag_slot, stack_item(potion, 35)).unwrap();
        chest.deposit_from_inventory(&mut inv, bag_slot, 0).unwrap();
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 50);
        assert_eq!(inv.get_item_at(bag_slot).unwrap().stack_size(), 15);

        // Withdraw into equipment slot (< 17) must be rejected.
        assert!(matches!(
            chest.withdraw_to_inventory(&mut inv, 0, equip_slot),
            Err(InventoryOperationError::CannotBeStored)
        ));

        // Withdraw chest slot 0 (50) onto bag slot 17 (15) -> bag fills to 50, chest retains 15.
        chest.withdraw_to_inventory(&mut inv, 0, bag_slot).unwrap();
        assert_eq!(inv.get_item_at(bag_slot).unwrap().stack_size(), 50);
        assert_eq!(chest.get_item(0).unwrap().stack_size(), 15);

        // Withdraw remaining 15 into empty bag slot 18 -> chest slot 0 becomes empty.
        let bag_slot_2 = inv.slot_from_raw(18).unwrap();
        chest.withdraw_to_inventory(&mut inv, 0, bag_slot_2).unwrap();
        assert!(chest.get_item(0).is_none());
        assert_eq!(inv.get_item_at(bag_slot_2).unwrap().stack_size(), 15);
    }
}
