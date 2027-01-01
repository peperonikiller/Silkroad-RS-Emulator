use crate::comp::inventory::{apply_inventory_tx, PlayerInventory};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::chest::build_item_content_data;
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, ProgressionWrites};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use chrono::{DateTime, Utc};
use silkroad_game_base::{Inventory, InventoryChange, Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::inventory::ItemInfo;
use silkroad_protocol::item_chest::{
    ItemChestClaimRequest, ItemChestClaimResponse, ItemChestClaimedSlot, ItemChestClose, ItemChestEntry,
    ItemChestEntryItem, ItemChestHistoryEntry, ItemChestHistoryPage, ItemChestHistoryRequest,
    ItemChestHistoryResponse, ItemChestListRequest, ItemChestListResponse, ItemChestNotify,
    ITEM_CHEST_ERROR_INVENTORY_FULL, ITEM_CHEST_ERROR_UNAVAILABLE, ITEM_CHEST_SOURCE_EVENT,
    ITEM_CHEST_SOURCE_WEB_GACHA, ITEM_CHEST_SOURCE_WEB_MALL,
};
use std::collections::VecDeque;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const ITEMS_PER_PAGE: usize = 20;
const FIRST_BAG_SLOT: u8 = 17;
const MAX_WAITING_CLAIMS: usize = 8;

struct ClaimedChestRow {
    item_ref_id: u32,
    amount: u32,
    upgrade_level: u8,
    variance: Option<u64>,
}

enum ItemChestOutcome {
    List(ItemChestListResponse),
    History(ItemChestHistoryResponse),
    NotifyIfPending(bool),
}

enum ClaimOutcome {
    /// The entry is marked as claimed and these stacks are in the bag.
    Delivered(Vec<(MainInventorySlot, Item)>),
    Refused(u16),
    /// The connection was lost at COMMIT. Only a reload can tell.
    Uncertain,
}

struct PendingClaim {
    player: Entity,
    serial_id: i64,
    result: Receiver<Result<ClaimOutcome, sqlx::Error>>,
}

type ItemChestQuery = Receiver<Result<ItemChestOutcome, sqlx::Error>>;

#[derive(Resource, Default)]
pub(crate) struct PendingItemChest {
    queries: Vec<(Entity, ItemChestQuery)>,
    claims: Vec<PendingClaim>,
    /// A claim locks the bag, so further ones run after it.
    waiting: VecDeque<(Entity, i64)>,
}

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
    pending.queries.push((entity, rx));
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
        if pending.queries.iter().filter(|(e, _)| *e == event.player).count() >= 8 {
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
                            name: chest_item_name(&item_code),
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
        pending.queries.push((event.player, rx));
    }
}

pub(crate) fn handle_claim_request(
    mut requests: MessageReader<PlayerInputEvent<ItemChestClaimRequest>>,
    mut players: Query<(&Player, &Client, &mut PlayerInventory)>,
    mut progression: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut pending: ResMut<PendingItemChest>,
) {
    for event in requests.read() {
        if pending.waiting.iter().filter(|(e, _)| *e == event.player).count() < MAX_WAITING_CLAIMS {
            pending.waiting.push_back((event.player, event.input.serial_id as i64));
        }
    }
    let PendingItemChest { claims, waiting, .. } = &mut *pending;
    waiting.retain(|&(entity, serial_id)| {
        if claims.iter().any(|claim| claim.player == entity) {
            return true;
        }
        let Ok((player, client, mut inventory)) = players.get_mut(entity) else {
            return false;
        };
        if player.character.state != SpawningState::Finished {
            return false;
        }
        if inventory.busy() {
            client.send(ItemChestClaimResponse::Failure { error_code: ITEM_CHEST_ERROR_UNAVAILABLE });
            return false;
        }
        // The stored bag must match the one the stacks are placed into.
        flush_inventory(&mut progression, &tasks, &pool, player, &mut inventory);
        inventory.quest_pending = true;
        let work = claim(
            (**pool).clone(),
            player.user.id,
            player.character.id,
            player.character.name.clone(),
            serial_id,
            inventory.preview(),
            |ref_id| WorldData::items().find_id(ref_id),
        );
        let result = progression.enqueue(&tasks, player.user.id, work);
        claims.push(PendingClaim { player: entity, serial_id, result });
        false
    });
}

/// Lock pending entries in list order. Take All spans pages and must fit in
/// full. Never split a purchase or commit a claim without its inventory rows.
async fn claim(
    pool: sqlx::PgPool,
    user_id: i32,
    character_id: u32,
    character_name: String,
    serial_id: i64,
    mut bag: Inventory,
    find: impl Fn(u32) -> Option<&'static silkroad_data::itemdata::RefItemData>,
) -> Result<ClaimOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;
    // Each entry needs at least one slot. Read one extra to detect overflow
    // without locking an unbounded backlog of deliveries.
    let capacity = bag.size().saturating_sub(usize::from(FIRST_BAG_SLOT));
    let rows: Vec<(i64, i32, i32, i16, Option<i64>)> = sqlx::query_as(
        "SELECT id, item_ref_id, amount, upgrade_level, variance FROM account_item_chest \
         WHERE user_id = $1 AND claimed_at IS NULL AND ($2::bigint = 0 OR id = $2) \
         ORDER BY id LIMIT $3 FOR UPDATE",
    )
    .bind(user_id)
    .bind(serial_id)
    .bind(capacity as i64 + 1)
    .fetch_all(&mut *tx)
    .await?;
    if rows.is_empty() {
        return Ok(ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE));
    }
    if rows.len() > capacity {
        return Ok(ClaimOutcome::Refused(ITEM_CHEST_ERROR_INVENTORY_FULL));
    }
    let mut ids = Vec::with_capacity(rows.len());
    let mut stacks = Vec::with_capacity(rows.len());
    for (id, item_ref_id, amount, upgrade_level, variance) in rows {
        let row = ClaimedChestRow {
            item_ref_id: item_ref_id.max(0) as u32,
            amount: amount.max(0) as u32,
            upgrade_level: upgrade_level.clamp(0, i16::from(u8::MAX)) as u8,
            variance: variance.map(|v| v as u64),
        };
        let Some(item_def) = find(row.item_ref_id) else {
            return Ok(ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE));
        };
        let placed = match plan_claim(&bag, item_def, &row) {
            Ok(placed) => placed,
            Err(code) => return Ok(ClaimOutcome::Refused(code)),
        };
        for (slot, item) in placed {
            if bag.put_item_at(slot, item).is_err() {
                return Ok(ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE));
            }
            stacks.push((slot, item));
        }
        ids.push(id);
    }
    let slots: Vec<i16> = stacks.iter().map(|(slot, _)| i16::from(slot.as_raw())).collect();
    let occupied: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM character_items WHERE character_id = $1 AND slot = ANY($2))",
    )
    .bind(character_id as i32)
    .bind(slots)
    .fetch_one(&mut *tx)
    .await?;
    if occupied {
        return Ok(ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE));
    }
    let marked = sqlx::query(
        "UPDATE account_item_chest SET claimed_at = NOW(), claimed_by_character = $3 \
         WHERE user_id = $1 AND id = ANY($2) AND claimed_at IS NULL",
    )
    .bind(user_id)
    .bind(&ids)
    .bind(character_name)
    .execute(&mut *tx)
    .await?;
    if marked.rows_affected() != ids.len() as u64 {
        return Ok(ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE));
    }
    let changes: Vec<_> = stacks
        .iter()
        .map(|&(slot, item)| InventoryChange::AddItem { slot, item })
        .collect();
    apply_inventory_tx(&mut tx, character_id, &changes, None).await?;
    Ok(match tx.commit().await {
        Ok(()) => ClaimOutcome::Delivered(stacks),
        Err(_) => ClaimOutcome::Uncertain,
    })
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
        if pending.queries.iter().filter(|(e, _)| *e == event.player).count() >= 8 {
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
                        item_name: chest_item_name(&item_code),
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
        pending.queries.push((event.player, rx));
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
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    pending.queries.retain_mut(|(entity, operation)| {
        match operation.try_recv() {
            Ok(Ok(outcome)) => {
                let Ok((client, ..)) = players.get(*entity) else {
                    return false;
                };
                match outcome {
                    ItemChestOutcome::List(packet) => client.send(packet),
                    ItemChestOutcome::History(packet) => client.send(packet),
                    ItemChestOutcome::NotifyIfPending(true) => client.send(ItemChestNotify),
                    ItemChestOutcome::NotifyIfPending(false) => {},
                }
            },
            Ok(Err(error)) => tracing::warn!(%error, "Item chest database request failed"),
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => {},
        }
        false
    });
    pending.claims.retain_mut(|claim| {
        let outcome = match claim.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(outcome)) => outcome,
            Ok(Err(error)) => {
                tracing::warn!(%error, serial_id = claim.serial_id, "Item chest claim rolled back");
                ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)
            },
            Err(TryRecvError::Closed) => ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE),
        };
        // After a disconnect the next login loads the item with the bag.
        let Ok((client, player, mut inventory)) = players.get_mut(claim.player) else {
            return false;
        };
        flush_inventory(&mut progression, &tasks, &pool, player, &mut inventory);
        match settle_claim(&mut inventory, outcome) {
            Some(response) => {
                if let ItemChestClaimResponse::Success { items } = &response {
                    tracing::info!(
                        user_id = player.user.id,
                        character_id = player.character.id,
                        serial_id = claim.serial_id,
                        slots = items.len(),
                        "Claimed item from HUD item chest into inventory"
                    );
                }
                client.send(response);
            },
            None => {
                tracing::warn!(serial_id = claim.serial_id, "Item chest claim has an unknown result. Reload required.");
                disconnect.write(ClientDisconnectedEvent(claim.player));
            },
        }
        false
    });
}

/// Show a stored claim in the live bag and unlock it. Returns nothing and keeps
/// the bag locked if only a reload can tell what is stored.
fn settle_claim(inventory: &mut PlayerInventory, outcome: ClaimOutcome) -> Option<ItemChestClaimResponse> {
    let response = match outcome {
        ClaimOutcome::Delivered(stacks) => {
            let mut next = inventory.preview();
            let mut items = Vec::with_capacity(stacks.len());
            for (slot, item) in stacks {
                if next.get_item_at(slot).is_some() || next.put_item_at(slot, item).is_err() {
                    return None;
                }
                items.push(ItemChestClaimedSlot {
                    slot: slot.as_raw(),
                    item: ItemInfo {
                        rent: crate::game::devil::rent(&item),
                        content: build_item_content_data(&item),
                    },
                });
            }
            inventory.apply_quest_inventory(next);
            ItemChestClaimResponse::Success { items }
        },
        ClaimOutcome::Refused(error_code) => ItemChestClaimResponse::Failure { error_code },
        ClaimOutcome::Uncertain => return None,
    };
    inventory.quest_pending = false;
    Some(response)
}

fn plan_claim(
    inventory: &Inventory,
    item_def: &'static silkroad_data::itemdata::RefItemData,
    row: &ClaimedChestRow,
) -> Result<Vec<(MainInventorySlot, Item)>, u16> {
    if row.amount == 0 {
        return Err(ITEM_CHEST_ERROR_UNAVAILABLE);
    }
    // Match the login decoder, including unused pets and other non-stackable items.
    let is_equippable = PlayerInventory::uses_equipment_data(item_def)
        .ok_or(ITEM_CHEST_ERROR_UNAVAILABLE)?;
    let max_stack = if is_equippable { 1 } else { u32::from(item_def.max_stack_size.max(1)) };
    // Bound allocation by the actual bag, even for a very large stored reward.
    let needed = row.amount.div_ceil(max_stack) as usize;
    if needed > inventory.size().saturating_sub(usize::from(FIRST_BAG_SLOT)) {
        return Err(ITEM_CHEST_ERROR_INVENTORY_FULL);
    }
    let slots = collect_empty_bag_slots(inventory, needed);
    if slots.len() != needed {
        return Err(ITEM_CHEST_ERROR_INVENTORY_FULL);
    }

    let mut remaining = row.amount;
    let mut items = Vec::with_capacity(needed);
    for slot in slots {
        let count = remaining.min(max_stack);
        remaining -= count;
        let type_data = if is_equippable {
            ItemTypeData::Equipment {
                durability: None,
                upgrade_level: row.upgrade_level,
            }
        } else {
            ItemTypeData::Consumable { amount: count as u16 }
        };
        let item = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: item_def,
            variance: row.variance,
            type_data,
        };
        items.push((slot, item));
    }
    Ok(items)
}

fn collect_empty_bag_slots(inventory: &Inventory, needed: usize) -> Vec<MainInventorySlot> {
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

fn chest_item_name(item_code: &str) -> String {
    if let Some(name) = crate::mall::catalog::item_name(item_code) {
        return name.to_owned();
    }
    // Keep the original labels if the server couldn't load the pack.
    match item_code {
        "ITEM_ETC_HP_POTION_02" => "HP Recovery Potion (Small)".to_string(),
        "ITEM_ETC_MP_POTION_02" => "MP Recovery Potion (Small)".to_string(),
        "ITEM_ETC_ARCHEMY_POTION_SPEED_11" => "Drug of Wind".to_string(),
        "ITEM_ETC_SCROLL_RETURN_03" => "Return Scroll".to_string(),
        "ITEM_MALL_REVERSE_RETURN_SCROLL" => "Reverse Return Scroll".to_string(),
        "ITEM_MALL_REPAIR_HAMMER" => "Repair Hammer".to_string(),
        "ITEM_MALL_SKILLPOINT_SCROLL" => "Skill Point Scroll".to_string(),
        other => ["ITEM_PRE_MALL_", "ITEM_MALL_", "ITEM_"]
            .iter()
            .find_map(|prefix| other.strip_prefix(prefix).filter(|s| !s.is_empty()))
            .map_or_else(|| other.to_owned(), |suffix| suffix.replace('_', " ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
    use silkroad_definitions::TypeId;
    use std::time::Duration;

    #[test]
    fn chest_keeps_legacy_labels_and_handles_unlisted_items() {
        assert_eq!(chest_item_name("ITEM_ETC_HP_POTION_02"), "HP Recovery Potion (Small)");
        assert_eq!(chest_item_name("ITEM_PRE_MALL_TEST_GIFT"), "TEST GIFT");
        assert_eq!(chest_item_name("Special delivery"), "Special delivery");
    }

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
            can_trade: true,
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

    fn weapon_def() -> &'static RefItemData {
        let mut weapon = consumable_def(71, 1).clone();
        weapon.common.type_id = TypeId(3, 1, 6, 2);
        Box::leak(Box::new(weapon))
    }

    #[test]
    fn build_items_for_claim_splits_oversized_stacks_cleanly() {
        let potion = consumable_def(12, 50);
        let row = ClaimedChestRow {
            item_ref_id: 12,
            amount: 120,
            upgrade_level: 0,
            variance: None,
        };
        let items = plan_claim(&PlayerInventory::for_test(20), potion, &row).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].1.stack_size(), 50);
        assert_eq!(items[1].1.stack_size(), 50);
        assert_eq!(items[2].1.stack_size(), 20);
    }

    #[test]
    fn equipment_claims_need_space_for_every_piece() {
        let weapon = weapon_def();
        let mut row = ClaimedChestRow {
            item_ref_id: 71,
            amount: 33,
            upgrade_level: 3,
            variance: Some(95),
        };
        let mut inv = PlayerInventory::for_test(50);
        let items = plan_claim(&inv, weapon, &row).unwrap();
        assert_eq!(items.len(), 33);
        assert!(items.iter().all(|(_, item)| item.variance == Some(95)
            && matches!(item.type_data, ItemTypeData::Equipment { upgrade_level: 3, .. })));
        let occupied = inv.slot_from_raw(18).unwrap();
        inv.put_item_at(occupied, potions(1)).unwrap();
        assert!(matches!(plan_claim(&inv, weapon, &row), Err(ITEM_CHEST_ERROR_INVENTORY_FULL)));
        row.amount = 0;
        assert!(matches!(plan_claim(&inv, weapon, &row), Err(ITEM_CHEST_ERROR_UNAVAILABLE)));
        row.amount = i32::MAX as u32;
        assert!(matches!(plan_claim(&inv, weapon, &row), Err(ITEM_CHEST_ERROR_INVENTORY_FULL)));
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

    fn potions(amount: u16) -> Item {
        Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: consumable_def(12, 50),
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        }
    }

    #[test]
    fn a_claim_that_does_not_fit_is_refused_as_a_whole() {
        let inv = PlayerInventory::for_test(19); // two bag slots
        let potion = consumable_def(12, 50);
        let mut row = ClaimedChestRow { item_ref_id: 12, amount: 120, upgrade_level: 0, variance: None };
        assert!(matches!(plan_claim(&inv, potion, &row), Err(ITEM_CHEST_ERROR_INVENTORY_FULL)));
        row.amount = 70;
        let placed = plan_claim(&inv, potion, &row).unwrap();
        assert_eq!(placed.iter().map(|(slot, _)| slot.as_raw()).collect::<Vec<_>>(), [17, 18]);
    }

    #[test]
    fn a_stored_claim_reaches_the_bag_once_and_is_not_saved_again() {
        use silkroad_game_base::ChangeTracked;
        let mut inv = PlayerInventory::for_test(20);
        let slot = inv.slot_from_raw(17).unwrap();
        inv.quest_pending = true;
        let Some(ItemChestClaimResponse::Success { items }) =
            settle_claim(&mut inv, ClaimOutcome::Delivered(vec![(slot, potions(20))]))
        else {
            panic!("claim was not delivered")
        };
        assert_eq!(items.len(), 1);
        assert!(!inv.busy());
        assert_eq!(inv.get_item_at(slot).unwrap().stack_size(), 20);
        assert!(inv.changes().is_empty());
    }

    #[test]
    fn failed_and_unknown_claims_never_show_an_item() {
        let mut inv = PlayerInventory::for_test(20);
        inv.quest_pending = true;
        assert!(matches!(
            settle_claim(&mut inv, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)),
            Some(ItemChestClaimResponse::Failure { error_code: ITEM_CHEST_ERROR_UNAVAILABLE })
        ));
        assert!(!inv.busy());
        inv.quest_pending = true;
        assert!(settle_claim(&mut inv, ClaimOutcome::Uncertain).is_none());
        assert!(inv.busy(), "locked until the session is reloaded");
        assert_eq!(inv.items().count(), 0);
    }

    #[test]
    fn repeating_an_inventory_save_cannot_undo_a_swap() {
        let mut inv = PlayerInventory::for_test(20);
        let [a, b, c] = [17, 18, 19].map(|raw| inv.slot_from_raw(raw).unwrap());
        inv.put_item_at(a, potions(10)).unwrap();
        let mut other = potions(1);
        other.reference = consumable_def(13, 1);
        inv.put_item_at(b, other).unwrap();
        assert_eq!(inv.take_final_slots().len(), 2);
        inv.move_item(a, b, 10).unwrap(); // swap
        inv.move_item(a, c, 1).unwrap(); // then on to the free slot
        let changes = inv.take_final_slots();
        // Only final contents, so applying the list again changes nothing.
        assert_eq!(changes.len(), 3);
        for (change, (raw, id)) in changes.iter().zip([(17, None), (18, Some(12)), (19, Some(13))]) {
            match change {
                InventoryChange::AddItem { slot, item } => {
                    assert_eq!((slot.as_raw(), Some(item.reference.common.ref_id)), (raw, id));
                },
                InventoryChange::RemoveItem { slot } => assert_eq!((slot.as_raw(), None), (raw, id)),
                _ => panic!("a relative change is not safe to repeat"),
            }
        }
        assert!(inv.take_final_slots().is_empty());
    }

    #[tokio::test]
    #[ignore = "local Media and disposable LAMP_TEST_OWNER with lamp.sql and synced item lookup"]
    async fn web_lamp_rewards_reach_the_bag_once() -> Result<(), sqlx::Error> {
        let items = crate::world::packed_test_items();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .connect(&std::env::var("LAMP_TEST_OWNER").unwrap()).await?;
        sqlx::raw_sql(
            "SET search_path TO pg_temp;
             CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING DEFAULTS);
             CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING DEFAULTS);
             CREATE UNIQUE INDEX ON character_items (character_id, slot);
             INSERT INTO account_item_chest (id,user_id,item_ref_id,item_code,amount,source_type)
             SELECT ref,5,ref,code,1,2 FROM public.road_lamp_pool(1)"
        ).execute(&pool).await?;
        let refs: Vec<i32> = sqlx::query_scalar("SELECT item_ref_id FROM account_item_chest")
            .fetch_all(&pool).await?;
        assert_eq!(refs.len(), 7);
        for id in refs {
            let run = || claim(pool.clone(), 5, 11, "Fixture".into(), i64::from(id),
                PlayerInventory::for_test(49).preview(), |key| items.find_id(key));
            let ClaimOutcome::Delivered(stacks) = run().await? else { panic!("lamp item {id}") };
            assert_eq!(stacks.len(), 1);
            assert!(matches!(run().await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)));
            let saved: (i32, i16) = sqlx::query_as(
                "DELETE FROM character_items WHERE character_id=11 AND slot=17 RETURNING item_obj_id, amount"
            ).fetch_one(&pool).await?;
            assert_eq!(saved, (id, 1));
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "local Media and disposable SILKROAD_MALL_TEST_DATABASE with the synced catalog"]
    async fn every_mall_package_reaches_the_bag_once() -> Result<(), sqlx::Error> {
        use silkroad_definitions::type_id::ObjectType;
        let items = crate::world::packed_test_items();
        silkroad_protocol::spawn::register_ref_id(items.iter().filter_map(|def| {
            Some((def.common.ref_id, ObjectType::from_type_id(&def.common.type_id)?))
        }).collect());
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .connect(&std::env::var("SILKROAD_MALL_TEST_DATABASE").unwrap()).await?;
        sqlx::raw_sql(
            "SET search_path TO pg_temp;
             CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING DEFAULTS);
             CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING DEFAULTS);
             CREATE UNIQUE INDEX ON character_items (character_id, slot);
             INSERT INTO account_item_chest (id, user_id, item_ref_id, item_code, amount)
             SELECT package_id, 5, ref_id, code, amount FROM public.silk_catalog
             WHERE server_id=(SELECT min(server_id) FROM public.silk_catalog)"
        ).execute(&pool).await?;
        let offers: Vec<(i64, i32, i32)> = sqlx::query_as(
            "SELECT id, item_ref_id, amount FROM account_item_chest ORDER BY id"
        ).fetch_all(&pool).await?;
        assert_eq!(offers.len(), 839);
        for (serial, id, quantity) in offers {
            let run = || claim(pool.clone(), 5, 11, "Fixture".into(), serial,
                PlayerInventory::for_test(49).preview(), |key| items.find_id(key));
            let ClaimOutcome::Delivered(stacks) = run().await? else { panic!("package {serial} item {id}") };
            assert_eq!(stacks.len(), 1, "package {serial}");
            let (slot, item) = stacks[0];
            assert_eq!(u8::from(slot), FIRST_BAG_SLOT);
            assert_eq!(i32::from(item.stack_size()), quantity);
            let content = crate::game::chest::build_item_content_data(&item);
            assert_eq!(content.res_id, id as u32);
            assert!(content.pet_state.is_some() || content.equipment_data.is_some()
                || content.expendable_data.is_some(), "missing payload for {id}");
            assert!(matches!(run().await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)));
            let saved: (i32, i16) = sqlx::query_as(
                "DELETE FROM character_items WHERE character_id=11 AND slot=17 RETURNING item_obj_id, amount"
            ).fetch_one(&pool).await?;
            assert_eq!(saved, (id, quantity as i16));
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires DATABASE_URL and Media.pk2, temporary tables only"]
    async fn take_all_delivers_the_web_mall_batch_once_or_leaves_every_row_pending() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap()).await?;
        sqlx::raw_sql(
            "SET search_path TO pg_temp;
             CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING DEFAULTS);
             CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING DEFAULTS);
             CREATE UNIQUE INDEX ON character_items (character_id, slot);
             INSERT INTO account_item_chest (id, user_id, item_ref_id, item_code, amount)
             VALUES (1,5,35340,'ITEM_PRE_MALL_AVATAR_M_EVENT_WINTER_HAT',1),
                    (2,6,35208,'OTHER_ACCOUNT',11), (3,5,35208,'ITEM_PRE_MALL_REVERSE_RETURN_SCROLL',11),
                    (4,5,35208,'ALREADY_TAKEN',11);
             UPDATE account_item_chest SET claimed_at=now(),claimed_by_character='Earlier' WHERE id=4;",
        ).execute(&pool).await?;
        let items = crate::world::packed_test_items();
        let take = |size| claim(pool.clone(), 5, 11, "Fixture".into(),
            ItemChestClaimRequest::TAKE_ALL.serial_id as i64, PlayerInventory::for_test(size).preview(),
            |id| items.find_id(id));
        let state = || sqlx::query_as::<_, (i64, i64)>(
            "SELECT (SELECT count(*) FROM account_item_chest WHERE claimed_at IS NOT NULL),
                    (SELECT count(*) FROM character_items)",
        ).fetch_one(&pool);
        assert!(matches!(take(18).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_INVENTORY_FULL)));
        assert_eq!(state().await?, (1, 0));
        // Force the second insert to fail after both claim markers have been written.
        sqlx::query("ALTER TABLE character_items ADD CONSTRAINT reject_slot CHECK (slot<>18)")
            .execute(&pool).await?;
        assert!(take(19).await.is_err());
        assert_eq!(state().await?, (1, 0));
        sqlx::query("ALTER TABLE character_items DROP CONSTRAINT reject_slot").execute(&pool).await?;
        let mut inv = PlayerInventory::for_test(19);
        let Some(ItemChestClaimResponse::Success { items }) = settle_claim(&mut inv, take(19).await?) else {
            panic!("expected both deliveries");
        };
        assert_eq!(items.iter().map(|i| (i.slot, i.item.content.res_id)).collect::<Vec<_>>(),
            [(17, 35340), (18, 35208)]);
        assert_eq!(inv.get_item_at(inv.slot_from_raw(18).unwrap()).unwrap().stack_size(), 11);
        assert!(matches!(take(19).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)));
        assert_eq!(state().await?, (3, 2));
        let claimed: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM account_item_chest WHERE claimed_by_character='Fixture' ORDER BY id"
        ).fetch_all(&pool).await?;
        assert_eq!(claimed, [1,3]);
        let persisted: Vec<(i16,i32,i16)> = sqlx::query_as(
            "SELECT slot,item_obj_id,amount FROM character_items WHERE character_id=11 ORDER BY slot"
        ).fetch_all(&pool).await?;
        assert_eq!(persisted, [(17,35340,1),(18,35208,11)]);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires DATABASE_URL, temporary tables only"]
    async fn a_claim_marks_the_entry_and_stores_the_item_together() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "SET search_path TO pg_temp;
             CREATE TEMP TABLE account_item_chest (LIKE public.account_item_chest INCLUDING DEFAULTS);
             CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING DEFAULTS);
             CREATE UNIQUE INDEX ON character_items (character_id, slot);
             INSERT INTO account_item_chest (id, user_id, item_ref_id, item_code, amount)
             VALUES (1, 5, 12, 'ITEM_TEST_12', 60), (2, 5, 99, 'UNKNOWN', 1);
             INSERT INTO account_item_chest (id, user_id, item_ref_id, item_code, amount, upgrade_level, variance)
             VALUES (3, 5, 71, 'ITEM_TEST_71', 33, 3, 95);",
        )
        .execute(&pool)
        .await?;
        let run = |id, slots| {
            claim(pool.clone(), 5, 11, "Fixture".into(), id, PlayerInventory::for_test(slots).preview(), |id| {
                (id == 12).then(|| consumable_def(12, 50))
            })
        };
        let state = || {
            sqlx::query_as::<_, (i64, i64)>(
                "SELECT (SELECT count(*) FROM account_item_chest WHERE claimed_at IS NOT NULL),
                        (SELECT COALESCE(sum(amount), 0)::bigint FROM character_items)",
            )
            .fetch_one(&pool)
        };
        // One free slot cannot take two stacks, and unknown items stay claimable.
        assert!(matches!(run(1, 18).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_INVENTORY_FULL)));
        assert!(matches!(run(2, 20).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)));
        assert_eq!(state().await?, (0, 0));
        assert!(matches!(run(1, 20).await?, ClaimOutcome::Delivered(stacks) if stacks.len() == 2));
        assert_eq!(state().await?, (1, 60));
        assert!(matches!(run(1, 20).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)));
        assert_eq!(state().await?, (1, 60));

        let weapon = weapon_def();
        let equip = |size| {
            claim(pool.clone(), 5, 12, "Other".into(), 3, PlayerInventory::for_test(size).preview(), |id| {
                (id == 71).then_some(weapon)
            })
        };
        // The last piece needs its own slot. Refusal must roll back the claim marker too.
        assert!(matches!(equip(49).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_INVENTORY_FULL)));
        assert_eq!(state().await?, (1, 60));
        assert!(matches!(equip(50).await?, ClaimOutcome::Delivered(items) if items.len() == 33));
        assert!(matches!(equip(50).await?, ClaimOutcome::Refused(ITEM_CHEST_ERROR_UNAVAILABLE)));
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM character_items WHERE character_id = 12 AND upgrade_level = 3 AND variance = 95",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(stored, 33);
        Ok(())
    }
}
