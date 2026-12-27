//! Permanent 1.696 capacity upgrades share limits across both Silk currencies.
use super::*;
use silkroad_protocol::inventory::StorageExpansionUpdate;

pub(super) const STORAGE_SLOTS: u8 = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::game::inventory) enum Expansion {
    Bag,
    Storage,
}

#[derive(Clone, Copy)]
pub(super) enum Capacity {
    Bag,
    Storage { before: u8 },
}

impl Expansion {
    pub(in crate::game::inventory) fn for_code(code: &str) -> Option<Self> {
        match code {
            "ITEM_MALL_INVENTORY_ADDITION" | "ITEM_PRE_MALL_INVENTORY_ADDITION" => Some(Self::Bag),
            "ITEM_MALL_WAREHOUSE_ADDITION" | "ITEM_PRE_MALL_WAREHOUSE_ADDITION" => Some(Self::Storage),
            _ => None,
        }
    }

    pub(in crate::game::inventory) fn plan(
        self,
        bag: &PlayerInventory,
        gold: GoldPouch,
        chest: Option<&AccountChest>,
        request: &ItemUseRequest,
        level: u8,
        (family, ms): (u32, u32),
    ) -> Result<(Draft, Receipt), u16> {
        let (slot, item) = usable_slot(bag, request, level)?;
        if !request.extra.is_empty()
            || !item.reference.common.service
            || request.kind() != item.reference.common.type_id.to_packed_le_bytes()
            || Self::for_code(item.reference.code()) != Some(self)
            || !matches!(item.type_data, ItemTypeData::Consumable { amount: 1.. })
        {
            return Err(INVALID_ITEM);
        }
        let mut draft = Draft::new(bag, gold);
        let (change, storage_kind, new_capacity) = match self {
            Self::Bag => {
                let slots = crate::game::quest::MALL_BAG_SLOTS;
                // Even all quest upgrades together grant fewer slots than a mall upgrade.
                // The database enforces the actual entitlement in the same transaction.
                if bag.size() >= crate::game::quest::unlocked_capacity(&[], true) {
                    return Err(INVALID_ITEM);
                }
                (
                    Capacity::Bag,
                    1,
                    draft.inventory.expand_bag(slots).ok_or(INVALID_ITEM)? as u8,
                )
            },
            Self::Storage => {
                let before = chest.ok_or(INVALID_ITEM)?.capacity();
                let capacity = before
                    .checked_add(STORAGE_SLOTS)
                    .filter(|&n| n <= crate::game::chest::MAX_CHEST_CAPACITY)
                    .ok_or(INVALID_ITEM)?;
                (Capacity::Storage { before }, 2, capacity)
            },
        };
        draft.inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
        draft.expansion = Some(change);
        let used = ItemUseResponse::Success {
            slot: u8::from(slot),
            remaining_amount: draft.inventory.get_item_at(slot).map_or(0, Item::stack_size),
            type_id: request.type_id,
        };
        Ok((
            draft,
            Receipt::Expansion {
                used,
                update: StorageExpansionUpdate {
                    storage_kind,
                    new_capacity,
                },
                family,
                cooldown: Duration::from_millis(ms.into()),
            },
        ))
    }
}

impl Capacity {
    pub(super) async fn write(
        self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        account: i32,
        character: i32,
    ) -> Result<bool, sqlx::Error> {
        let result =
            match self {
                Self::Bag => sqlx::query(
                    "UPDATE characters SET mall_bag_expanded=true WHERE id=$1 AND user_id=$2 AND NOT mall_bag_expanded",
                )
                .bind(character)
                .bind(account)
                .execute(&mut **tx)
                .await?,
                Self::Storage { before } => {
                    sqlx::query(
                        "UPDATE account_chest SET capacity=capacity+$3, mall_expansions=mall_expansions+1
                 WHERE user_id=$1 AND capacity=$2 AND mall_expansions<2",
                    )
                    .bind(account)
                    .bind(i16::from(before))
                    .bind(i16::from(STORAGE_SLOTS))
                    .execute(&mut **tx)
                    .await?
                },
            };
        Ok(result.rows_affected() == 1)
    }
}
