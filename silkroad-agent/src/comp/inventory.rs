use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_agent_persistence::{storage_slot, CharacterWorldItem};
use silkroad_data::itemdata::RefItemData;
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_game_base::{ChangeTracked, Inventory, InventoryChange, Item, ItemTypeData};
use sqlx::PgPool;
use std::ops::{Deref, DerefMut};

#[derive(Component)]
pub(crate) struct PlayerInventory {
    inventory: Inventory,
    pub(crate) quest_pending: bool,
    /// Owned by an accepted exchange until both players cancel or reconcile.
    /// Separate from quest and mail saves so one writer cannot unlock another.
    pub(crate) exchange_held: bool,
    /// Set for the owner of a stall and while a stall or consignment purchase is saved.
    pub(crate) market_held: bool,
    /// Ordered like the official client's five most recent sales, per login.
    pub(crate) sold: std::collections::VecDeque<(Item, u64)>,
    pub(crate) wear: Wear,
}

#[derive(Default)]
pub(crate) struct Wear {
    pub attacks: u8,
    pub hits: u8,
    pub next_armor: usize,
}

impl Deref for PlayerInventory {
    type Target = Inventory;

    fn deref(&self) -> &Self::Target {
        &self.inventory
    }
}

impl DerefMut for PlayerInventory {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inventory
    }
}

impl ChangeTracked for PlayerInventory {
    type ChangeItem = InventoryChange;

    fn changes(&mut self) -> Vec<Self::ChangeItem> {
        self.inventory.changes()
    }
}

/// A purchase, sale or repair and its gold delta must survive together.
pub(crate) async fn save_inventory(
    pool: &PgPool,
    character_id: u32,
    changes: &[InventoryChange],
    balance: Option<u64>,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    apply_inventory_tx(&mut tx, character_id, changes, balance).await?;
    tx.commit().await
}

/// Use the caller's transaction when a second inventory is involved.
pub(crate) async fn apply_inventory_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    character_id: u32,
    changes: &[InventoryChange],
    balance: Option<u64>,
) -> Result<(), sqlx::Error> {
    for change in changes {
        apply_change(change, character_id, tx).await?;
    }
    if let Some(gold) = balance {
        sqlx::query("UPDATE characters SET gold = $1 WHERE id = $2 RETURNING id")
            .bind(gold as i64)
            .bind(character_id as i32)
            .fetch_one(&mut **tx)
            .await?;
    }
    Ok(())
}

async fn apply_change(
    change: &InventoryChange,
    character_id: u32,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<(), sqlx::Error> {
    match change {
        InventoryChange::AddItem { slot, item } => {
            sqlx::query(
                "INSERT INTO character_items
                 (character_id, item_obj_id, upgrade_level, slot, variance, amount, durability, magic, advanced, sockets)
                 VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
                 ON CONFLICT(character_id, slot) DO UPDATE SET
                 item_obj_id = EXCLUDED.item_obj_id, upgrade_level = EXCLUDED.upgrade_level,
                 variance = EXCLUDED.variance, amount = EXCLUDED.amount, durability = EXCLUDED.durability,
                 magic = EXCLUDED.magic, advanced = EXCLUDED.advanced, sockets = EXCLUDED.sockets",
            )
            .bind(character_id as i32)
            .bind(item.reference.common.ref_id as i32)
            .bind(i16::from(item.type_data.upgrade_level().unwrap_or_default()))
            .bind(i16::from(storage_slot(u8::from(*slot))))
            .bind(item.variance.map(|a| a as i64))
            .bind(item.type_data.amount() as i16)
            .bind(item.type_data.durability().map(|v| v as i32))
            .bind(item.saved_magic())
            .bind(i16::from(item.advanced))
            .bind(item.sockets.as_slice())
            .execute(&mut **tx)
            .await?;
        },
        InventoryChange::ChangeTypeData { slot, new_item, .. } => {
            sqlx::query!(
                "UPDATE character_items SET upgrade_level = $1, amount = $2, durability = $5 WHERE character_id = $3 AND slot = $4",
                new_item.upgrade_level().map(|a| a as i16).unwrap_or(0),
                new_item.amount() as i16, // This should be fine, since we should never have gold inside an item slot
                character_id as i32,
                i16::from(storage_slot(u8::from(*slot))),
                new_item.durability().map(|v| v as i32),
            )
            .execute(&mut **tx)
            .await?;
        },
        InventoryChange::MoveItem {
            source_slot,
            target_slot,
        } => {
            sqlx::query("DELETE FROM character_items WHERE character_id = $1 AND slot = $2")
                .bind(character_id as i32)
                .bind(i16::from(storage_slot(u8::from(*target_slot))))
                .execute(&mut **tx)
                .await?;
            sqlx::query!(
                "UPDATE character_items SET slot = $1 WHERE character_id = $2 AND slot = $3",
                i16::from(storage_slot(u8::from(*target_slot))),
                character_id as i32,
                i16::from(storage_slot(u8::from(*source_slot))),
            )
            .execute(&mut **tx)
            .await?;
        },
        InventoryChange::RemoveItem { slot } => {
            sqlx::query!(
                "DELETE FROM character_items WHERE character_id = $1 AND slot = $2",
                character_id as i32,
                i16::from(storage_slot(u8::from(*slot))),
            )
            .execute(&mut **tx)
            .await?;
        },
        InventoryChange::Swap {
            first_slot,
            second_slot,
        } => {
            sqlx::query("UPDATE character_items SET slot = -1 WHERE character_id = $1 AND slot = $2")
                .bind(character_id as i32)
                .bind(i16::from(storage_slot(u8::from(*first_slot))))
                .execute(&mut **tx)
                .await?;
            sqlx::query("UPDATE character_items SET slot = $3 WHERE character_id = $1 AND slot = $2")
                .bind(character_id as i32)
                .bind(i16::from(storage_slot(u8::from(*second_slot))))
                .bind(i16::from(storage_slot(u8::from(*first_slot))))
                .execute(&mut **tx)
                .await?;
            sqlx::query("UPDATE character_items SET slot = $2 WHERE character_id = $1 AND slot = -1")
                .bind(character_id as i32)
                .bind(i16::from(storage_slot(u8::from(*second_slot))))
                .execute(&mut **tx)
                .await?;
        },
    }
    Ok(())
}

/// Pet bags store the same columns as the main bag.
pub(crate) fn item_from_stored(item: &CharacterWorldItem) -> Option<Item> {
    PlayerInventory::stored_item(WorldData::items().find_id(item.reference_id)?, item)
}

impl PlayerInventory {
    pub(crate) fn busy(&self) -> bool {
        self.quest_pending || self.promised()
    }

    /// A trade, a stall or a purchase holds the bag, not just a save.
    pub(crate) fn promised(&self) -> bool {
        self.exchange_held || self.market_held
    }

    /// Drain the tracked changes as the present content of each touched slot.
    /// Saving that twice gives the same result, unlike a repeated move or swap.
    pub(crate) fn take_final_slots(&mut self) -> Vec<InventoryChange> {
        let mut touched = Vec::new();
        for change in self.inventory.changes() {
            match change {
                InventoryChange::AddItem { slot, .. }
                | InventoryChange::ChangeTypeData { slot, .. }
                | InventoryChange::RemoveItem { slot } => touched.push(slot),
                InventoryChange::MoveItem { source_slot, target_slot } => touched.extend([source_slot, target_slot]),
                InventoryChange::Swap { first_slot, second_slot } => touched.extend([first_slot, second_slot]),
            }
        }
        touched.sort_by_key(|&slot| u8::from(slot));
        touched.dedup();
        touched
            .into_iter()
            .map(|slot| match self.inventory.get_item_at(slot) {
                Some(&item) => InventoryChange::AddItem { slot, item },
                None => InventoryChange::RemoveItem { slot },
            })
            .collect()
    }

    /// A merchant can edit a private copy of the bag and the per-login sale
    /// history. Locks and combat wear counters belong to the live component.
    pub(crate) fn merchant_preview(&self) -> Self {
        Self {
            inventory: self.inventory.preview(),
            sold: self.sold.clone(),
            wear: Wear::default(),
            quest_pending: false,
            exchange_held: false,
            market_held: false,
        }
    }

    pub(crate) fn accept_merchant(&mut self, next: Self) {
        self.apply_quest_inventory(next.inventory);
        self.sold = next.sold;
    }

    pub(crate) fn apply_quest_inventory(&mut self, mut inventory: Inventory) {
        inventory.changes();
        self.inventory = inventory;
    }
    fn from_loaded_inventory(items: &[CharacterWorldItem], size: usize) -> Option<Inventory> {
        let mut inventory = Inventory::new(size);

        for item in items {
            // Saved slots include the job equipment window. `set_item` checks the bag size.
            let slot = silkroad_game_base::MainInventorySlot::from_raw(item.slot).ok()?;
            inventory.set_item(slot, item_from_stored(item)?).ok()?;
        }

        Some(inventory)
    }

    pub(crate) fn stored_item(reference: &'static RefItemData, item: &CharacterWorldItem) -> Option<Item> {
        let mut restored = Item {
            magic: item.magic,
            advanced: item.advanced,
            sockets: item.sockets,
            reference,
            variance: item.variance,
            type_data: Self::item_type_data_for(reference, item)?,
        };
        // Storage policy is per reward stack. Never change the shared Media definition.
        if crate::game::loot::is_bound_reward(&restored) && !crate::game::loot::mark_bound(&mut restored) {
            return None;
        }
        Some(restored)
    }

    pub(crate) fn uses_equipment_data(ref_data: &RefItemData) -> Option<bool> {
        let ObjectType::Item(kind) = ObjectType::from_type_id(&ref_data.common.type_id)? else {
            return None;
        };
        Some(matches!(kind, ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Trade(_)))
    }

    fn item_type_data_for(ref_data: &RefItemData, item: &CharacterWorldItem) -> Option<ItemTypeData> {
        if Self::uses_equipment_data(ref_data)? {
            Some(ItemTypeData::Equipment {
                durability: item.durability,
                upgrade_level: item.upgrade_level,
            })
        } else {
            Some(ItemTypeData::Consumable { amount: item.amount })
        }
    }

    pub(crate) fn from_loaded(items: &[CharacterWorldItem], size: usize) -> Option<Self> {
        let inventory = Self::from_loaded_inventory(items, size)?;
        Some(PlayerInventory { inventory, quest_pending: false, exchange_held: false, market_held: false, sold: Default::default(), wear: Wear::default() })
    }

    #[cfg(test)]
    pub(crate) fn for_test(size: usize) -> Self {
        PlayerInventory {
            inventory: Inventory::new(size),
            sold: Default::default(),
            wear: Wear::default(),
            quest_pending: false,
            exchange_held: false,
            market_held: false,
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn bound_reward_reload_preserves_the_marker_without_changing_plain_copies() {
    use crate::game::loot::{is_bound_reward, mark_bound};
    let items = crate::world::packed_test_items();
    silkroad_protocol::spawn::register_ref_id(items.iter().filter_map(|def| {
        Some((def.common.ref_id, ObjectType::from_type_id(&def.common.type_id)?))
    }).collect());
    for id in [24423, 33125, 40978, 24460, 42459, 35135, 35141] {
        let def = items.find_id(id).unwrap();
        let mut row = CharacterWorldItem {
            magic: [0; 11], advanced: 0, sockets: [-1; 3],
            slot: 17, reference_id: id, amount: 1, variance: None, upgrade_level: 0, durability: None,
        };
        let plain = PlayerInventory::stored_item(def, &row).unwrap();
        let mut grant = plain;
        assert!(mark_bound(&mut grant), "{id}");
        row.variance = grant.variance;
        let restored = PlayerInventory::stored_item(def, &row).unwrap();
        assert!(is_bound_reward(&restored) && !restored.reference.can_store, "{id}");
        assert!(!is_bound_reward(&plain) && plain.reference.can_store, "{id}");
        assert!(!restored.same_stack_kind(&plain));
        let wire = crate::game::chest::build_item_content_data(&restored);
        assert_eq!(wire.res_id, id);
        assert!(wire.stone_assimilation.is_none() && wire.essence_of.is_none());
        assert_eq!(wire.expendable_data.unwrap().stack_size, 1);
        if id == 24423 {
            let mut chest = crate::game::chest::AccountChest::default();
            let mut wallet = crate::comp::gold::GoldPouch::new(100);
            let mut bag = PlayerInventory::for_test(18);
            let slot = bag.slot_from_raw(17).unwrap();
            bag.put_item_at(slot, plain).unwrap();
            chest.deposit_with_fee(&mut bag, slot, 0, &mut wallet, 100).unwrap();
            bag.put_item_at(slot, restored).unwrap();
            assert!(chest.deposit_with_fee(&mut bag, slot, 1, &mut wallet, 100).is_err());
            assert!(chest.withdraw_to_inventory(&mut bag, 0, slot).is_err());
            assert!(is_bound_reward(bag.get_item_at(slot).unwrap()));
            assert!(!is_bound_reward(chest.get_item(0).unwrap()));
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn unused_pet_scrolls_and_devil_spirit_reload_with_distinct_payloads() {
    use silkroad_protocol::inventory::PetScrollState;
    let items = crate::world::packed_test_items();
    silkroad_protocol::spawn::register_ref_id(items.iter().filter_map(|def| {
        Some((def.common.ref_id, ObjectType::from_type_id(&def.common.type_id)?))
    }).collect());
    for id in [7489, 7488, 24391, 24395] {
        let def = items.find_id(id).unwrap();
        let row = CharacterWorldItem {
            magic: [0; 11], advanced: 0, sockets: [-1; 3],
            slot: 17, reference_id: id, amount: 1, variance: None, upgrade_level: 0, durability: None,
        };
        let item = Item {
            reference: def, magic: row.magic, advanced: row.advanced, sockets: row.sockets,
            variance: row.variance, type_data: PlayerInventory::item_type_data_for(def, &row).unwrap(),
        };
        let wire = crate::game::chest::build_item_content_data(&item);
        assert_eq!(wire.res_id, id);
        assert_eq!(matches!(wire.pet_state, Some(PetScrollState::Unused)), matches!(id, 7488 | 7489));
        assert_eq!(wire.equipment_data.is_some(), id == 24391);
        assert_eq!(wire.expendable_data.map(|data| data.stack_size), (id == 24395).then_some(1));
    }
}

#[cfg(test)]
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn fellow_equipment_reload_preserves_gear_fields() {
    for id in [38417, 38435, 38453] {
        let def = crate::world::packed_test_items().find_id(id).unwrap();
        assert!(matches!(ObjectType::from_type_id(&def.common.type_id), Some(ObjectType::Item(ObjectItem::Pet(_)))));
        let row = CharacterWorldItem {
            magic: [0; 11], advanced: 0, sockets: [-1; 3],
            slot: 17, reference_id: id, amount: 1, variance: Some(0), upgrade_level: 2, durability: Some(34),
        };
        let data = PlayerInventory::item_type_data_for(def, &row).unwrap();
        assert!(matches!(data, ItemTypeData::Equipment { upgrade_level: 2, durability: Some(34) }));
    }
}
