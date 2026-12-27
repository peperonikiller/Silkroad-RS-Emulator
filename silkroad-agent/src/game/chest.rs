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
use silkroad_data::DataEntry;
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::inventory::{
    EquipmentItemContentData, ExpendableItemContentData, InventoryItemBindingData, InventoryItemData,
    InventoryOperationError, ItemContentData, StorageDataChunk, StorageDataPayload, StorageOpenBegin,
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
    pub(crate) magic: [u64; 11],
    pub(crate) advanced: u8,
    pub(crate) sockets: [i64; 3],
    pub(crate) durability: Option<u32>,
    pub(crate) slot: u8,
    pub(crate) reference_id: u32,
    pub(crate) upgrade_level: u8,
    pub(crate) variance: Option<u64>,
    pub(crate) amount: u16,
    pub(crate) pet_state: Option<silkroad_protocol::inventory::PetScrollState>,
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

/// Whose stored cells and gold a change belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vault {
    Account(i32),
    /// The member who holds the guild storage open.
    Guild { guild: i32, holder: i32 },
}

impl Vault {
    pub(super) fn id(self) -> i32 {
        match self {
            Self::Account(id) | Self::Guild { guild: id, .. } => id,
        }
    }

    /// The table of the room, the table of its items and the key in both.
    pub(super) fn tables(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Account(_) => ("account_chest", "account_chest_items", "user_id"),
            Self::Guild { .. } => ("local_guild_storage", "local_guild_storage_items", "guild_id"),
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

    let capacity = capacity.clamp(30, i16::from(MAX_CHEST_CAPACITY)) as u8;
    let items = load_cells(pool, Vault::Account(user_id), capacity).await?;
    Ok(LoadedAccountChest {
        capacity,
        gold: gold.max(0) as u64,
        items,
    })
}

pub(super) async fn load_cells(
    db: impl sqlx::PgExecutor<'_>,
    vault: Vault,
    capacity: u8,
) -> Result<Vec<ChestSavedItem>, sqlx::Error> {
    let (_, items, key) = vault.tables();
    let rows: Vec<(i16, i32, i16, Option<i64>, i16, Option<i32>, Vec<i64>, i16, Vec<i64>)> = sqlx::query_as(&format!(
        "SELECT slot, item_obj_id, upgrade_level, variance, amount, durability, magic, advanced, sockets \
         FROM {items} WHERE {key} = $1 ORDER BY slot ASC"
    ))
    .bind(vault.id())
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|(slot, item_obj_id, upgrade_level, variance, amount, durability, magic, advanced, sockets)| {
            let slot = u8::try_from(slot).ok()?;
            if slot >= capacity {
                return None;
            }
            Some(ChestSavedItem {
                magic: std::array::from_fn(|i| magic.get(i).copied().unwrap_or_default() as u64),
                advanced: u8::try_from(advanced).ok()?,
                sockets: sockets.try_into().ok()?,
                durability: durability.map(|d| d.max(0) as u32),
                slot,
                reference_id: u32::try_from(item_obj_id).ok()?,
                upgrade_level: u8::try_from(upgrade_level).unwrap_or(0),
                variance: variance.map(|v| v as u64),
                amount: u16::try_from(amount).unwrap_or(1).max(1),
                pet_state: None,
            })
        })
        .collect())
}

#[derive(Clone)]
pub(crate) enum ChestSlotDbOp {
    Upsert { slot: u8, item: Item },
    Delete { slot: u8 },
}

impl ChestSlotDbOp {
    pub(super) fn slot(&self) -> u8 {
        match *self {
            Self::Upsert { slot, .. } | Self::Delete { slot } => slot,
        }
    }
}

/// The caller locks the room and checks the previous contents first.
pub(super) async fn apply_chest_slots(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    vault: Vault,
    ops: &[ChestSlotDbOp],
) -> Result<(), sqlx::Error> {
    let (_, items, key) = vault.tables();
    for op in ops {
        match op {
            ChestSlotDbOp::Upsert { slot, item } => {
                let upgrade_level = item.type_data.upgrade_level().map(i16::from).unwrap_or(0);
                let amount = item.type_data.amount().clamp(1, i16::MAX as u32) as i16;
                let variance = item.variance.map(|v| v as i64);
                sqlx::query(&format!(
                    "INSERT INTO {items} ({key}, slot, item_obj_id, upgrade_level, variance, amount, durability, magic, advanced, sockets) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
                     ON CONFLICT ({key}, slot) DO UPDATE SET \
                       item_obj_id = EXCLUDED.item_obj_id, \
                       upgrade_level = EXCLUDED.upgrade_level, \
                       variance = EXCLUDED.variance, \
                       amount = EXCLUDED.amount, durability = EXCLUDED.durability, magic = EXCLUDED.magic, advanced = EXCLUDED.advanced, sockets = EXCLUDED.sockets",
                ))
                .bind(vault.id())
                .bind(i16::from(*slot))
                .bind(item.reference.common.ref_id as i32)
                .bind(upgrade_level)
                .bind(variance)
                .bind(amount)
                .bind(item.type_data.durability().map(|v| v as i32))
                .bind(item.saved_magic())
                .bind(i16::from(item.advanced))
                .bind(item.sockets.as_slice())
                .execute(&mut **tx)
                .await?;
            },
            ChestSlotDbOp::Delete { slot } => {
                sqlx::query(&format!("DELETE FROM {items} WHERE {key} = $1 AND slot = $2"))
                    .bind(vault.id())
                    .bind(i16::from(*slot))
                    .execute(&mut **tx)
                    .await?;
            },
        }
    }
    Ok(())
}

/// Only the balance belongs to this transaction. A late result must not
/// reopen a closed room, undo an expansion or replace its item snapshot.
#[derive(Clone, Copy)]
pub(crate) struct ChestGold {
    before: i64,
    after: i64,
}

impl ChestGold {
    pub(crate) fn matches(&self, chest: &AccountChest) -> bool {
        chest.gold == self.before as u64
    }

    pub(crate) fn apply(self, chest: &mut AccountChest) {
        chest.gold = self.after as u64;
        if chest.open_npc.is_none() {
            chest.mark_dirty_if_loaded();
        }
    }

    pub(crate) fn conserves(self, wallet_before: u64, wallet_after: u64) -> bool {
        self.before != self.after
            && i128::from(self.before) + i128::from(wallet_before)
                == i128::from(self.after) + i128::from(wallet_after)
    }

    pub(crate) async fn write(
        self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        vault: Vault,
    ) -> Result<bool, sqlx::Error> {
        // Matching the observed amount prevents another character on the
        // same account from spending a cached withdrawal twice.
        let (rooms, _, key) = vault.tables();
        if self.before == 0 {
            sqlx::query(&format!("INSERT INTO {rooms} ({key}) VALUES ($1) ON CONFLICT ({key}) DO NOTHING"))
                .bind(vault.id())
                .execute(&mut **tx)
                .await?;
        }
        let result = sqlx::query(&format!("UPDATE {rooms} SET gold=$1 WHERE {key}=$2 AND gold=$3"))
            .bind(self.after)
            .bind(vault.id())
            .bind(self.before)
            .execute(&mut **tx)
            .await?;
        Ok(result.rows_affected() == 1)
    }
}

pub(crate) fn persist_chest_capacity(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    user_id: i32,
    new_capacity: u8,
) {
    let pool = pool.clone();
    writes.save(tasks, user_id, "chest capacity", move || {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO account_chest (user_id, capacity) VALUES ($1, $2) \
                 ON CONFLICT (user_id) DO UPDATE SET capacity = EXCLUDED.capacity",
            )
            .bind(user_id)
            .bind(i16::from(new_capacity))
            .execute(&pool)
            .await
            .map(drop)
        }
    });
}

#[derive(Component, Clone)]
pub(crate) struct AccountChest {
    capacity: u8,
    gold: u64,
    items: BTreeMap<u8, Item>,
    pub(super) pets: BTreeMap<u64, silkroad_protocol::inventory::PetScrollState>,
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
            pets: BTreeMap::new(),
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

    pub(super) fn from_loaded_with_items(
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
                ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Trade(_)) => ItemTypeData::Equipment {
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
                    magic: saved.magic,
                    advanced: saved.advanced,
                    sockets: saved.sockets,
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
            pets: loaded.items.iter().filter_map(|row| Some((row.variance?, row.pet_state.clone()?))).collect(),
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

    /// Apply only the committed cells. A window close or changes to other
    /// cells during the database write must survive this acknowledgement.
    pub(super) fn accept_slots(&mut self, ops: Vec<ChestSlotDbOp>) {
        for op in ops {
            match op {
                ChestSlotDbOp::Upsert { slot, item } => {
                    self.items.insert(slot, item);
                },
                ChestSlotDbOp::Delete { slot } => {
                    self.items.remove(&slot);
                },
            }
        }
        if self.open_npc.is_none() {
            self.mark_dirty_if_loaded();
        }
    }

    fn first_empty_slot(&self) -> Option<u8> {
        (0..self.capacity).find(|slot| !self.items.contains_key(slot))
    }

    pub(in crate::game) fn can_stack(a: &Item, b: &Item) -> bool {
        a.same_stack_kind(b)
            && a.reference.max_stack_size > 1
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
                    magic: item.magic,
                    advanced: item.advanced,
                    sockets: item.sockets,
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
                        magic: [0; 11],
                        advanced: 0,
                        sockets: [-1; 3],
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
        // 1.696 puts the Unicorn Balloon and all three Sealed Reinforcement
        // Runes in the quest item family. They are ordinary rewards here.
        let reward = matches!(item.reference.common.ref_id, 38362 | 35141 | 36249 | 40583);
        if (crate::game::quest::is_quest_item(item) && !reward)
            // Trade goods exist only in a transport.
            || crate::game::companions::is_trade_goods(item.reference)
        {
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

    pub(crate) fn plan_gold(
        &self,
        wallet: &mut GoldPouch,
        deposit: bool,
        amount: u64,
    ) -> Result<ChestGold, InventoryOperationError> {
        let before = i64::try_from(self.gold).map_err(|_| InventoryOperationError::NotEnoughGold)?;
        let mut preview = Self { gold: self.gold, ..Self::default() };
        let after = if deposit {
            preview.deposit_gold(wallet, amount)?
        } else {
            preview.withdraw_gold(wallet, amount)?
        };
        Ok(ChestGold { before, after: after as i64 })
    }

    /// Handles `0x7034` op `0x0C` (Deposit Gold from character pouch into chest).
    fn deposit_gold(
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
    fn withdraw_gold(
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
            .map(|(&slot, item)| {
                let mut data = build_item_content_data(item);
                if crate::game::companions::is_used_scroll(item) {
                    data.pet_state = item.variance.and_then(|id| self.pets.get(&id).cloned()).or(data.pet_state);
                }
                InventoryItemData::new(slot, super::devil::rent(item), data)
            })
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
                super::devil::wire_variance(item),
                item.durability(),
                item.magic_options().iter().map(|&packed| silkroad_protocol::inventory::InventoryItemMagicData { packed }).collect(),
                InventoryItemBindingData::sockets(&item.sockets),
                InventoryItemBindingData::advanced(item.advanced),
                super::devil::boost::binding(item),
                InventoryItemBindingData::new(4, 0),
            ),
        ),
        _ => {
            let mut data = ItemContentData::new_expendable(
                item.reference.ref_id(),
                ExpendableItemContentData::new(item.stack_size()),
            );
            if let Some(assimilation) = &mut data.stone_assimilation {
                *assimilation = item.variance.unwrap_or(0).min(100) as u8;
            }
            if let Some(monster) = &mut data.essence_of {
                *monster = item.variance.and_then(|id| u32::try_from(id).ok()).unwrap_or(0);
            }
            if let Some(prize) = &mut data.magic_pop_prize {
                if let Some(id) = super::magic_pop::coupon_prize_id(item) {
                    prize.item_id = id;
                }
            }
            data
        },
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
    if npc_pos.gap_to(player_pos) >= MAX_TARGET_DISTANCE {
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
    }
    client.send(NpcTalkResponse::Success {
        option: NPC_OPTION_STORAGE,
    });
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
            can_trade: true,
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
            extra_params: [0; 4],
            stone_option: None,
            socket_skills: None,
            processing: None,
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
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: def,
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        }
    }

    fn equip_item(def: &'static RefItemData) -> Item {
        Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: def,
            variance: Some(123),
            type_data: ItemTypeData::Equipment { upgrade_level: 3, durability: None },
        }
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
        let mut bound = consumable_def(10, 50).clone();
        bound.can_store = false;
        inv.put_item_at(bag, stack_item(Box::leak(Box::new(bound)), 8)).unwrap();
        chest.deposit_from_inventory(&mut inv, bag, 3).unwrap();
        chest.withdraw_to_inventory(&mut inv, 3, bag).unwrap();
        assert_eq!(inv.get_item_at(bag).unwrap().stack_size(), 8);
        for kind in [TypeId(3, 3, 9, 0), TypeId(3, 3, 9, 1)] {
            let definition = make_item_def(11, kind, 50, 0);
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
