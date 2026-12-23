use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::ext::DbPool;
use crate::game::chest::build_item_content_data;
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, ProgressionWrites};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use chrono::{DateTime, Utc};
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::inventory::{ItemInfo, RentInfo};
use silkroad_protocol::item_chest::{
    ItemChestClaimRequest, ItemChestClaimResponse, ItemChestClaimedSlot, ItemChestClose, ItemChestEntry,
    ItemChestEntryItem, ItemChestHistoryEntry, ItemChestHistoryPage, ItemChestHistoryRequest,
    ItemChestHistoryResponse, ItemChestListRequest, ItemChestListResponse, ItemChestNotify,
    ITEM_CHEST_ERROR_INVENTORY_FULL, ITEM_CHEST_ERROR_UNAVAILABLE, ITEM_CHEST_SOURCE_EVENT,
    ITEM_CHEST_SOURCE_WEB_GACHA, ITEM_CHEST_SOURCE_WEB_MALL,
};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const ITEMS_PER_PAGE: usize = 20;
const FIRST_BAG_SLOT: u8 = 17;

struct ClaimedChestRow {
    serial_id: i64,
    item_ref_id: u32,
    amount: u32,
    upgrade_level: u8,
    variance: Option<u64>,
}

enum ItemChestOutcome {
    List(ItemChestListResponse),
    History(ItemChestHistoryResponse),
    ClaimedRow(ClaimedChestRow),
    ClaimFailed(u16),
    NotifyIfPending(bool),
}

type ItemChestQuery = Receiver<Result<ItemChestOutcome, sqlx::Error>>;

#[derive(Resource, Default)]
pub(crate) struct PendingItemChest(Vec<(Entity, ItemChestQuery)>);

pub(crate) fn queue_login_notify_check(
    entity: Entity,
    user_id: i32,
    tasks: &TaskCreator,
    pool: &DbPool,
    pending: &mut PendingItemChest,
) {
    let pool = (**pool).clone();
    let rx = tasks.create_task(async move {
        let has_unclaimed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM account_item_chest WHERE user_id = $1 AND claimed_at IS NULL)",
        )
        .bind(user_id)
        .fetch_one(&pool)
        .await?;
        Ok(ItemChestOutcome::NotifyIfPending(has_unclaimed))
    });
    pending.0.push((entity, rx));
}

pub(crate) fn handle_list_request(
    mut requests: MessageReader<PlayerInputEvent<ItemChestListRequest>>,
    players: Query<&Player>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut pending: ResMut<PendingItemChest>,
) {
    for event in requests.read() {
        let Ok(player) = players.get(event.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        if pending.0.iter().filter(|(e, _)| *e == event.player).count() >= 8 {
            continue;
        }

        let pool = (*pool).clone();
        let user_id = player.user.id;
        let requested_page = event.input.page.max(1);
        let rx = tasks.create_task(async move {
            let rows: Vec<(i64, i32, String, i32, i32, DateTime<Utc>)> = sqlx::query_as(
                "SELECT id, item_ref_id, item_code, amount, source_type, created_at \
                 FROM account_item_chest \
                 WHERE user_id = $1 AND claimed_at IS NULL \
                 ORDER BY id ASC",
            )
            .bind(user_id)
            .fetch_all(&pool)
            .await?;

            if rows.is_empty() {
                return Ok(ItemChestOutcome::List(ItemChestListResponse::Success {
                    total_pages: 0,
                    current_page: 1,
                    entries: Vec::new(),
                }));
            }

            let total_pages = rows.len().div_ceil(ITEMS_PER_PAGE).min(usize::from(u8::MAX)) as u8;
            let current_page = requested_page.min(total_pages).max(1);
            let offset = usize::from(current_page - 1) * ITEMS_PER_PAGE;

            let entries = rows
                .into_iter()
                .skip(offset)
                .take(ITEMS_PER_PAGE)
                .map(|(id, item_ref_id, item_code, amount, source_type, created_at)| {
                    let ref_id = item_ref_id.max(0) as u32;
                    let item = match source_type as u32 {
                        ITEM_CHEST_SOURCE_WEB_MALL => ItemChestEntryItem::WebMall {
                            name: format_history_item_name(&item_code),
                        },
                        ITEM_CHEST_SOURCE_WEB_GACHA => ItemChestEntryItem::WebGacha { item_ref_id: ref_id },
                        _ => ItemChestEntryItem::Event { item_ref_id: ref_id },
                    };
                    ItemChestEntry {
                        serial_id: id as u64,
                        item,
                        amount: amount.max(1) as u32,
                        timestamp: created_at.timestamp().max(0) as u64,
                    }
                })
                .collect();

            Ok(ItemChestOutcome::List(ItemChestListResponse::Success {
                total_pages,
                current_page,
                entries,
            }))
        });
        pending.0.push((event.player, rx));
    }
}

pub(crate) fn handle_claim_request(
    mut requests: MessageReader<PlayerInputEvent<ItemChestClaimRequest>>,
    players: Query<(&Player, &Client, &PlayerInventory)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut pending: ResMut<PendingItemChest>,
) {
    for event in requests.read() {
        let Ok((player, client, inventory)) = players.get(event.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        if inventory.busy() {
            client.send(ItemChestClaimResponse::Failure { error_code: ITEM_CHEST_ERROR_UNAVAILABLE });
            continue;
        }
        if pending.0.iter().filter(|(e, _)| *e == event.player).count() >= 8 {
            continue;
        }

        let pool = (*pool).clone();
        let user_id = player.user.id;
        let serial_id = event.input.serial_id as i64;
        let character_name = player.character.name.clone();
        let rx = tasks.create_task(async move {
            let row: Option<(i64, i32, i32, i16, Option<i64>)> = sqlx::query_as(
                "UPDATE account_item_chest \
                 SET claimed_at = NOW(), claimed_by_character = $3 \
                 WHERE id = $1 AND user_id = $2 AND claimed_at IS NULL \
                 RETURNING id, item_ref_id, amount, upgrade_level, variance",
            )
            .bind(serial_id)
            .bind(user_id)
            .bind(character_name)
            .fetch_optional(&pool)
            .await?;

            match row {
                Some((id, item_ref_id, amount, upgrade_level, variance)) => {
                    Ok(ItemChestOutcome::ClaimedRow(ClaimedChestRow {
                        serial_id: id,
                        item_ref_id: item_ref_id.max(0) as u32,
                        amount: amount.max(1) as u32,
                        upgrade_level: upgrade_level.clamp(0, i16::from(u8::MAX)) as u8,
                        variance: variance.map(|v| v as u64),
                    }))
                },
                None => Ok(ItemChestOutcome::ClaimFailed(ITEM_CHEST_ERROR_UNAVAILABLE)),
            }
        });
        pending.0.push((event.player, rx));
    }
}

pub(crate) fn handle_history_request(
    mut requests: MessageReader<PlayerInputEvent<ItemChestHistoryRequest>>,
    players: Query<&Player>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut pending: ResMut<PendingItemChest>,
) {
    for event in requests.read() {
        let Ok(player) = players.get(event.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        if pending.0.iter().filter(|(e, _)| *e == event.player).count() >= 8 {
            continue;
        }

        let pool = (*pool).clone();
        let user_id = player.user.id;
        let requested_page = event.input.page.max(1);
        let rx = tasks.create_task(async move {
            let rows: Vec<(String, i32, Option<String>, i32, DateTime<Utc>)> = sqlx::query_as(
                "SELECT item_code, amount, claimed_by_character, source_type, claimed_at \
                 FROM account_item_chest \
                 WHERE user_id = $1 AND claimed_at IS NOT NULL \
                 ORDER BY claimed_at DESC, id DESC",
            )
            .bind(user_id)
            .fetch_all(&pool)
            .await?;

            if rows.is_empty() {
                return Ok(ItemChestOutcome::History(ItemChestHistoryResponse::Success {
                    total_pages: 0,
                    page: None,
                }));
            }

            let total_pages = rows.len().div_ceil(ITEMS_PER_PAGE) as u32;
            let current_page = requested_page.min(total_pages).max(1);
            let offset = (current_page as usize - 1) * ITEMS_PER_PAGE;

            let entries = rows
                .into_iter()
                .skip(offset)
                .take(ITEMS_PER_PAGE)
                .map(|(item_code, amount, claimed_by, source_type, claimed_at)| {
                    ItemChestHistoryEntry {
                        item_name: format_history_item_name(&item_code),
                        amount: amount.clamp(1, i32::from(u8::MAX)) as u8,
                        character_name: claimed_by.unwrap_or_default(),
                        source_type: match source_type as u32 {
                            ITEM_CHEST_SOURCE_WEB_MALL => ITEM_CHEST_SOURCE_WEB_MALL,
                            ITEM_CHEST_SOURCE_WEB_GACHA => ITEM_CHEST_SOURCE_WEB_GACHA,
                            _ => ITEM_CHEST_SOURCE_EVENT,
                        },
                        timestamp: claimed_at.timestamp().max(0) as u64,
                    }
                })
                .collect();

            Ok(ItemChestOutcome::History(ItemChestHistoryResponse::Success {
                total_pages,
                page: Some(ItemChestHistoryPage { entries }),
            }))
        });
        pending.0.push((event.player, rx));
    }
}

pub(crate) fn handle_close_request(mut requests: MessageReader<PlayerInputEvent<ItemChestClose>>) {
    for _ in requests.read() {}
}

pub(crate) fn finish(
    mut pending: ResMut<PendingItemChest>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory)>,
    mut progression: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    pending.0.retain_mut(|(entity, operation)| {
        if players.get(*entity).is_ok_and(|(_,_,inv)|inv.busy()){return true;}
        match operation.try_recv() {
            Ok(Ok(outcome)) => {
                let Ok((client, player, mut inventory)) = players.get_mut(*entity) else {
                    if let ItemChestOutcome::ClaimedRow(row) = outcome {
                        rollback_claim(&tasks, &pool, row.serial_id);
                    }
                    return false;
                };
                match outcome {
                    ItemChestOutcome::List(packet) => client.send(packet),
                    ItemChestOutcome::History(packet) => client.send(packet),
                    ItemChestOutcome::NotifyIfPending(true) => client.send(ItemChestNotify),
                    ItemChestOutcome::NotifyIfPending(false) => {},
                    ItemChestOutcome::ClaimFailed(error_code) => {
                        client.send(ItemChestClaimResponse::Failure { error_code });
                    },
                    ItemChestOutcome::ClaimedRow(row) => {
                        match deliver_claimed_row(&mut inventory, &row) {
                            Ok(claimed_slots) => {
                                flush_inventory(&mut progression, &tasks, &pool, player, &mut inventory);
                                tracing::info!(
                                    user_id = player.user.id,
                                    character_id = player.character.id,
                                    serial_id = row.serial_id,
                                    item_ref_id = row.item_ref_id,
                                    amount = row.amount,
                                    slots = claimed_slots.len(),
                                    "Claimed item from HUD item chest into inventory"
                                );
                                client.send(ItemChestClaimResponse::Success { items: claimed_slots });
                            },
                            Err(error_code) => {
                                rollback_claim(&tasks, &pool, row.serial_id);
                                client.send(ItemChestClaimResponse::Failure { error_code });
                            },
                        }
                    },
                }
            },
            Ok(Err(error)) => tracing::warn!(%error, "Item chest database request failed"),
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => {},
        }
        false
    });
}

fn deliver_claimed_row(
    inventory: &mut PlayerInventory,
    row: &ClaimedChestRow,
) -> Result<Vec<ItemChestClaimedSlot>, u16> {
    let Some(item_def) = WorldData::items().find_id(row.item_ref_id) else {
        return Err(ITEM_CHEST_ERROR_UNAVAILABLE);
    };

    let stacks = build_items_for_claim(item_def, row);
    let empty_slots = collect_empty_bag_slots(inventory, stacks.len());
    if empty_slots.len() < stacks.len() {
        return Err(ITEM_CHEST_ERROR_INVENTORY_FULL);
    }

    let mut delivered = Vec::with_capacity(stacks.len());
    for (slot, item) in empty_slots.into_iter().zip(stacks) {
        if inventory.put_item_at(slot, item).is_err() {
            return Err(ITEM_CHEST_ERROR_INVENTORY_FULL);
        }
        delivered.push(ItemChestClaimedSlot {
            slot: slot.as_raw(),
            item: ItemInfo {
                rent: RentInfo::Empty,
                content: build_item_content_data(&item),
            },
        });
    }

    Ok(delivered)
}

fn build_items_for_claim(item_def: &'static silkroad_data::itemdata::RefItemData, row: &ClaimedChestRow) -> Vec<Item> {
    let is_equippable = matches!(
        ObjectType::from_type_id(&item_def.common.type_id),
        Some(ObjectType::Item(ObjectItem::Equippable(_)))
    );
    if is_equippable {
        let count = row.amount.clamp(1, 32) as usize;
        return (0..count)
            .map(|_| Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: item_def,
                variance: row.variance,
                type_data: ItemTypeData::Equipment {
                    durability: None,
                    upgrade_level: row.upgrade_level,
                },
            })
            .collect();
    }

    let max_stack = u32::from(item_def.max_stack_size.max(1));
    let mut remaining = row.amount.max(1);
    let mut items = Vec::new();
    while remaining > 0 {
        let stack = remaining.min(max_stack) as u16;
        items.push(Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: item_def,
            variance: row.variance,
            type_data: ItemTypeData::Consumable { amount: stack },
        });
        remaining -= u32::from(stack);
    }
    items
}

fn collect_empty_bag_slots(inventory: &PlayerInventory, needed: usize) -> Vec<MainInventorySlot> {
    let mut slots = Vec::with_capacity(needed);
    for raw in FIRST_BAG_SLOT..(inventory.size() as u8) {
        if let Ok(slot) = inventory.slot_from_raw(raw) {
            if inventory.get_item_at(slot).is_none() {
                slots.push(slot);
                if slots.len() == needed {
                    break;
                }
            }
        }
    }
    slots
}

fn rollback_claim(tasks: &TaskCreator, pool: &DbPool, serial_id: i64) {
    let pool = (**pool).clone();
    let _ = tasks.create_task(async move {
        let _ = sqlx::query(
            "UPDATE account_item_chest SET claimed_at = NULL, claimed_by_character = NULL WHERE id = $1",
        )
        .bind(serial_id)
        .execute(&pool)
        .await;
    });
}

fn format_history_item_name(item_code: &str) -> String {
    match item_code {
        "ITEM_ETC_HP_POTION_02" => "HP Recovery Potion (Small)".to_string(),
        "ITEM_ETC_MP_POTION_02" => "MP Recovery Potion (Small)".to_string(),
        "ITEM_ETC_ARCHEMY_POTION_SPEED_11" => "Drug of Wind".to_string(),
        "ITEM_ETC_SCROLL_RETURN_03" => "Return Scroll".to_string(),
        "ITEM_MALL_REVERSE_RETURN_SCROLL" => "Reverse Return Scroll".to_string(),
        "ITEM_MALL_REPAIR_HAMMER" => "Repair Hammer".to_string(),
        "ITEM_MALL_SKILLPOINT_SCROLL" => "Skill Point Scroll".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
    use silkroad_definitions::TypeId;
    use std::time::Duration;

    fn consumable_def(ref_id: u32, max_stack_size: u16) -> &'static RefItemData {
        let def = RefItemData {
            common: RefCommon {
                service: true,
                ref_id,
                id: format!("ITEM_TEST_{ref_id}"),
                type_id: TypeId(3, 3, 1, 1),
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
            storage_unit_price: 0,
            standard_exchange_flags: false,
            max_stack_size,
            durability_range: [0; 2],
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

    #[test]
    fn build_items_for_claim_splits_oversized_stacks_cleanly() {
        let potion = consumable_def(12, 50);
        let row = ClaimedChestRow {
            serial_id: 1,
            item_ref_id: 12,
            amount: 120,
            upgrade_level: 0,
            variance: None,
        };
        let items = build_items_for_claim(potion, &row);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].stack_size(), 50);
        assert_eq!(items[1].stack_size(), 50);
        assert_eq!(items[2].stack_size(), 20);
    }

    #[test]
    fn collect_empty_bag_slots_skips_equipment_and_occupied_bag_slots() {
        let potion = consumable_def(12, 50);
        let mut inv = PlayerInventory::for_test(20); // 17 equipment + 3 bag slots (17, 18, 19)
        let slot17 = inv.slot_from_raw(17).unwrap();
        inv.put_item_at(
            slot17,
            Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: potion,
                variance: None,
                type_data: ItemTypeData::Consumable { amount: 10 },
            },
        )
        .unwrap();

        let free = collect_empty_bag_slots(&inv, 3);
        assert_eq!(free.len(), 2);
        assert_eq!(free[0].as_raw(), 18);
        assert_eq!(free[1].as_raw(), 19);
    }
}
