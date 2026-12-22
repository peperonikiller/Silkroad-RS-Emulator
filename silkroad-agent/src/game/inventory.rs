use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::exp::{Leveled, SP};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, MonsterBundle, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::player::{Buffed, CharacterRace, FlowerBuff, PendingReturnScroll, Player, SpeedDrugBuff};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{Despawn, GameEntity, Health, Mana};
use crate::ext::{ActionIdCounter, DbPool, EntityIdPool, Navmesh};
use crate::agent::state::{Dead, Moving, PerformingSkill};
use crate::sync::{SynchronizationCollector, Update};
use crate::game::chest::{
    persist_chest_gold_transfer, persist_chest_ops, save_storage_transfer, AccountChest, ChestSlotDbOp,
};
use crate::game::drop::SpawnDrop;
use crate::game::loot::LootResource;
use crate::game::recovery::{
    optional_teleport_to_id, player_return_point, start_scroll_teleport, Recovery, ReturnPointSave,
};
use crate::input::PlayerInputEvent;
use crate::persistence::{ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_data::DataEntry;
use silkroad_data::skilldata::SkillParam;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::type_id::{
    ObjectConsumable, ObjectConsumableItemMall, ObjectConsumableRecovery, ObjectConsumableScroll, ObjectItem,
    ObjectType,
};
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::character::{MacroStatus, MACRO_HUNT, MACRO_POTION, MACRO_SKILL};
use silkroad_protocol::inventory::{
    BuybackRequest, BuybackResponse, InventoryOperation, InventoryOperationError, InventoryOperationRequest, InventoryOperationResponseData,
    InventoryOperationResult, ItemDurabilityUpdate, ItemRepairRequest, ItemRepairResponse, ItemUseRequest,
    ItemUseResponse,
};
use silkroad_protocol::world::{
    EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate, EntityUpdateState, SingleBuffRemoved,
    TimedItemBuffAdded, UpdatedState, NPC_MENU_BIT_STORAGE,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[path = "merchant.rs"]
mod merchant;

#[path = "public_drop.rs"]
mod public_drop;

use super::target::{OpenShop, Target};
use silkroad_game_base::ChangeTracked;
type ShopContext<'a> = (&'a Health, Option<&'a Target>, Option<&'a OpenShop>);

const INVALID_ITEM: u16 = 0x1803;
const STORAGE_DEPOSIT_FEE_GOLD: u64 = 100;
const MAX_SHOP_INTERACTION_DISTANCE_SQ: f32 = 500.0 * 500.0;

pub(crate) fn current_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn handle_inventory_input(
    mut query: Query<(
        &Client,
        &Player,
        &Leveled,
        &CharacterRace,
        &GameEntity,
        &mut PlayerInventory,
        &mut GoldPouch,
        &Position,
        &mut GoalTracker,
        Option<&mut AccountChest>,
        ShopContext<'_>,
    )>,
    mut item_spawn: MessageWriter<SpawnDrop>,
    mut drops: Local<public_drop::Pending>,
    mut reader: MessageReader<PlayerInputEvent<InventoryOperation>>,
    loot: Res<LootResource>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut progression: ResMut<ProgressionWrites>,
    mut vitals: ResMut<VitalWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    drops.finish(&mut item_spawn, |entity, character, slot, committed| {
        let Ok((client, player, _, _, _, mut inventory, ..)) = query.get_mut(entity) else { return };
        if player.character.id != character { return }
        inventory.quest_pending = false;
        if committed {
            // The slot is locked from validation through the DELETE. Do not queue another removal.
            let mut next = inventory.preview();
            next.remove_from_slot(slot);
            inventory.apply_quest_inventory(next);
            client.send(InventoryOperationResult::Success(InventoryOperationResponseData::DropItem { slot: slot.into() }));
        } else {
            client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
        }
    });
    for event in reader.read() {
        let Ok((client, player, level, race, model, mut inventory, mut gold, position, mut goal, chest, shop_context)) =
            query.get_mut(event.player)
        else {
            continue;
        };

        if inventory.busy() {
            client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
            continue;
        }
        match event.input.data {
            // Never reserve an item or gold without a validated two-party session.
            InventoryOperationRequest::OfferItem { .. }
            | InventoryOperationRequest::RemoveOffer { .. }
            | InventoryOperationRequest::OfferGold { .. } => {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotTrade));
            },
            InventoryOperationRequest::MoveChest {
                source,
                target,
                amount,
                npc_unique_id,
            } => {
                let Some(mut chest) = chest else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let valid_npc = lookup
                    .get_entity_for_id(npc_unique_id)
                    .and_then(|npc_entity| npcs.get(npc_entity).ok().map(|data| (npc_entity, data)))
                    .filter(|(_, (npc_pos, npc, _))| {
                        (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) != 0
                            && npc_pos.position().distance2(position.position().0) < MAX_SHOP_INTERACTION_DISTANCE_SQ
                    });
                let Some((npc_entity, _)) = valid_npc else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                chest.set_open_npc(Some(npc_entity));
                match chest.move_within(source, target, amount) {
                    Ok((moved, ops)) => {
                        persist_chest_ops(&mut progression, &tasks, &pool, player.user.id, ops);
                        client.send(InventoryOperationResult::Success(
                            InventoryOperationResponseData::MoveChest {
                                source_slot: source,
                                target_slot: target,
                                amount: moved,
                            },
                        ));
                    },
                    Err(err) => {
                        client.send(InventoryOperationResult::Failure(err));
                    },
                }
            },
            InventoryOperationRequest::DepositItem {
                inventory_slot,
                chest_slot,
                npc_unique_id,
            } => {
                let Some(mut chest) = chest else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let valid_npc = lookup
                    .get_entity_for_id(npc_unique_id)
                    .and_then(|npc_entity| npcs.get(npc_entity).ok().map(|data| (npc_entity, data)))
                    .filter(|(_, (npc_pos, npc, _))| {
                        (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) != 0
                            && npc_pos.position().distance2(position.position().0) < MAX_SHOP_INTERACTION_DISTANCE_SQ
                    });
                let Some((npc_entity, _)) = valid_npc else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let Ok(inv_slot) = inventory.slot_from_raw(inventory_slot) else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                if inventory.get_item_at(inv_slot).is_some_and(crate::game::quest::is_quest_item) {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotBeStored));
                    continue;
                }
                if gold.amount() < STORAGE_DEPOSIT_FEE_GOLD {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::NotEnoughGold));
                    continue;
                }
                chest.set_open_npc(Some(npc_entity));
                match chest.deposit_from_inventory(&mut inventory, inv_slot, chest_slot) {
                    Ok(ops) => {
                        gold.spend(STORAGE_DEPOSIT_FEE_GOLD);
                        save_storage(
                            &mut progression, &mut vitals, &tasks, &pool, player,
                            &mut inventory, Some(gold.amount()), ops,
                        );
                        client.send(InventoryOperationResult::Success(
                            InventoryOperationResponseData::DepositItem {
                                inventory_slot,
                                chest_slot,
                            },
                        ));
                    },
                    Err(err) => {
                        client.send(InventoryOperationResult::Failure(err));
                    },
                }
            },
            InventoryOperationRequest::WithdrawItem {
                chest_slot,
                inventory_slot,
                npc_unique_id,
            } => {
                let Some(mut chest) = chest else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let valid_npc = lookup
                    .get_entity_for_id(npc_unique_id)
                    .and_then(|npc_entity| npcs.get(npc_entity).ok().map(|data| (npc_entity, data)))
                    .filter(|(_, (npc_pos, npc, _))| {
                        (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) != 0
                            && npc_pos.position().distance2(position.position().0) < MAX_SHOP_INTERACTION_DISTANCE_SQ
                    });
                let Some((npc_entity, _)) = valid_npc else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let Ok(inv_slot) = inventory.slot_from_raw(inventory_slot) else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                chest.set_open_npc(Some(npc_entity));
                match chest.withdraw_to_inventory(&mut inventory, chest_slot, inv_slot) {
                    Ok(ops) => {
                        save_storage(
                            &mut progression, &mut vitals, &tasks, &pool, player,
                            &mut inventory, None, ops,
                        );
                        client.send(InventoryOperationResult::Success(
                            InventoryOperationResponseData::WithdrawItem {
                                chest_slot,
                                inventory_slot,
                            },
                        ));
                    },
                    Err(err) => {
                        client.send(InventoryOperationResult::Failure(err));
                    },
                }
            },
            InventoryOperationRequest::DepositGold { amount } => {
                let Some(mut chest) = chest else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let near_storage_npc = chest
                    .open_npc()
                    .and_then(|npc_entity| npcs.get(npc_entity).ok())
                    .is_some_and(|(npc_pos, npc, _)| {
                        (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) != 0
                            && npc_pos.position().distance2(position.position().0) < MAX_SHOP_INTERACTION_DISTANCE_SQ
                    });
                if !near_storage_npc {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                }
                match chest.deposit_gold(&mut gold, amount) {
                    Ok(new_chest_gold) => {
                        persist_chest_gold_transfer(
                            &mut progression,
                            &mut vitals,
                            &tasks,
                            &pool,
                            player.user.id,
                            player.character.id,
                            new_chest_gold,
                            gold.amount(),
                        );
                        client.send(InventoryOperationResult::Success(
                            InventoryOperationResponseData::DepositGold { amount },
                        ));
                    },
                    Err(err) => {
                        client.send(InventoryOperationResult::Failure(err));
                    },
                }
            },
            InventoryOperationRequest::WithdrawGold { amount } => {
                let Some(mut chest) = chest else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let near_storage_npc = chest
                    .open_npc()
                    .and_then(|npc_entity| npcs.get(npc_entity).ok())
                    .is_some_and(|(npc_pos, npc, _)| {
                        (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) != 0
                            && npc_pos.position().distance2(position.position().0) < MAX_SHOP_INTERACTION_DISTANCE_SQ
                    });
                if !near_storage_npc {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                }
                match chest.withdraw_gold(&mut gold, amount) {
                    Ok(new_chest_gold) => {
                        persist_chest_gold_transfer(
                            &mut progression,
                            &mut vitals,
                            &tasks,
                            &pool,
                            player.user.id,
                            player.character.id,
                            new_chest_gold,
                            gold.amount(),
                        );
                        client.send(InventoryOperationResult::Success(
                            InventoryOperationResponseData::WithdrawGold { amount },
                        ));
                    },
                    Err(err) => {
                        client.send(InventoryOperationResult::Failure(err));
                    },
                }
            },
            InventoryOperationRequest::DropGold { amount } => {
                if amount > gold.amount() {
                    client.send(InventoryOperationResult::Failure(
                        InventoryOperationError::NotEnoughGold,
                    ));
                    continue;
                }

                if amount == 0 {
                    continue;
                }

                // The ground entity carries a u32. Never charge for a value
                // that the world would silently truncate.
                let Ok(drop_amount) = u32::try_from(amount) else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                let after = gold.amount() - amount;
                if !progression.ground_gold(
                    &mut vitals, &tasks, &pool, player.user.id, player.character.id, &mut gold, after,
                ) {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }

                item_spawn.write(SpawnDrop::new(loot.gold_item(drop_amount), position.location(), None));

                client.send(InventoryOperationResult::Success(
                    InventoryOperationResponseData::DropGold { amount },
                ));
            },
            InventoryOperationRequest::PickupItem { unique_id } => {
                if let Some(target) = lookup.get_entity_for_id(unique_id) {
                    goal.switch_goal_notified(AgentGoal::picking_up(target));
                }
            },
            InventoryOperationRequest::Move { source, target, amount } => {
                let (Ok(source_slot), Ok(target_slot)) =
                    (inventory.slot_from_raw(source), inventory.slot_from_raw(target))
                else {
                    client.send(InventoryOperationResult::Failure(
                        InventoryOperationError::InvalidTarget,
                    ));
                    continue;
                };

                let model_name = WorldData::characters().find_id(model.ref_id).map_or("", |m| m.common.id.as_str());
                let wearer = super::equipment::Wearer::from_model(level.current_level(), race.inner(), model_name);
                match super::equipment::move_player_item(&mut inventory, wearer, source_slot, target_slot, amount) {
                    Err(err) => client.send(InventoryOperationResult::Failure(err)),
                    Ok(amount_moved) => client.send(InventoryOperationResult::Success(
                        InventoryOperationResponseData::move_item(source, target, amount_moved),
                    )),
                }
            },
            InventoryOperationRequest::BuyItem { npc_unique_id, .. }
            | InventoryOperationRequest::SellItem { npc_unique_id, .. } => {
                let result = merchant::shop_id(&lookup, &npcs, position, npc_unique_id, shop_context)
                    .ok_or(InventoryOperationError::InvalidTarget)
                    .and_then(|shop| merchant::trade(client, &mut inventory, &mut gold, shop, event.input.data));
                match result {
                    Ok(response) => {
                        save_trade(&mut progression, &mut vitals, &tasks, &pool, player, &mut inventory, &gold);
                        client.send(InventoryOperationResult::Success(response));
                    },
                    Err(error) => {
                        client.send(InventoryOperationResult::Failure(error));
                    },
                }
            },
            InventoryOperationRequest::DropItem { slot } => {
                if shop_context.0.is_dead() || player.character.state != silkroad_game_base::SpawningState::Finished {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                match public_drop::validate(&inventory, slot) {
                    Ok((source, item)) => {
                        crate::persistence::flush_inventory(&mut progression, &tasks, &pool, player, &mut inventory);
                        inventory.quest_pending = true;
                        let db = (**pool).clone();
                        let character = player.character.id;
                        let result = progression.enqueue(&tasks, player.user.id, async move {
                            public_drop::commit(&db, character, slot, item).await
                        });
                        drops.push(event.player, character, source, item, *position, result);
                    }
                    Err(error) => { client.send(InventoryOperationResult::Failure(error)); }
                }
            },
        }
    }
}

fn save_storage(
    writes: &mut ProgressionWrites, vitals: &mut VitalWrites, tasks: &TaskCreator, pool: &sqlx::PgPool,
    player: &Player, inventory: &mut PlayerInventory, balance: Option<u64>, ops: Vec<ChestSlotDbOp>,
) {
    let changes = inventory.changes();
    let pool = pool.clone();
    let user_id = player.user.id;
    let character_id = player.character.id;
    let previous = balance.and_then(|_| vitals.take_pending(character_id));
    let _ = writes.enqueue(tasks, user_id, async move {
        if let Some(task) = previous { let _ = task.await; }
        if let Err(error) = save_storage_transfer(&pool, user_id, character_id, &changes, balance, &ops).await {
            tracing::error!(%error, user_id, character_id, "Could not commit personal storage transfer");
        }
    });
}

fn save_trade(
    writes: &mut ProgressionWrites, vitals: &mut VitalWrites, tasks: &TaskCreator, pool: &sqlx::PgPool,
    player: &Player, inventory: &mut PlayerInventory, gold: &GoldPouch,
) {
    let changes = inventory.changes();
    let pool = pool.clone();
    let character_id = player.character.id;
    let balance = gold.amount();
    // Older vital snapshots include gold and must finish before this transaction.
    let previous = vitals.take_pending(character_id);
    let _ = writes.enqueue(tasks, player.user.id, async move {
        if let Some(task) = previous { let _ = task.await; }
        if let Err(error) = crate::comp::inventory::save_inventory(&pool, character_id, &changes, Some(balance)).await {
            tracing::error!(%error, character_id, "Could not commit NPC transaction");
        }
    });
}

fn repair(
    inventory: &mut Inventory, gold: &mut GoldPouch, request: ItemRepairRequest,
) -> Result<(u64, Vec<ItemDurabilityUpdate>), u16> {
    let single = match (request.repair_type, request.slot) {
        (0x81, Some(slot)) => Some(slot),
        (0x82, None) => None,
        _ => return Err(0x03),
    };
    let mut cost = 0u64;
    let mut updates = Vec::new();
    let mut valid = single.is_none();
    for (location, item) in inventory.items() {
        let slot = u8::from(location);
        if !item.repairable() || !single.map_or(slot < 8 || slot >= 17, |wanted| slot == wanted) {
            continue;
        }
        valid = true;
        let price = item.reference.repair_price(item.durability(), item.variance.unwrap_or_default());
        if price > 0 {
            cost = cost.checked_add(price).ok_or(0x180fu16)?;
            updates.push(ItemDurabilityUpdate { slot, durability: item.max_durability() });
        }
    }
    if !valid { return Err(0x03); }
    if cost > gold.amount() { return Err(0x180f); }
    updates.sort_by_key(|update| update.slot);
    for update in &updates {
        let slot = inventory.slot_from_raw(update.slot).expect("validated repair slot");
        inventory.set_durability(slot, update.durability);
    }
    if cost != 0 { gold.spend(cost); }
    Ok((cost, updates))
}

pub(crate) fn handle_buyback_input(
    mut query: Query<(&Client, &Player, &mut PlayerInventory, &mut GoldPouch, &Position, ShopContext<'_>)>,
    mut reader: MessageReader<PlayerInputEvent<BuybackRequest>>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut progression: ResMut<ProgressionWrites>,
    mut vitals: ResMut<VitalWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for event in reader.read() {
        let Ok((client, player, mut inventory, mut gold, position, context)) = query.get_mut(event.player) else {
            continue;
        };
        let result = if inventory.busy() {
            Err(InventoryOperationError::Busy)
        } else {
            merchant::shop_id(&lookup, &npcs, position, event.input.npc_unique_id, context)
                .ok_or(InventoryOperationError::InvalidTarget)
                .and_then(|_| merchant::buyback(&mut inventory, &mut gold, event.input.index))
        };
        match result {
            Ok(response) => {
                save_trade(&mut progression, &mut vitals, &tasks, &pool, player, &mut inventory, &gold);
                tracing::info!(character = player.character.id, ?response, balance = gold.amount(), "NPC buyback");
                client.send(InventoryOperationResult::Success(response));
                client.send(BuybackResponse::Success);
            }
            Err(error) => {
                let error_code = match error {
                    InventoryOperationError::InventoryFull => 0x1807,
                    InventoryOperationError::NotEnoughGold => 0x180f,
                    _ => 0x18d3,
                };
                client.send(BuybackResponse::Failure { error_code });
            }
        }
    }
}

pub(crate) fn handle_repair_input(
    mut query: Query<(&Client, &Player, &mut PlayerInventory, &mut GoldPouch, &Position, ShopContext<'_>)>,
    mut reader: MessageReader<PlayerInputEvent<ItemRepairRequest>>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut progression: ResMut<ProgressionWrites>,
    mut vitals: ResMut<VitalWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for event in reader.read() {
        let Ok((client, player, mut inventory, mut gold, position, context)) = query.get_mut(event.player) else {
            continue;
        };
        let eligible = merchant::shop_id(&lookup, &npcs, position, event.input.npc_unique_id, context)
            .and_then(|id| WorldData::characters().find_id(id))
            .is_some_and(|npc| merchant::can_repair(&npc.common.id));
        let result = if !eligible || inventory.busy() {
            Err(0x03)
        } else {
            repair(&mut inventory, &mut gold, event.input)
        };
        match result {
            Ok((cost, updates)) => {
                if !updates.is_empty() {
                    save_trade(&mut progression, &mut vitals, &tasks, &pool, player, &mut inventory, &gold);
                }
                tracing::info!(character = player.character.id, ?event.input, cost, balance = gold.amount(), ?updates, "NPC repair");
                for packet in updates { client.send(packet); }
                client.send(ItemRepairResponse::Success);
            }
            Err(error_code) => {
                tracing::info!(?event.input, error_code, "NPC repair rejected");
                client.send(ItemRepairResponse::Failure { error_code });
            }
        }
    }
}

enum ItemUseEffect {
    Recovery(ObjectConsumableRecovery),
    Repair,
    Speed { skill_id: u32, duration_ms: u32, bonus_percent: u32 },
    Return(Position),
    ReverseReturn(Position),
    SkillPoints,
    MacroTicket,
    FlowerSummon {
        flower_index: u8,
        duration_ms: u32,
        structure_ref_id: u32,
        skill_id: u32,
    },
}

fn take_usable_item(
    inventory: &mut Inventory,
    raw_slot: u8,
    level: u8,
    return_destination: Option<Position>,
    reverse_destination: Option<Position>,
) -> Result<(Item, ItemUseEffect, u16), u16> {
    let slot = inventory.slot_from_raw(raw_slot).map_err(|_| INVALID_ITEM)?;
    if !matches!(slot, MainInventorySlot::Bag(_)) {
        return Err(INVALID_ITEM);
    }
    let item = inventory.get_item_at(slot).ok_or(INVALID_ITEM)?;
    if item
        .reference
        .required_level
        .is_some_and(|required| required.get() > level)
    {
        return Err(0x1810);
    }

    let effect = match ObjectType::from_type_id(&item.reference.common.type_id) {
        Some(ObjectType::Item(ObjectItem::Consumable(kind))) => match kind {
            ObjectConsumable::Recovery(
                recovery @ (ObjectConsumableRecovery::HP
                | ObjectConsumableRecovery::MP
                | ObjectConsumableRecovery::Vigor),
            ) => ItemUseEffect::Recovery(recovery),
            ObjectConsumable::Recovery(ObjectConsumableRecovery::Repair)
            | ObjectConsumable::ItemMall(ObjectConsumableItemMall::Repair) => ItemUseEffect::Repair,
            ObjectConsumable::ItemMall(_) if item.reference.code().contains("AUTO_POTION_TICKET") => {
                ItemUseEffect::MacroTicket
            },
            ObjectConsumable::ItemMall(ObjectConsumableItemMall::Buff) => {
                let skill_code = item.reference.linked_skill.as_deref().ok_or(INVALID_ITEM)?;
                let skill = WorldData::skills().find_code(skill_code).ok_or(INVALID_ITEM)?;
                let [SkillParam::ItemBuff, SkillParam::Duration(duration_ms), SkillParam::IncreaseSpeed(bonus_percent)] =
                    skill.params.as_slice()
                else {
                    return Err(INVALID_ITEM);
                };
                if *duration_ms == 0 || *bonus_percent == 0 {
                    return Err(INVALID_ITEM);
                }
                ItemUseEffect::Speed {
                    skill_id: skill.ref_id,
                    duration_ms: *duration_ms,
                    bonus_percent: *bonus_percent,
                }
            },
            ObjectConsumable::Scroll(ObjectConsumableScroll::Return) => {
                ItemUseEffect::Return(return_destination.ok_or(INVALID_ITEM)?)
            },
            ObjectConsumable::Scroll(ObjectConsumableScroll::Reverse) => {
                ItemUseEffect::ReverseReturn(reverse_destination.ok_or(INVALID_ITEM)?)
            },
            ObjectConsumable::Scroll(ObjectConsumableScroll::SkillPoint) => ItemUseEffect::SkillPoints,
            ObjectConsumable::Scroll(ObjectConsumableScroll::FlowerSummon)
            | ObjectConsumable::Scroll(_)
                if item.reference.code().contains("SUMMON_FLOWER") =>
            {
                let code = item.reference.code();
                let flower_index = if code.ends_with("_01") {
                    1
                } else if code.ends_with("_02") {
                    2
                } else if code.ends_with("_03") {
                    3
                } else if code.ends_with("_04") {
                    4
                } else if code.ends_with("_05") {
                    5
                } else {
                    1
                };
                let structure_code = format!("STRUCTURE_SUMMON_FLOWER_{:02}", flower_index);
                let structure_ref_id = WorldData::characters()
                    .find_code(&structure_code)
                    .map(|c| c.ref_id())
                    .unwrap_or(41220 + (flower_index as u32 - 1));
                let skill_code = format!("SKILL_SUMMON_FLOWER_{:02}", flower_index);
                let skill_id = WorldData::skills()
                    .find_code(&skill_code)
                    .map(|s| s.ref_id)
                    .unwrap_or(37193 + (flower_index as u32 - 1));
                let duration_ms = item
                    .reference
                    .params
                    .get(3)
                    .copied()
                    .filter(|d| *d > 0)
                    .unwrap_or(600_000) as u32;
                ItemUseEffect::FlowerSummon {
                    flower_index,
                    duration_ms,
                    structure_ref_id,
                    skill_id,
                }
            },
            _ => return Err(INVALID_ITEM),
        },
        _ => return Err(INVALID_ITEM),
    };

    let taken = inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    let remaining = inventory.get_item_at(slot).map_or(0, Item::stack_size);
    Ok((taken, effect, remaining))
}

pub(crate) fn handle_item_use_input(
    #[cfg(feature = "riding-horses")] mut rides: ResMut<super::mounts::Rides>,
    mut cmd: Commands,
    mut id_pool: ResMut<EntityIdPool>,
    navmesh: Res<Navmesh>,
    parties: Res<super::party::Parties>,
    settings: Res<crate::config::GameConfig>,
    collector: Res<SynchronizationCollector>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut query: Query<
        (
            &Client,
            &GameEntity,
            &Leveled,
            &mut Player,
            (Has<ReturnPointSave>,Has<PendingReturnScroll>),
            &mut PlayerInventory,
            (&mut Health, &mut Mana, &ActiveStatusEffects),
            &Agent,
            &mut Buffed,
            &mut Position,
            &mut Visibility,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &mut SP,
        ),
        Without<Recovery>,
    >,
    mut reader: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    time: Res<Time>,
    real_time: Res<Time<Real>>,
    tokens: Res<ActionIdCounter>,
) {
    for event in reader.read() {
        use silkroad_protocol::inventory::ReverseTarget;
        let extra = &event.input.extra;
        let reverse = ReverseTarget::parse(extra, event.input.slot);
        let reverse_party_pos = if let Some(ReverseTarget::Party(uid)) = reverse {
            parties.members(event.player).into_iter().flatten()
                .filter(|&&member| member != event.player)
                .filter_map(|&member| query.get(member).ok())
                .find(|row| row.1.unique_id == uid && !row.6.0.is_dead()
                    && row.3.character.state == silkroad_game_base::SpawningState::Finished)
                .map(|row| *row.9)
        } else { None };

        let Ok((
            client,
            game_entity,
            level,
            mut player,
            (pending_return_point,channeling),
            mut inventory,
            (mut health, mut mana, status),
            agent,
            mut buffs,
            position,
            mut visibility,
            mut goals,
            mut state_queue,
            mut sp,
        )) = query.get_mut(event.player)
        else {
            continue;
        };

        if inventory.busy() {
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            continue;
        }
        let raw_slot = event.input.slot & 0x7F;
        let destination = if pending_return_point {
            None
        } else {
            player_return_point(player.character.race, player.return_teleport_id, &navmesh)
        };
        let Some(reference)=inventory.slot_from_raw(raw_slot).ok().and_then(|slot|inventory.get_item_at(slot)).map(|it|it.reference) else{
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });continue
        };
        let reverse_destination = if matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Reverse))))) {
            if pending_return_point || channeling || status.is_action_blocked() || raw_slot < 17
                || health.is_dead() || player.character.state != silkroad_game_base::SpawningState::Finished
                || event.input.slot != raw_slot || event.input.type_id != reference.common.type_id.to_packed_le_bytes()
                || position.position().region().is_dungeon()
            {
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
                continue;
            }
            let target = match reverse {
                Some(ReverseTarget::Location(id)) => optional_teleport_to_id(id, level.current_level(), &navmesh),
                Some(ReverseTarget::Party(_)) => reverse_party_pos,
                Some(other) => player.reverse.destination(other),
                None => None,
            };
            target.filter(|pos| super::reverse::allowed(pos, &navmesh)
                && !settings.disabled_regions.contains(&pos.position().region().id()))
        } else { None };
        let (family,ms,channel)=silkroad_data::itemdata::reuse(reference.common.type_id.to_packed_le_bytes(),reference.params,matches!(player.character.race,silkroad_game_base::Race::European));
        #[cfg(feature = "riding-horses")]
        if matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Transport))))) {
            tracing::info!(item = reference.common.ref_id, level = level.current_level(),
                slot = event.input.slot, kind = ?event.input.type_id, expected = ?reference.common.type_id.to_packed_le_bytes(),
                channeling, pending_return_point, goal = goals.has_goal(), blocked = status.is_action_blocked(),
                "704C transport scroll");
        }
        if health.is_dead() || (channeling && channel>0) || player.timers.items.get(&family).is_some_and(|end|*end>time.elapsed()){
            client.send(ItemUseResponse::Failure{error_code:INVALID_ITEM});continue
        }
        #[cfg(feature = "riding-horses")]
        if matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Transport))))) {
            let type_id = reference.common.type_id.to_packed_le_bytes();
            let result = if channeling || pending_return_point || goals.has_goal() || status.is_action_blocked()
                || type_id != event.input.type_id || raw_slot != event.input.slot {
                Err(INVALID_ITEM)
            } else {
                inventory.slot_from_raw(raw_slot).map_err(|_| INVALID_ITEM).and_then(|slot|
                    rides.summon(event.player, *game_entity, &mut inventory, slot, level.current_level(),
                        WorldData::characters(), &mut id_pool))
            };
            match result {
                Ok(remaining_amount) => {
                    player.timers.items.insert(family, time.elapsed() + Duration::from_millis(ms.into()));
                    client.send(ItemUseResponse::Success { slot: raw_slot, remaining_amount, type_id });
                }
                Err(error_code) => {
                    tracing::warn!(item = reference.common.ref_id, error_code, "B04C transport refused");
                    client.send(ItemUseResponse::Failure { error_code });
                }
            }
            continue;
        }
        let (item, effect, remaining_amount) = match take_usable_item(
            &mut inventory,
            raw_slot,
            level.current_level(),
            destination,
            reverse_destination,
        ) {
            Ok(usable_item) => usable_item,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        player.timers.items.insert(family,time.elapsed()+Duration::from_millis(ms.into()));
        let type_id = item.reference.common.type_id;
        client.send(ItemUseResponse::Success {
            slot: raw_slot,
            remaining_amount,
            type_id: type_id.to_packed_le_bytes(),
        });

        let params = item.reference.params;
        let code = item.reference.code();
        match effect {
            ItemUseEffect::Recovery(recovery) => {
                let mut hp_gain = params[0].max(0) as u32;
                if params[1] > 0 {
                    hp_gain = hp_gain.saturating_add(
                        (health.max_health as u64 * params[1] as u64 / 100) as u32,
                    );
                }
                let mut mp_gain = params[2].max(0) as u32;
                if params[3] > 0 {
                    mp_gain = mp_gain.saturating_add(
                        (mana.max_mana as u64 * params[3] as u64 / 100) as u32,
                    );
                }
                if hp_gain == 0 && matches!(recovery, ObjectConsumableRecovery::HP | ObjectConsumableRecovery::Vigor) {
                    hp_gain = (health.max_health / 4).max(1);
                }
                if mp_gain == 0 && matches!(recovery, ObjectConsumableRecovery::MP | ObjectConsumableRecovery::Vigor) {
                    mp_gain = (mana.max_mana / 4).max(1);
                }
                let mut hp_zombie_hit = false;
                if hp_gain > 0 {
                    // Mirrors SR_GameServer.exe 0x0055C436 / 0x0056767A:
                    // Zombie BadStatus inverts HP potion healing into direct HP damage.
                    let hp_delta = status.bad_status.resolve_hp_potion_delta(hp_gain);
                    if hp_delta >= 0 {
                        health.regenerate(hp_delta as u32);
                    } else {
                        health.reduce(hp_delta.unsigned_abs());
                        hp_zombie_hit = true;
                    }
                }
                if mp_gain > 0 {
                    mana.regenerate(mp_gain);
                }
                // Mirrors SR_GameServer.exe 0x0055C43D: always emit 0x3057 with reason 0x0020 (Potion)
                // so red/blue/purple potion sparkle VFX & sound trigger even if HP/MP was already full.
                let updates = match recovery {
                    ObjectConsumableRecovery::HP => EntityBarUpdates::HP {
                        amount: health.current_health,
                    },
                    ObjectConsumableRecovery::MP => EntityBarUpdates::MP {
                        amount: mana.current_mana,
                    },
                    ObjectConsumableRecovery::Vigor => EntityBarUpdates::Both {
                        hp: health.current_health,
                        mp: mana.current_mana,
                    },
                    _ => EntityBarUpdates::Both {
                        hp: health.current_health,
                        mp: mana.current_mana,
                    },
                };
                let source = if hp_zombie_hit {
                    EntityBarUpdateSource::Damage
                } else {
                    EntityBarUpdateSource::Potion
                };
                health.change = None;
                mana.change = None;
                collector.send_update(Update::update_all(
                    event.player,
                    EntityBarsUpdate {
                        unique_id: game_entity.unique_id,
                        source,
                        updates,
                    },
                ));
            },
            ItemUseEffect::Repair => repair_all_equipped_items(client, &mut inventory),
            ItemUseEffect::Speed { skill_id, duration_ms, bonus_percent } => {
                let base_run_speed = if let Some(previous) = buffs.speed_drug.take() {
                    collector.send_update(Update::update_all(
                        event.player,
                        SingleBuffRemoved { count: 1, token: previous.token },
                    ));
                    previous.base_run_speed
                } else {
                    agent.base_run_speed
                };
                let token = match tokens.next() {
                    0 => tokens.next(),
                    token => token,
                };
                let expires_at_unix_ms = current_unix_ms().saturating_add(i64::from(duration_ms));
                buffs.speed_drug = Some(SpeedDrugBuff {
                    skill_id,
                    token,
                    bonus_percent,
                    duration_ms,
                    expires_at: time.elapsed() + Duration::from_millis(u64::from(duration_ms)),
                    expires_at_unix_ms,
                    base_run_speed,
                });
                persist_speed_drug(&tasks, &pool, player.character.id, skill_id, bonus_percent, duration_ms, expires_at_unix_ms);
                collector.send_update(Update::update_all(
                    event.player,
                    TimedItemBuffAdded {
                        entity: game_entity.unique_id,
                        skill_id,
                        token,
                        timer_mode: 0,
                        remaining_ms: duration_ms,
                    },
                ));
            },
            ItemUseEffect::Return(target) => {
                let cast_ms = params[0].max(0) as u64;
                if cast_ms > 0 {
                    // Start official Silkroad return scroll cast bar + magic circle aura (0x30BF Scroll=1).
                    goals.reset();
                    state_queue.clear();
                    collector.send_update(Update::update_all(
                        event.player,
                        EntityUpdateState {
                            unique_id: game_entity.unique_id,
                            update: UpdatedState::Scroll(1),
                        },
                    ));
                    cmd.entity(event.player).try_insert(PendingReturnScroll {
                        destination: target,
                        expires_at: time.elapsed() + Duration::from_millis(cast_ms),
                        record_recall: true,
                        start_hp: health.current_health,
                    });
                } else {
                    player.reverse.recall(*position);
                    start_scroll_teleport(
                        event.player,
                        client,
                        &mut player,
                        &mut visibility,
                        &mut goals,
                        &mut state_queue,
                        target,
                        settings.client_timeout.into(),
                        real_time.elapsed(),
                        &mut cmd,
                    );
                }
            },
            ItemUseEffect::ReverseReturn(target) => {
                let cast_ms = params[0].max(0) as u64;
                tracing::info!(
                    player = ?event.player,
                    target = ?reverse,
                    cast_ms,
                    dest_region = target.position().region().id(),
                    "Reverse return scroll requested"
                );
                if cast_ms > 0 {
                    goals.reset();
                    state_queue.clear();
                    collector.send_update(Update::update_all(
                        event.player,
                        EntityUpdateState {
                            unique_id: game_entity.unique_id,
                            update: UpdatedState::Scroll(1),
                        },
                    ));
                    cmd.entity(event.player).try_insert(PendingReturnScroll {
                        destination: target,
                        expires_at: time.elapsed() + Duration::from_millis(cast_ms),
                        record_recall: false,
                        start_hp: health.current_health,
                    });
                } else {
                    start_scroll_teleport(
                        event.player,
                        client,
                        &mut player,
                        &mut visibility,
                        &mut goals,
                        &mut state_queue,
                        target,
                        settings.client_timeout.into(),
                        real_time.elapsed(),
                        &mut cmd,
                    );
                }
            },
            ItemUseEffect::SkillPoints => sp.gain(params[0].max(500) as u32),
            ItemUseEffect::MacroTicket => {
                client.send(MacroStatus::Update(MACRO_POTION | MACRO_SKILL | MACRO_HUNT));
            },
            ItemUseEffect::FlowerSummon {
                flower_index: _,
                duration_ms,
                structure_ref_id,
                skill_id,
            } => {
                if let Some(flower_unique_id) = id_pool.request_id() {
                    let spawn_pos = *position;
                    let height = navmesh
                        .height_for(spawn_pos.location())
                        .unwrap_or(spawn_pos.position().0.y);
                    let flower_pos = spawn_pos.location().with_y(height);

                    let flower_character = WorldData::characters().find_id(structure_ref_id);
                    let hp = flower_character.map_or(10000, |c| c.hp);

                    cmd.spawn((
                        MonsterBundle {
                            monster: Monster {
                                target: None,
                                rarity: EntityRarityType::Normal.into(),
                            },
                            health: Health::new(hp),
                            position: Position::new(flower_pos, spawn_pos.rotation()),
                            entity: GameEntity {
                                unique_id: flower_unique_id,
                                ref_id: structure_ref_id,
                            },
                            visibility: Visibility::with_radius(500.0),
                            spawner: SpawnedBy::None,
                            navigation: flower_character
                                .map_or_else(Agent::default, Agent::from_character_data),
                            state_queue: AgentStateQueue::default(),
                            movement_state: MovementState::default_monster(),
                            damage_receiver: DamageReceiver::default(),
                            status: ActiveStatusEffects::default(),
                        },
                        Despawn::despawn_after_seconds(u64::from(duration_ms) / 1000),
                    ));

                    let token = match tokens.next() {
                        0 => tokens.next(),
                        token => token,
                    };
                    if let Some(prev) = buffs.flower_buff.take() {
                        client.send(SingleBuffRemoved {
                            count: 1,
                            token: prev.token,
                        });
                    }
                    buffs.flower_buff = Some(FlowerBuff {
                        token,
                        skill_id,
                        expires_at: time.elapsed() + Duration::from_millis(u64::from(duration_ms)),
                    });
                    client.send(TimedItemBuffAdded {
                        entity: game_entity.unique_id,
                        skill_id,
                        token,
                        timer_mode: 0,
                        remaining_ms: duration_ms,
                    });
                }
            },
        }

        tracing::info!(
            player = ?event.player,
            slot = raw_slot,
            item = code,
            remaining_amount,
            "Player used consumable item"
        );
    }
}

pub(crate) fn persist_speed_drug(
    tasks: &TaskCreator,
    pool: &DbPool,
    character_id: u32,
    skill_id: u32,
    bonus_percent: u32,
    duration_ms: u32,
    expires_at_unix_ms: i64,
) {
    let db = (**pool).clone();
    let _ = tasks.create_task(async move {
        let _ = sqlx::query(
            "INSERT INTO public.character_active_buffs \
             (character_id, skill_id, bonus_percent, duration_ms, expires_at_ms) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (character_id) DO UPDATE SET \
             skill_id = EXCLUDED.skill_id, bonus_percent = EXCLUDED.bonus_percent, \
             duration_ms = EXCLUDED.duration_ms, expires_at_ms = EXCLUDED.expires_at_ms",
        )
        .bind(character_id as i32)
        .bind(skill_id as i32)
        .bind(bonus_percent as i32)
        .bind(duration_ms as i32)
        .bind(expires_at_unix_ms)
        .execute(&db)
        .await;
    });
}

pub(crate) fn clear_persisted_speed_drug(tasks: &TaskCreator, pool: &DbPool, character_id: u32) {
    let db = (**pool).clone();
    let _ = tasks.create_task(async move {
        let _ = sqlx::query("DELETE FROM public.character_active_buffs WHERE character_id = $1")
            .bind(character_id as i32)
            .execute(&db)
            .await;
    });
}

pub(crate) fn tick_pending_return_scrolls(
    mut cmd: Commands,
    settings: Res<crate::config::GameConfig>,
    collector: Res<SynchronizationCollector>,
    time: Res<Time>,
    real_time: Res<Time<Real>>,
    mut query: Query<
        (
            Entity,
            &Client,
            &GameEntity,
            &mut Player,
            &Position,
            &Health,
            &mut Visibility,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &PendingReturnScroll,
            Has<Moving>,
            Has<PerformingSkill>,
            Has<Dead>,
        ),
        Without<Recovery>,
    >,
) {
    let now = time.elapsed();
    for (
        entity,
        client,
        game_entity,
        mut player,
        position,
        health,
        mut visibility,
        mut goals,
        mut state_queue,
        scroll,
        is_moving,
        is_casting,
        is_dead,
    ) in &mut query
    {
        let interrupted = is_moving || is_casting || is_dead || health.current_health < scroll.start_hp;
        if interrupted {
            collector.send_update(Update::update_all(
                entity,
                EntityUpdateState {
                    unique_id: game_entity.unique_id,
                    update: UpdatedState::Scroll(0),
                },
            ));
            cmd.entity(entity).try_remove::<PendingReturnScroll>();
            continue;
        }
        if now >= scroll.expires_at {
            collector.send_update(Update::update_all(
                entity,
                EntityUpdateState {
                    unique_id: game_entity.unique_id,
                    update: UpdatedState::Scroll(0),
                },
            ));
            if scroll.record_recall {
                player.reverse.recall(*position);
            }
            let destination = scroll.destination;
            cmd.entity(entity).try_remove::<PendingReturnScroll>();
            start_scroll_teleport(
                entity,
                client,
                &mut player,
                &mut visibility,
                &mut goals,
                &mut state_queue,
                destination,
                settings.client_timeout.into(),
                real_time.elapsed(),
                &mut cmd,
            );
        }
    }
}

pub(crate) fn expire_speed_drugs(
    mut players: Query<(Entity, &Player, &mut Buffed)>,
    collector: Res<SynchronizationCollector>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time>,
) {
    for (entity, player, mut buffs) in &mut players {
        if let Some(buff) = buffs.take_expired_speed_drug(time.elapsed()) {
            collector.send_update(Update::update_all(
                entity,
                SingleBuffRemoved { count: 1, token: buff.token },
            ));
            clear_persisted_speed_drug(&tasks, &pool, player.character.id);
        }
    }
}

pub(crate) fn expire_flower_buffs(
    mut players: Query<(&Client, &mut Buffed)>,
    time: Res<Time>,
) {
    for (client, mut buffs) in &mut players {
        if let Some(buff) = buffs.take_expired_flower_buff(time.elapsed()) {
            client.send(SingleBuffRemoved { count: 1, token: buff.token });
        }
    }
}

fn repair_all_equipped_items(client: &Client, inventory: &mut PlayerInventory) {
    let targets: Vec<_> = inventory.equipment_items()
        .filter(|(slot, item)| u8::from(*slot) < 8 && item.repairable())
        .map(|(slot, item)| (slot, item.max_durability()))
        .collect();
    for (slot, durability) in targets {
        if inventory.set_durability(slot.into(), durability) {
            client.send(ItemDurabilityUpdate { slot: slot.into(), durability });
        }
    }
}

#[cfg(test)]
mod item_use_tests {
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
    use silkroad_game_base::{BagSlot, ChangeTracked};
    use std::time::Duration;

    fn inventory_with(kind: ObjectConsumable) -> (Inventory, MainInventorySlot) {
        let reference = Box::leak(Box::new(RefItemData {
            common: RefCommon {
                service: true,
                ref_id: 1,
                id: "ITEM_TEST".into(),
                type_id: ObjectType::Item(ObjectItem::Consumable(kind)).type_id(),
                country: RefOrigin::General,
                despawn_time: Duration::ZERO,
            },
            price: 0,
            npc_sell_price: None,
            repair_cost: 0,
            broken_repair_cost: 0,
            rarity: RefItemRarity::General,
            can_drop: true,
            public_drop: true,
            standard_exchange_flags: false,
            max_stack_size: 20,
            durability_range: [0; 2],
            range: None,
            required_level: None,
            biological_type: RefBiologicalType::Both,
            params: [25, 0, 0, 0],
            linked_skill: None,
            combat: Default::default(),
        }));
        let mut inventory = Inventory::new(49);
        let slot = MainInventorySlot::Bag(BagSlot::new(0).unwrap());
        inventory
            .set_item(
                slot,
                Item {
                    reference,
                    variance: None,
                    type_data: ItemTypeData::Consumable { amount: 2 },
                },
            )
            .unwrap();
        inventory.changes();
        (inventory, slot)
    }

    #[tokio::test]
    #[ignore = "requires local Postgres, uses temporary tables only"]
    async fn public_drop_database() -> Result<(), sqlx::Error> {
        use crate::comp::inventory::save_inventory;
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap()).await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING INDEXES);
             ALTER TABLE pg_temp.character_items ALTER COLUMN id ADD GENERATED BY DEFAULT AS IDENTITY;
             SET search_path TO pg_temp;"
        ).execute(&pool).await?;
        let (inv, slot) = inventory_with(ObjectConsumable::Scroll(ObjectConsumableScroll::GlobalChat));
        let raw = u8::from(slot);
        let (_, item) = public_drop::validate(&inv, raw).unwrap();
        let mut bag = Inventory::new(49);
        bag.add_pickup(item).unwrap().for_each(drop);
        save_inventory(&pool, 1, &bag.changes(), None).await?;
        let stale = Item { type_data: ItemTypeData::Consumable { amount: 1 }, ..item };
        assert!(!public_drop::commit(&pool, 1, raw, stale).await);
        assert!(public_drop::commit(&pool, 1, raw, item).await);
        assert!(!public_drop::commit(&pool, 1, raw, item).await);
        let mut recipient = Inventory::new(49);
        recipient.add_pickup(item).unwrap().for_each(drop);
        save_inventory(&pool, 2, &recipient.changes(), None).await?;
        let rows: Vec<(i32, i16)> = sqlx::query_as("SELECT character_id, amount FROM pg_temp.character_items")
            .fetch_all(&pool).await?;
        assert_eq!(rows, [(2, 2)]);
        Ok(())
    }

    #[test]
    fn public_drop_transfers_full_stack_once_and_preserves_equipment() {
        let (mut from, slot) = inventory_with(ObjectConsumable::Scroll(ObjectConsumableScroll::GlobalChat));
        let mut to = Inventory::new(49);
        let raw = u8::from(slot);
        let (_, stack) = public_drop::validate(&from, raw).unwrap();
        assert_eq!(stack.stack_size(), 2);
        assert!(from.changes().is_empty());
        from.remove_from_slot(slot);
        assert!(public_drop::validate(&from, raw).is_err());
        assert_eq!(to.add_pickup(stack).unwrap().next().unwrap().1.stack_size(), 2);
        let gear = Item {
            reference: stack.reference,
            variance: Some(45),
            type_data: ItemTypeData::Equipment { upgrade_level: 7, durability: Some(18) },
        };
        from.set_item(slot, gear).unwrap();
        let (_, received) = public_drop::validate(&from, raw).unwrap();
        let (_, saved) = to.add_pickup(received).unwrap().next().unwrap();
        assert_eq!(saved.variance, Some(45));
        assert_eq!(saved.type_data.upgrade_level(), Some(7));
        assert_eq!(saved.type_data.durability(), Some(18));
    }

    #[test]
    fn public_drop_rejects_equipped_missing_quest_and_restricted_items() {
        let (mut from, slot) = inventory_with(ObjectConsumable::Quest(
            silkroad_definitions::type_id::ObjectConsumableQuest::General,
        ));
        let raw = u8::from(slot);
        assert!(matches!(public_drop::validate(&from, raw), Err(InventoryOperationError::Indisposable)));
        let mut item = *from.get_item_at(slot).unwrap();
        let mut reference = item.reference.clone();
        reference.public_drop = false;
        reference.common.type_id = ObjectType::Item(ObjectItem::Consumable(
            ObjectConsumable::Scroll(ObjectConsumableScroll::GlobalChat),
        )).type_id();
        item.reference = Box::leak(Box::new(reference));
        from.set_item(slot, item).unwrap();
        for index in [0, 6, raw, raw + 1, 255] {
            assert!(public_drop::validate(&from, index).is_err());
        }
        assert_eq!(from.get_item_at(slot).unwrap().stack_size(), 2);
    }

    #[test]
    fn unsupported_item_use_keeps_stack_and_queues_no_persistence_change() {
        let (mut inventory, slot) =
            inventory_with(ObjectConsumable::Scroll(ObjectConsumableScroll::GlobalChat));

        assert!(matches!(
            take_usable_item(&mut inventory, slot.into(), 1, None, None),
            Err(0x1803)
        ));
        assert_eq!(inventory.get_item_at(slot).unwrap().stack_size(), 2);
        assert!(inventory.changes().is_empty());
    }

    #[test]
    fn supported_hp_potion_use_takes_one_and_queues_persistence_change() {
        let (mut inventory, slot) =
            inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::HP));

        let (taken, effect, remaining) =
            take_usable_item(&mut inventory, slot.into(), 1, None, None).unwrap();

        assert!(matches!(effect, ItemUseEffect::Recovery(ObjectConsumableRecovery::HP)));
        assert_eq!(taken.stack_size(), 1);
        assert_eq!(remaining, 1);
        assert_eq!(inventory.get_item_at(slot).unwrap().stack_size(), 1);
        assert_eq!(inventory.changes().len(), 1);
    }

    #[test]
    fn speed_drug_expires_at_its_deadline_once() {
        let expires_at = Duration::from_secs(30 * 60);
        let mut buffs = Buffed {
            speed_drug: Some(SpeedDrugBuff {
                skill_id: 3975,
                token: 123,
                bonus_percent: 50,
                duration_ms: 30 * 60 * 1000,
                expires_at,
                expires_at_unix_ms: 0,
                base_run_speed: 50.0,
            }),
            ..Default::default()
        };

        assert!(buffs.take_expired_speed_drug(expires_at - Duration::from_millis(1)).is_none());
        let expired = buffs.take_expired_speed_drug(expires_at).unwrap();
        assert_eq!(expired.token, 123);
        assert_eq!(expired.base_run_speed, 50.0);
        assert!(buffs.take_expired_speed_drug(expires_at).is_none());
    }
}
