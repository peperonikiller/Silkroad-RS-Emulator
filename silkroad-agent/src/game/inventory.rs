use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::exp::{Leveled, SP};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::monster::{Monster, MonsterBundle, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::player::{Buffed, CharacterRace, FlowerBuff, PendingReturnScroll, Player, ReturnKind, SpeedDrugBuff};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{Despawn, GameEntity, Health, Mana};
use crate::ext::{ActionIdCounter, DbPool, EntityIdPool, Navmesh};
use crate::agent::state::{Dead, Moving, PerformingSkill};
use crate::sync::{SynchronizationCollector, Update};
use crate::game::chest::AccountChest;
use crate::game::cures::Cure;
use crate::game::guild_storage::{is_guild_operation, GuildStorage};
use crate::game::alchemy::stones::{bonuses, honor_weapon, spend_honor_repair};
use crate::game::drop::SpawnDrop;
use crate::game::loot::LootResource;
use crate::game::recovery::{
    optional_teleport_to_id, player_return_point, start_scroll_teleport, Recovery, ReturnPointSave,
};
use crate::input::PlayerInputEvent;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::{HeldForReload, ProgressionWrites, VitalWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use silkroad_data::DataEntry;
use silkroad_data::skilldata::SkillParam;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::type_id::{
    ObjectConsumable, ObjectConsumableItemMall, ObjectConsumableRecovery, ObjectConsumableScroll, ObjectItem,
    ObjectSummon, ObjectType,
};
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::announcements::MedicineSeen;
use silkroad_protocol::character::{MacroStatus, MACRO_HUNT, MACRO_POTION, MACRO_SKILL};
use silkroad_protocol::inventory::{
    BuybackRequest, BuybackResponse, InventoryOperation, InventoryOperationError, InventoryOperationRequest, InventoryOperationResponseData,
    InventoryOperationResult, ItemDurabilityUpdate, ItemRepairRequest, ItemRepairResponse, ItemUseRequest,
    ItemUseResponse, NOTHING_TO_REPAIR, REPAIR_HAMMER_TYPE,
};
use silkroad_protocol::world::{
    EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate, EntityUpdateState, SingleBuffRemoved,
    TimedItemBuffAdded, UpdatedState, NPC_MENU_BIT_STORAGE,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[path = "merchant.rs"]
pub(in crate::game) mod merchant;
pub(crate) use merchant::can_repair as is_repair_vendor;

#[path = "checkout.rs"]
pub(crate) mod checkout;

#[path = "public_drop.rs"]
mod public_drop;
pub(crate) use public_drop::check as check_public_drop;

#[path = "gold_drop.rs"]
mod gold_drop;

#[path = "stack_split.rs"]
mod stack_split;

use super::stealth::SightEffect;
use super::target::{OpenShop, Target};
use silkroad_game_base::ChangeTracked;
type ShopContext<'a> = (&'a Health, Option<&'a Target>, Option<&'a OpenShop>);

pub(super) const INVALID_ITEM: u16 = 0x1803;
/// "The item cannot be used at the moment." (00CDE38C)
const NOT_NOW: u16 = 0x187A;
/// "Unable to summon during fortress war." (UIIT_MSG_FORT_SCROLL_FAIL, 00CDF51E)
const NOT_IN_A_WAR: u16 = 0x18EE;
const LEVEL_TOO_LOW: u16 = 0x1810;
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
        Option<&MasteryKnowledge>,
        Option<&GuildStorage>,
        Option<&super::companions::PetKeeper>,
    )>,
    companions: Option<Res<super::companions::Companions>>,
    mut item_spawn: MessageWriter<SpawnDrop>,
    mut drops: Local<public_drop::Pending>,
    mut gold_drops: Local<gold_drop::Pending>,
    mut splits: Local<Vec<stack_split::Pending>>,
    (mut reader, visits): (
        MessageReader<PlayerInputEvent<InventoryOperation>>,
        Query<(Entity, &super::macro_settings::hunt::supply::Visit, Option<&super::macro_settings::hunt::Run>)>,
    ),
    loot: Res<LootResource>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut store: checkout::Store,
    mut commands: Commands,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut wardrobe: super::jobs::Wardrobe,
    treasury: crate::chat::guild_extras::Treasury,
    academies: Option<Res<super::academy::Academies>>,
) {
    // The bag and wallet stay locked until the player is gone, so the final save
    // cannot overwrite what the database really has.
    let mut reload = |player: Entity, character_id: u32| {
        tracing::warn!(character_id, "Inventory write was not acknowledged. Reload required.");
        disconnect.write(ClientDisconnectedEvent(player));
    };
    splits.retain_mut(|split| {
        let Some(outcome) = split.poll() else { return true };
        if let Ok((client, player, _, _, _, mut inventory, ..)) = query.get_mut(split.player) {
            if player.character.id == split.character {
                match split.settle(&mut inventory, outcome) {
                    Some(reply) => client.send(reply),
                    None => reload(split.player, split.character),
                }
            }
        }
        false
    });
    gold_drops.finish(|position, amount| {
        let mut spawn = SpawnDrop::new(loot.gold_item(amount), &position, None);
        spawn.fallback_y = position.as_protocol().pos_y;
        item_spawn.write(spawn);
    }, |request, outcome, hold| {
        let Ok((client, player, _, _, _, mut inventory, mut gold, ..)) = query.get_mut(request.player) else { return };
        if player.character.id != request.character || player.user.id != request.account { return }
        if outcome == WriteOutcome::Uncertain {
            commands.entity(request.player).try_insert(HeldForReload(hold));
            reload(request.player, request.character);
            return;
        }
        inventory.quest_pending = false;
        if outcome == WriteOutcome::Stored {
            let after = gold.amount().saturating_sub(request.amount);
            gold.transfer(after);
            client.send(InventoryOperationResult::Success(InventoryOperationResponseData::dropgold(request.amount)));
        } else {
            client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
        }
    });
    drops.finish(&mut item_spawn, |entity, character, slot, outcome| {
        let Ok((client, player, _, _, _, mut inventory, ..)) = query.get_mut(entity) else { return };
        if player.character.id != character { return }
        match public_drop::settle(&mut inventory, slot, outcome) {
            Some(reply) => client.send(reply),
            None => reload(entity, character),
        }
    });
    // Only a server-held move can finish a timer. Replan it against current
    // equipment, job, town and wallet, never a ten-second-old checkout draft.
    let ready = wardrobe.completed_countdowns();
    for (elapsed, event) in ready.iter().map(|e| (true, e))
        .chain(reader.read().map(|e| (false, e))) {
        let Ok((
            client, player, level, race, model, mut inventory, gold, position, mut goal, chest, shop_context, masteries, guild_room, keeper,
        )) = query.get_mut(event.player)
        else {
            continue;
        };

        if elapsed {
            commands.entity(event.player).try_remove::<super::jobs::ChangingOutfit>();
            inventory.quest_pending = false;
        }
        // The companion system answers operations on a pet bag.
        if event.input.data.companion().is_some() {
            continue;
        }
        let guild_operation = is_guild_operation(&event.input.data);
        // Also the case while the guild-extras switch is off.
        if guild_operation && guild_room.is_none() {
            continue;
        }
        if inventory.busy() {
            client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
            continue;
        }
        if let Some(storage) = guild_room.filter(|_| guild_operation) {
            let result = if shop_context.0.is_dead() || !storage.usable(player) {
                Err(InventoryOperationError::Busy)
            } else if !storage.at_manager(&event.input.data, position, &lookup, |id| npcs.get(id).ok().map(|npc| npc.0)) {
                Err(InventoryOperationError::InvalidTarget)
            } else {
                checkout::Draft::guild_storage(&inventory, *gold, storage, event.input.data)
            };
            match result {
                Ok((draft, receipt)) => store.submit(event.player, player, &mut inventory, draft, receipt, client),
                Err(error) => client.send(InventoryOperationResult::Failure(error)),
            }
            continue;
        }
        // Item operations name the NPC. Gold operations rely on the open room.
        // A move must never reopen a previous room after the player untargets it.
        let storage_open = |chest: &AccountChest, requested: Option<u32>| {
            chest.open_npc().is_some_and(|opened| {
                !shop_context.0.is_dead()
                    && requested.is_none_or(|id| lookup.get_entity_for_id(id) == Some(opened))
                    && npcs.get(opened).is_ok_and(|(npc_pos, npc, _)| {
                        (npc.option_mask & (1u64 << NPC_MENU_BIT_STORAGE)) != 0
                            && npc_pos.gap_to(position) < MAX_SHOP_INTERACTION_DISTANCE_SQ
                    })
            })
        };
        match event.input.data {
            // Handled above.
            InventoryOperationRequest::MoveGuild { .. }
            | InventoryOperationRequest::DepositGuildItem { .. }
            | InventoryOperationRequest::WithdrawGuildItem { .. }
            | InventoryOperationRequest::DepositGuildGold { .. }
            | InventoryOperationRequest::WithdrawGuildGold { .. } => {},
            // Never reserve an item or gold without a validated two-party session.
            InventoryOperationRequest::OfferItem { .. }
            | InventoryOperationRequest::RemoveOffer { .. }
            | InventoryOperationRequest::OfferGold { .. } => {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotTrade));
            },
            InventoryOperationRequest::MoveChest { npc_unique_id, .. }
            | InventoryOperationRequest::DepositItem { npc_unique_id, .. }
            | InventoryOperationRequest::WithdrawItem { npc_unique_id, .. } => {
                let Some(chest) = chest.filter(|c| storage_open(c, Some(npc_unique_id))) else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                if player.character.state != silkroad_game_base::SpawningState::Finished {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                let highest_level = level.max_level_reached().max(level.current_level());
                match checkout::Draft::storage_items(&inventory, *gold, &chest, event.input.data, highest_level) {
                    Ok((draft, receipt)) => {
                        if let Some(transfer) = draft.pet_transfer {
                            let allowed = keeper.zip(companions.as_deref()).is_some_and(|(keeper, active)| {
                                wardrobe.companions() && transfer.allowed(event.player, keeper, active)
                            });
                            if !allowed {
                                client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidStorageItem));
                                continue;
                            }
                        }
                        store.submit(event.player, player, &mut inventory, draft, receipt, client);
                    },
                    Err(error) => client.send(InventoryOperationResult::Failure(error)),
                }
            },
            InventoryOperationRequest::DepositGold { .. } | InventoryOperationRequest::WithdrawGold { .. } => {
                let Some(chest) = chest.filter(|c| storage_open(c, None)) else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                    continue;
                };
                if player.character.state != silkroad_game_base::SpawningState::Finished {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                match checkout::Draft::storage_gold(&inventory, *gold, &chest, event.input.data) {
                    Ok((draft, receipt)) => store.submit(event.player, player, &mut inventory, draft, receipt, client),
                    Err(error) => client.send(InventoryOperationResult::Failure(error)),
                }
            },
            InventoryOperationRequest::DropGold { amount } => {
                if shop_context.0.is_dead() || player.character.state != silkroad_game_base::SpawningState::Finished {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                let request = gold_drop::Request {
                    player: event.player, account: player.user.id, character: player.character.id,
                    position: *position, amount,
                };
                match gold_drops.start(request, gold.amount(), &mut store.progression, &mut store.vitals, &store.tasks, &store.pool) {
                    Ok(()) => inventory.quest_pending = true,
                    Err(error) => client.send(InventoryOperationResult::Failure(error)),
                }
            },
            InventoryOperationRequest::PickupItem { unique_id } => {
                if let Some(target) = lookup.get_entity_for_id(unique_id) {
                    goal.switch_goal_notified(AgentGoal::picking_up(target));
                }
            },
            InventoryOperationRequest::EquipAvatar { bag, avatar } | InventoryOperationRequest::UnequipAvatar { bag, avatar } => {
                if player.character.state != silkroad_game_base::SpawningState::Finished || shop_context.0.is_dead() {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                let equip = matches!(event.input.data, InventoryOperationRequest::EquipAvatar { .. });
                let model_name = WorldData::characters().find_id(model.ref_id).map_or("", |m| m.common.id.as_str());
                let wearer = super::equipment::Wearer::from_model(level.current_level(), race.inner(), model_name, masteries);
                let mut draft = checkout::Draft::new(&inventory, *gold);
                let result = super::avatars::change(&mut draft.inventory, wearer, bag, avatar, equip);
                tracing::info!(bag, avatar, equip, accepted=result.is_ok(), "7034 avatar move");
                match result {
                    Ok(reply) => store.submit(event.player, player, &mut inventory, draft, checkout::Receipt::Trade(reply), client),
                    Err(error) => client.send(InventoryOperationResult::Failure(error)),
                }
            },
            InventoryOperationRequest::EquipJob { bag, cell, .. } | InventoryOperationRequest::UnequipJob { bag, cell, .. } => {
                if player.character.state != silkroad_game_base::SpawningState::Finished || shop_context.0.is_dead() {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                let equip = matches!(event.input.data, InventoryOperationRequest::EquipJob { .. });
                let mut draft = checkout::Draft::new(&inventory, *gold);
                let result = wardrobe.career(event.player).ok_or(InventoryOperationError::OutfitNotAllowed)
                    .and_then(|career| super::jobs::gear::change(&mut draft.inventory, career, player.user.job, bag, cell, equip));
                tracing::info!(bag, cell, equip, accepted=result.is_ok(), "7034 job equipment move");
                match result {
                    Ok(reply) => store.submit(event.player, player, &mut inventory, draft, checkout::Receipt::Trade(reply), client),
                    Err(error) => client.send(InventoryOperationResult::Failure(error)),
                }
            },
            InventoryOperationRequest::Move { source, target, amount } => {
                if player.character.state != silkroad_game_base::SpawningState::Finished {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                let (Ok(source_slot), Ok(target_slot)) =
                    (inventory.slot_from_raw(source), inventory.slot_from_raw(target))
                else {
                    client.send(InventoryOperationResult::Failure(
                        InventoryOperationError::InvalidTarget,
                    ));
                    continue;
                };

                let town = crate::world::monster_data::is_town(position.location().region());
                if let Err(error) = wardrobe.check(event.player, player, &inventory, town, source_slot, target_slot) {
                    client.send(InventoryOperationResult::Failure(error));
                    continue;
                }
                let bag_move = matches!((source_slot, target_slot), (MainInventorySlot::Bag(_), MainInventorySlot::Bag(_)));
                if let Some(&item) = inventory.get_item_at(source_slot).filter(|i| bag_move && amount < i.stack_size()) {
                    let mut next = inventory.preview();
                    if next.get_item_at(target_slot).is_some() || next.move_item(source_slot, target_slot, amount).is_err() {
                        client.send(InventoryOperationResult::Failure(InventoryOperationError::InvalidTarget));
                        continue;
                    }
                    crate::persistence::flush_inventory(&mut store.progression, &store.tasks, &store.pool, player, &mut inventory);
                    inventory.quest_pending = true;
                    let db = (**store.pool).clone();
                    let character = player.character.id;
                    let split = stack_split::Split { source, target, amount };
                    let result = store.progression.enqueue(&store.tasks, player.user.id, async move {
                        split.commit(&db, character, item).await
                    });
                    splits.push(stack_split::Pending::new(event.player, character, split, next, result));
                    continue;
                }
                let model_name = WorldData::characters().find_id(model.ref_id).map_or("", |m| m.common.id.as_str());
                let wearer =
                    super::equipment::Wearer::from_model(level.current_level(), race.inner(), model_name, masteries);
                let mut draft = checkout::Draft::new(&inventory, *gold);
                match super::equipment::plan_move(&mut draft.inventory, wearer, source_slot, target_slot, amount) {
                    Err(err) => client.send(InventoryOperationResult::Failure(err)),
                    // Two full matching stacks leave every slot untouched.
                    Ok(reply @ InventoryOperationResponseData::UpdateSlots { amount: 0, .. }) => {
                        client.send(InventoryOperationResult::Success(reply));
                    },
                    Ok(reply) => {
                        if !elapsed && wardrobe.active(event.player) {
                            if let Some(change) = super::jobs::ChangingOutfit::between(&inventory, &draft.inventory) {
                                inventory.quest_pending = true;
                                commands.entity(event.player).try_insert(change.waiting(event.input.data));
                                continue;
                            }
                        }
                        store.submit(event.player, player, &mut inventory, draft, checkout::Receipt::Trade(reply), client);
                    },
                }
            },
            InventoryOperationRequest::BuyItem { npc_unique_id, amount, .. }
            | InventoryOperationRequest::BuyWithTokens { npc_unique_id, amount, .. }
            | InventoryOperationRequest::SellItem { npc_unique_id, amount, .. } => {
                let mut draft = checkout::Draft::new(&inventory, *gold);
                let result = merchant::shop_id(&lookup, &npcs, position, npc_unique_id, shop_context)
                    .ok_or(InventoryOperationError::InvalidTarget)
                    .and_then(|shop| {
                        let shop = wardrobe.shop(event.player, &inventory, shop);
                        let request = merchant::checkout_request(shop, event.input.data)?;
                        let before = draft.gold.amount();
                        super::companions::may_buy(wardrobe.companions(), shop, &request)?;
                        draft.bill = treasury.bill(event.player, shop, &request)?;
                        if let Some(academies) = &academies {
                            draft.honor = academies.honor_price(player.character.id, shop, &request)?;
                        }
                        let pets = keeper.zip(companions.as_deref())
                            .filter(|_| wardrobe.companions())
                            .map(|(keeper, active)| (event.player, keeper, active));
                        merchant::trade(&mut draft, shop, request, pets)
                        .and_then(|reply| {
                            draft.tax = treasury.taxes.collect(event.player, shop, amount, before, &mut draft.gold)?;
                            Ok(reply)
                        })
                    });
                match result {
                    Ok(response) => {
                        store.submit(
                            event.player, player, &mut inventory, draft, checkout::Receipt::Trade(response),
                            client,
                        );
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
                        crate::persistence::flush_inventory(&mut store.progression, &store.tasks, &store.pool, player, &mut inventory);
                        inventory.quest_pending = true;
                        let db = (**store.pool).clone();
                        let character = player.character.id;
                        let result = store.progression.enqueue(&store.tasks, player.user.id, async move {
                            public_drop::commit(&db, character, slot, item).await
                        });
                        drops.push(event.player, character, source, item, *position, result);
                    }
                    Err(error) => { client.send(InventoryOperationResult::Failure(error)); }
                }
            },
            InventoryOperationRequest::MovePetItem { .. }
            | InventoryOperationRequest::DropPetItem { .. }
            | InventoryOperationRequest::BuyCargo { .. }
            | InventoryOperationRequest::SellCargo { .. }
            | InventoryOperationRequest::WithdrawPetItem { .. }
            | InventoryOperationRequest::DepositPetItem { .. }
            | InventoryOperationRequest::EquipFellow { .. }
            | InventoryOperationRequest::UnequipFellow { .. } => {},
        }
    }
    // Manual input goes first. This component is never accepted from the wire.
    // The simulated character must still be alive and at the intended merchant.
    use super::macro_settings::hunt::supply::{Visit, Order};
    for (entity, visit, run) in &visits {
        commands.entity(entity).try_remove::<Visit>();
        let Some(run) = run else { continue };
        let Ok((client, player, level, _, _, mut bag, gold, pos, _, _, (health, _, open), ..)) = query.get_mut(entity) else { continue };
        if health.is_dead() || open.is_some() || player.character.state != silkroad_game_base::SpawningState::Finished {
            continue;
        }
        let Some(npc) = lookup.get_entity_for_id(visit.npc) else { continue };
        let Some(shop) = merchant::nearby_shop(&npcs, pos, npc) else { continue };
        if shop != visit.model || wardrobe.shop(entity, &bag, shop) != shop { continue }
        let Some(order) = visit.order(run, &bag) else { continue };
        let mut draft = checkout::Draft::new(&bag, *gold);
        let updates = match order {
            Order::Trade(request) => {
                let amount = match request {
                    InventoryOperationRequest::BuyItem { amount, .. } | InventoryOperationRequest::SellItem { amount, .. } => amount,
                    _ => continue,
                };
                if super::companions::may_buy(wardrobe.companions(), shop, &request).is_err() { continue }
                let Ok(bill) = treasury.bill(entity, shop, &request) else { continue };
                draft.bill = bill;
                let before = draft.gold.amount();
                if merchant::supply_trade(&mut draft, shop, request).is_err() { continue }
                let Ok(tax) = treasury.taxes.collect(entity, shop, amount, before, &mut draft.gold) else { continue };
                draft.tax = tax;
                Vec::new()
            }
            Order::Repair(request) => {
                if !WorldData::character_code(shop).is_some_and(|name| merchant::can_repair(&name)) { continue }
                let highest = level.max_level_reached().max(level.current_level());
                let Ok((_, updates)) = repair(&mut draft.inventory, &mut draft.gold, highest, request) else { continue };
                if updates.is_empty() { continue }
                draft.refresh_repair_limits(&bag, &updates);
                updates
            }
        };
        store.submit(entity, player, &mut bag, draft, checkout::Receipt::Supply(updates), client);
    }
}

pub(super) fn repairs_done(inventory:&Inventory)->bool{
    repair_quote(inventory,None).is_ok_and(|(_,items)|items.is_empty())
}

fn repair_quote(
    inventory: &Inventory, single: Option<u8>,
) -> Result<(u64, Vec<ItemDurabilityUpdate>), u16> {
    let mut cost = 0u64;
    let mut updates = Vec::new();
    let mut valid = single.is_none();
    for (location, item) in inventory.items() {
        let slot = u8::from(location);
        if !item.repairable() || !single.map_or(slot < 8 || slot >= 17, |wanted| slot == wanted) {
            continue;
        }
        // Repair-invalid gear still wears and can break. Exclude it only from
        // restoration, before quoting gold or spending an Honor repair charge.
        if bonuses(item.magic_options()).repair_invalid {
            continue;
        }
        // Single, Repair All and portable hammers share the same eligibility.
        // Check a copy here so insufficient gold cannot spend a repair charge.
        if honor_weapon(item) {
            let mut preview = *item;
            if !spend_honor_repair(&mut preview) { continue; }
        }
        valid = true;
        let price = item.reference.repair_price_for_max(item.durability(), item.max_durability());
        if price > 0 {
            cost = cost.checked_add(price).ok_or(0x180fu16)?;
            updates.push(ItemDurabilityUpdate { slot, durability: item.max_durability() });
        }
    }
    if !valid { return Err(0x03); }
    updates.sort_by_key(|update| update.slot);
    Ok((cost, updates))
}

fn restore_durability(inventory: &mut Inventory, updates: &[ItemDurabilityUpdate]) {
    for update in updates {
        let slot = inventory.slot_from_raw(update.slot).expect("validated repair slot");
        let mut item = *inventory.get_item_at(slot).expect("quoted item");
        if honor_weapon(&item) {
            // A full replacement persists the new limit and wear together.
            if !spend_honor_repair(&mut item) { continue; }
            if let ItemTypeData::Equipment { durability, .. } = &mut item.type_data {
                *durability = None;
            }
            inventory.put_item_at(slot, item).expect("validated repair slot");
        } else {
            inventory.set_durability(slot, update.durability);
        }
    }
}

fn repair(
    inventory: &mut Inventory, gold: &mut GoldPouch, highest_level: u8, request: ItemRepairRequest,
) -> Result<(u64, Vec<ItemDurabilityUpdate>), u16> {
    let single = match (request.repair_type, request.slot) {
        (0x81, Some(slot)) => Some(slot),
        (0x82, None) => None,
        _ => return Err(0x03),
    };
    let (base_price, updates) = repair_quote(inventory, single)?;
    let cost = silkroad_data::itemdata::npc_repair_fee(highest_level, base_price);
    if cost > gold.amount() { return Err(0x180f); }
    restore_durability(inventory, &updates);
    if cost != 0 { gold.spend(cost); }
    Ok((cost, updates))
}

pub(crate) fn handle_buyback_input(
    mut query: Query<(&Client, &Player, &mut PlayerInventory, &GoldPouch, &Position, ShopContext<'_>)>,
    mut reader: MessageReader<PlayerInputEvent<BuybackRequest>>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut store: checkout::Store,
) {
    for event in reader.read() {
        let Ok((client, player, mut inventory, gold, position, context)) = query.get_mut(event.player) else {
            continue;
        };
        let mut draft = checkout::Draft::new(&inventory, *gold);
        let result = if inventory.busy() {
            Err(InventoryOperationError::Busy)
        } else {
            merchant::shop_id(&lookup, &npcs, position, event.input.npc_unique_id, context)
                .ok_or(InventoryOperationError::InvalidTarget)
                .and_then(|_| merchant::buyback(&mut draft.inventory, &mut draft.gold, event.input.index))
        };
        match result {
            Ok(response) => {
                store.submit(
                    event.player, player, &mut inventory, draft, checkout::Receipt::Restore(response),
                    client,
                );
            }
            Err(error) => {
                let error_code = match error {
                    InventoryOperationError::InventoryFull => 0x1807,
                    InventoryOperationError::NotEnoughGold => 0x180f,
                    InventoryOperationError::Busy => 0x181e,
                    _ => 0x18d3,
                };
                client.send(BuybackResponse::Failure { error_code });
            }
        }
    }
}

fn reject_low_reverse_level(client: &Client, dest: &silkroad_data::teleport::OptionalTeleportLocation, level: u8) -> bool {
    use silkroad_protocol::chat::{ChatSource, ChatUpdate};

    if !dest.active || dest.name_key == "xxx" || u16::from(level) >= dest.min_level {
        return false;
    }
    client.send(ItemUseResponse::Failure { error_code: LEVEL_TOO_LOW });
    client.send(ChatUpdate::new(ChatSource::Notice, format!(
        "Reverse Return requires level {} for this destination. You are level {level}. Your scroll was not used.",
        dest.min_level
    )));
    true
}

fn reject_repair(client: &Client, error_code: u16) {
    use silkroad_protocol::chat::{ChatSource, ChatUpdate};

    client.send(ItemRepairResponse::Failure { error_code });
    // iSRO 1.696 silently dismisses an unaffordable repair. Notify only the requester.
    if error_code == 0x180f {
        client.send(ChatUpdate::new(
            ChatSource::Notice,
            "Not enough gold to repair your equipment.".into(),
        ));
    }
}

pub(crate) fn handle_repair_input(
    mut query: Query<(&Client, &Player, &mut PlayerInventory, &GoldPouch, &Leveled, &Position, ShopContext<'_>)>,
    mut reader: MessageReader<PlayerInputEvent<ItemRepairRequest>>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC, &GameEntity)>,
    mut store: checkout::Store,
) {
    for event in reader.read() {
        let Ok((client, player, mut inventory, gold, level, position, context)) = query.get_mut(event.player) else {
            continue;
        };
        let eligible = merchant::shop_id(&lookup, &npcs, position, event.input.npc_unique_id, context)
            .and_then(|id| WorldData::characters().find_id(id))
            .is_some_and(|npc| merchant::can_repair(&npc.common.id));
        let mut draft = checkout::Draft::new(&inventory, *gold);
        let result = if inventory.busy() {
            Err(0x181e)
        } else if !eligible {
            Err(0x03)
        } else {
            let highest_level = level.max_level_reached().max(level.current_level());
            repair(&mut draft.inventory, &mut draft.gold, highest_level, event.input)
        };
        match result {
            Ok((_, updates)) if updates.is_empty() => client.send(ItemRepairResponse::Success),
            Ok((_, updates)) => {
                draft.refresh_repair_limits(&inventory, &updates);
                store.submit(
                    event.player, player, &mut inventory, draft, checkout::Receipt::Repair(updates),
                    client,
                );
            }
            Err(error_code) => {
                tracing::info!(?event.input, error_code, "NPC repair rejected");
                reject_repair(client, error_code);
            }
        }
    }
}

enum ItemUseEffect {
    Recovery(ObjectConsumableRecovery),
    Speed { skill_id: u32, duration_ms: u32, bonus_percent: u32 },
    /// Detection, mall combat scrolls and max HP/MP potions.
    TimedSkill(&'static silkroad_data::skilldata::RefSkillData),
    Return(Position),
    ReverseReturn(Position),
    SkillPoints,
    MacroTicket,
    /// The skill of a Death Essence and its monster.
    Transform(&'static silkroad_data::skilldata::RefSkillData, u32),
    /// The handler knows which states end. Only it sees them.
    Cure,
    FlowerSummon {
        flower_index: u8,
        duration_ms: u32,
        structure_ref_id: u32,
        skill_id: u32,
    },
}

const BERSERK_REFILL_TYPE: [u8; 4] = [0x30, 0x0c, 1, 8];

fn usable_slot(inventory: &Inventory, request: &ItemUseRequest, level: u8) -> Result<(MainInventorySlot, Item), u16> {
    let raw_slot = request.slot & 0x7f;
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
    Ok((slot, *item))
}

// Only run this on the private bag. A failed save must keep both the hammer
// and the previous wear in the live inventory.
fn take_repair_hammer(
    inventory: &mut Inventory,
    request: &ItemUseRequest,
    level: u8,
) -> Result<(Vec<ItemDurabilityUpdate>, u16), u16> {
    let (slot, item) = usable_slot(inventory, request, level)?;
    if request.kind() != REPAIR_HAMMER_TYPE || !request.extra.is_empty() || !item.reference.is_repair_hammer() {
        return Err(INVALID_ITEM);
    }
    let (_, updates) = repair_quote(inventory, None)?;
    if updates.is_empty() {
        return Err(NOTHING_TO_REPAIR);
    }
    inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    restore_durability(inventory, &updates);
    let remaining = inventory.get_item_at(slot).map_or(0, Item::stack_size);
    Ok((updates, remaining))
}

/// The request names this slot and this item type. The flags of its word do not count.
fn names_item(request: &ItemUseRequest, raw_slot: u8, used: [u8; 4]) -> bool {
    request.slot == raw_slot && request.kind() == used
}

/// The request names a hammer, or its slot holds one.
fn concerns_hammer(request: &ItemUseRequest, used: [u8; 4]) -> bool {
    request.kind() == REPAIR_HAMMER_TYPE || used == REPAIR_HAMMER_TYPE
}

/// The word of the request with its flags. Ordinary uses do not compare the type, so the answer
/// to a wrong word names the item that was used.
fn answered_word(request: &ItemUseRequest, used: [u8; 4]) -> [u8; 4] {
    if request.kind() == used { request.type_id } else { used }
}

const BATTLE_NOSTRUM: u32 = 39746;
/// The skill of the Combat Essence (24169), a reward on Mount Roc: an hour of hit and parry rate.
const COMBAT_ESSENCE: u32 = 31108;
/// Quest and event scrolls for hit rate, parry rate, HP and MP, and what they raise.
const HIT_SCROLLS: [u32; 5] = [COMBAT_ESSENCE, 3681, 3965, 3967, 31821];
const PARRY_SCROLLS: [u32; 4] = [COMBAT_ESSENCE, 3964, 3967, 31820];
const VITAL_SCROLLS: [u32; 3] = [3674, 3968, 3969];
const STAT_SCROLLS: [u32; 4] = [31133, 31134, 31167, 31168];
const NOSTRUM_TYPE: [u8; 4] = [0x30, 0x0c, 1, 13];

// Only consume a paid buff when all of its effects can be applied. Do not
// replace another paid effect on the same stat, including a combined scroll.
fn mall_buff(
    skill: &'static silkroad_data::skilldata::RefSkillData,
    status: &ActiveStatusEffects,
) -> Result<ItemUseEffect, u16> {
    let (hit, parry) = (HIT_SCROLLS.contains(&skill.ref_id), PARRY_SCROLLS.contains(&skill.ref_id));
    let stat = STAT_SCROLLS.contains(&skill.ref_id);
    if !(hit || parry || stat || VITAL_SCROLLS.contains(&skill.ref_id) || skill.id.starts_with("SKILL_MALL_"))
        || !matches!(skill.params.as_slice(), [SkillParam::ItemBuff, SkillParam::Duration(1..), _, ..])
    {
        return Err(INVALID_ITEM);
    }
    for param in &skill.params[2..] {
        let conflict = match param {
            // Skills raise these too, so only another scroll is in the way.
            SkillParam::IncreaseHitRate { .. } if hit => status.buffs.iter().any(|b| HIT_SCROLLS.contains(&b.skill_id)),
            SkillParam::IncreaseEvasion { .. } if parry => status.buffs.iter().any(|b| PARRY_SCROLLS.contains(&b.skill_id)),
            SkillParam::IncreaseStr { amount: 1.., .. } if stat =>
                status.buffs.iter().any(|b| STAT_SCROLLS.contains(&b.skill_id) && b.mods.strength.0 > 0),
            SkillParam::IncreaseInt { amount: 1.., .. } if stat =>
                status.buffs.iter().any(|b| STAT_SCROLLS.contains(&b.skill_id) && b.mods.intelligence.0 > 0),
            SkillParam::IncreaseDamage { phys: 1.., mag: 1.. } =>
                status.buffs.iter().any(|b| b.mods.phy_atk_pct > 0.0 || b.mods.mag_atk_pct > 0.0),
            SkillParam::AbsorbDamage { level: 15, percent: 1.. } =>
                status.buffs.iter().any(|b| b.mods.absorb_physical_pct > 0.0 || b.mods.absorb_magical_pct > 0.0),
            SkillParam::IncreaseHP { absolute: 1.., percent: 0 } | SkillParam::IncreaseHP { absolute: 0, percent: 1.. } =>
                status.buffs.iter().any(|b| b.bonus_hp > 0),
            SkillParam::IncreaseMP { absolute: 1.., percent: 0 } | SkillParam::IncreaseMP { absolute: 0, percent: 1.. } =>
                status.buffs.iter().any(|b| b.bonus_mp > 0),
            _ => return Err(INVALID_ITEM),
        };
        if conflict { return Err(NOT_NOW); }
    }
    Ok(ItemUseEffect::TimedSkill(skill))
}

fn take_usable_item(
    inventory: &mut Inventory,
    request: &ItemUseRequest,
    level: u8,
    return_destination: Option<Position>,
    reverse_destination: Option<Position>,
    status: &ActiveStatusEffects,
) -> Result<(Item, ItemUseEffect, u16), u16> {
    let (slot, item) = usable_slot(inventory, request, level)?;
    if request.kind() == REPAIR_HAMMER_TYPE {
        return Err(INVALID_ITEM);
    }

    let effect = match ObjectType::from_type_id(&item.reference.common.type_id) {
        Some(ObjectType::Item(ObjectItem::Consumable(kind))) => match kind {
            ObjectConsumable::Recovery(
                recovery @ (ObjectConsumableRecovery::HP
                | ObjectConsumableRecovery::MP
                | ObjectConsumableRecovery::Vigor),
            ) => ItemUseEffect::Recovery(recovery),
            ObjectConsumable::Cure(_) if Cure::of(item.reference).is_some() => ItemUseEffect::Cure,
            // Only the admitted battlefield path below can use this recovery subtype.
            ObjectConsumable::Recovery(ObjectConsumableRecovery::Unknown)
                if item.reference.common.ref_id == BATTLE_NOSTRUM
                    && item.reference.common.service
                    && item.reference.code() == "ITEM_ETC_MUHAN_ALL_SPOTION"
                    && request.kind() == NOSTRUM_TYPE && request.extra.is_empty()
                    && matches!(item.type_data, ItemTypeData::Consumable { amount: 1.. }) =>
                ItemUseEffect::Recovery(ObjectConsumableRecovery::Vigor),
            ObjectConsumable::ItemMall(_) if item.reference.code().contains("AUTO_POTION_TICKET") => {
                ItemUseEffect::MacroTicket
            },
            ObjectConsumable::ItemMall(ObjectConsumableItemMall::Buff) => {
                let skill_code = item.reference.linked_skill.as_deref().ok_or(INVALID_ITEM)?;
                let skill = WorldData::skills().find_code(skill_code).ok_or(INVALID_ITEM)?;
                if matches!(skill.ref_id, 3109..=3122 | 32880..=32887 | 31165 | 31166)
                    || HIT_SCROLLS.contains(&skill.ref_id) || PARRY_SCROLLS.contains(&skill.ref_id)
                    || VITAL_SCROLLS.contains(&skill.ref_id) || STAT_SCROLLS.contains(&skill.ref_id) {
                    if !request.extra.is_empty() || request.kind() != item.reference.common.type_id.to_packed_le_bytes() {
                        return Err(INVALID_ITEM);
                    }
                    return take(inventory, slot, mall_buff(skill, status)?);
                }
                if matches!(SightEffect::of(skill), Some(SightEffect::Detect(_))) {
                    // The client allows this one in the Survival Arena only, which is not open.
                    if skill.id.contains("SURVIVAL") || status.detects_better(skill) {
                        return Err(INVALID_ITEM);
                    }
                    return take(inventory, slot, ItemUseEffect::TimedSkill(skill));
                }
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
        Some(ObjectType::Item(ObjectItem::Summon(ObjectSummon::Transfer))) => {
            let (skill, monster) = super::disguise::essence(&item).ok_or(INVALID_ITEM)?;
            if super::disguise::essence_refused(status) {
                return Err(super::disguise::ITEM_REFUSED);
            }
            ItemUseEffect::Transform(skill, monster)
        },
        _ => return Err(INVALID_ITEM),
    };

    take(inventory, slot, effect)
}

fn take(inventory: &mut Inventory, slot: MainInventorySlot, effect: ItemUseEffect) -> Result<(Item, ItemUseEffect, u16), u16> {
    let taken = inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    let remaining = inventory.get_item_at(slot).map_or(0, Item::stack_size);
    Ok((taken, effect, remaining))
}

// A zero-count B04C can leave 1.696 waiting for a bag move. Refill the
// exhausted slot with one identical reserve using the normal whole-stack move.
fn refill_potion(inventory: &mut Inventory, empty: u8, used: &Item) -> Option<InventoryOperationResult> {
    let dest @ MainInventorySlot::Bag(_) = inventory.slot_from_raw(empty).ok()? else { return None };
    if inventory.get_item_at(dest).is_some() { return None; }
    let (source, amount) = inventory.items()
        .filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && item.same_stack_kind(used))
        .map(|(slot, item)| (slot, item.stack_size()))
        .min_by_key(|(slot, _)| u8::from(*slot))?;
    inventory.move_item(source, dest, amount).ok()?;
    Some(InventoryOperationResult::Success(InventoryOperationResponseData::move_item(
        source.into(), empty, amount,
    )))
}

// Check the deadline set by the previous successful use. The next item's
// duration (or a changed status mask) must never shorten or extend it.
pub(in crate::game) fn ready_item_reuse(
    timers: &super::hwan::Timers,
    reference: &silkroad_data::itemdata::RefItemData,
    european: bool,
    status: u32,
    now: Duration,
) -> Option<(u32, u32, u32)> {
    let timing = silkroad_data::itemdata::reuse_with_status(
        reference.common.type_id.to_packed_le_bytes(),
        reference.params,
        european,
        status,
    );
    timers.items.get(&timing.0).is_none_or(|end| *end <= now).then_some(timing)
}

pub(crate) fn handle_item_use_input(
    (instances, wars, fights): (
        Option<Res<super::instance::Instances>>,
        Option<Res<super::fortress::war::Wars>>,
        super::logout::Fights,
    ),
    companions: Option<Res<super::companions::Companions>>,
    #[cfg(feature = "riding-horses")] mut rides: ResMut<super::mounts::Rides>,
    mut cmd: Commands,
    mut id_pool: ResMut<EntityIdPool>,
    navmesh: Res<Navmesh>,
    parties: Res<super::party::Parties>,
    settings: Res<crate::config::GameConfig>,
    collector: Res<SynchronizationCollector>,
    mut store: checkout::Store,
    mut query: Query<
        (
            &Client,
            &GameEntity,
            &Leveled,
            &mut Player,
            (Has<ReturnPointSave>,Option<&PendingReturnScroll>,Option<&super::companions::PetKeeper>,
                Option<&super::free_pvp::FreePvp>, Has<super::arena::Contestant>, Option<&super::jobs::Career>,
                Option<&super::macro_settings::MacroSession>, Option<&AccountChest>),
            &mut PlayerInventory,
            (&mut Health, &mut Mana, &mut ActiveStatusEffects, Option<&crate::comp::player::StatPoints>,
                &mut super::potion::PotionRecovery),
            &Agent,
            &mut Buffed,
            &mut Position,
            &mut Visibility,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &mut SP,
            &GoldPouch,
        ),
        Without<Recovery>,
    >,
    (mut reader, hunts, mut next_check): (
        MessageReader<PlayerInputEvent<ItemUseRequest>>,
        Query<(Entity, &super::macro_settings::hunt::Run, Has<super::macro_settings::hunt::OfflineHunt>)>,
        Local<Duration>,
    ),
    time: Res<Time>,
    real_time: Res<Time<Real>>,
    tokens: Res<ActionIdCounter>,
) {
    // Commands insert the component after this batch. A second 704C can already
    // be in the same input queue, including an automatic potion request.
    let mut starting = std::collections::HashSet::new();
    // Choose against the live inventory here, immediately before normal item
    // validation. A player already using an item gets priority this frame.
    let mut automatic = Vec::new();
    if time.elapsed() >= *next_check {
        *next_check = time.elapsed() + Duration::from_millis(250);
        for (entity, hunt, offline) in &hunts {
            let Ok((client, _, _, player, (_, pending, _, _, _, _, Some(mac), _), bag,
                (hp, mp, status, ..), ..)) = query.get(entity) else { continue };
            if pending.is_some() || (!offline && client.is_disconnected()) { continue }
            if let Some(input) = hunt.dose(offline, mac, bag, player, hp, mp, status, time.elapsed()) {
                automatic.push(PlayerInputEvent::new(entity, input));
            }
        }
    }
    let manual: Vec<_> = reader.read().collect();
    automatic.retain(|a| !manual.iter().any(|m| m.player == a.player));
    for event in manual.into_iter().chain(automatic.iter()) {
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
            (pending_return_point,pending,keeper,pvp,contestant,career,macros,chest),
            mut inventory,
            (mut health, mut mana, mut status, points, mut potions),
            agent,
            mut buffs,
            position,
            mut visibility,
            mut goals,
            mut state_queue,
            mut sp,
            gold,
        )) = query.get_mut(event.player)
        else {
            continue;
        };

        if settings.systems.companions && super::companions::claims_item_use(&inventory, &event.input, settings.systems.pet_extras) {
            continue;
        }
        if crate::chat::global_chat::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.guild_extras && crate::chat::guild_extras::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.guild_crests && settings.systems.guild_extras
            && crate::chat::guild_crests::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.fortress_war && (super::fortress::sites::claims_item_use(&inventory, &event.input)
            || super::fortress::guards::claims_item_use(&inventory, &event.input)
            || super::fortress::field::claims_item_use(&inventory, &event.input)) {
            continue;
        }
        #[cfg(feature = "riding-horses")]
        if settings.systems.fortress_war && settings.systems.siege_vehicles
            && super::fortress::siege::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.guild_mercenaries && super::mercenaries::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.stalls && super::stall::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.crafting && super::crafting::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.forgotten_world && super::instance::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.collection_book && super::collection::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.balloon_event && super::events::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if settings.systems.titles && super::titles::crest::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if super::summon_scroll::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if super::boosters::claims_item_use(&inventory, &event.input) || super::quest::claims_item_use(&inventory, &event.input) {
            continue;
        }
        if inventory.busy() {
            client.send(ItemUseResponse::Failure { error_code: 0x181e });
            continue;
        }
        let raw_slot = event.input.slot & 0x7F;
        let Some(reference)=inventory.slot_from_raw(raw_slot).ok().and_then(|slot|inventory.get_item_at(slot)).map(|it|it.reference) else{
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });continue
        };
        let returns = matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Return)))));
        #[cfg(feature = "riding-horses")]
        let riding = rides.mounted(event.player);
        #[cfg(not(feature = "riding-horses"))]
        let riding = false;
        if reference.common.ref_id == 40581 {
            // Precious Artifact. Use the same atomic debit and career update as match rewards.
            let use_artifact = || {
                let career = career?;
                if !settings.systems.jobs || health.is_dead() || pending.is_some() || status.is_action_blocked()
                    || player.character.state != silkroad_game_base::SpawningState::Finished
                    || !reference.common.service || !event.input.is_for(reference.common.type_id) || !extra.is_empty()
                { return None; }
                let (slot, _) = usable_slot(&inventory, &event.input, level.current_level()).ok()?;
                let xp = rand::random_range(1_000u64..=100_000);
                let gain = super::jobs::for_quest(career, xp, level.current_level())?;
                let mut draft = checkout::Draft::new(&inventory, *gold);
                draft.inventory.take_from_slot(slot, 1).ok()?;
                draft.progress = Some(checkout::Progress::Styria(super::jobs::Gain { before: gain.before, after: gain.after }));
                let remaining_amount = draft.inventory.get_item_at(slot).map_or(0, Item::stack_size);
                let reply = ItemUseResponse::Success { slot: raw_slot, remaining_amount, type_id: event.input.type_id };
                Some((draft, checkout::Receipt::Artifact(reply)))
            };
            if let Some((draft, receipt)) = use_artifact() {
                store.submit(event.player, &player, &mut inventory, draft, receipt, client);
            } else {
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            }
            continue;
        }
        let career = career.is_some();
        let den = reference.common.ref_id == 2128;
        if den && (!returns || !settings.systems.jobs || !career || position.copy_number() != 0
            || position.location().region().is_dungeon()
            || !super::recovery::den_access(player.user.job, super::jobs::side_of(&inventory), true, riding,
                keeper.is_some_and(super::companions::PetKeeper::blocks_den_travel)
                || companions.as_ref().is_some_and(|c| c.has_transport(event.player)))) {
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            continue;
        }
        let destination = if pending_return_point || !returns {
            None
        } else if den {
            super::recovery::gate_position(8, &navmesh)
                .filter(|p| p.location().region().id() == 24758 && !settings.disabled_regions.contains(&24758))
        } else {
            player_return_point(player.character.race, player.return_teleport_id, &navmesh)
        };
        let town_return = starting.contains(&event.player) || pending.is_some_and(PendingReturnScroll::town);
        let channeling = town_return || pending.is_some();
        if reference.common.ref_id == BATTLE_NOSTRUM || event.input.kind() == NOSTRUM_TYPE {
            if reference.common.ref_id != BATTLE_NOSTRUM || !settings.systems.battlefield_of_infinity
                || health.is_dead() || channeling || status.is_action_blocked()
                || player.character.state != silkroad_game_base::SpawningState::Finished
                || !instances.as_ref().is_some_and(|copies| {
                    copies.allows_nostrum(&position, player.character.id, real_time.elapsed())
                })
            {
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
                continue;
            }
        }
        // Determine the family from the actual inventory slot, even when the
        // client sets the automatic-use flag or supplies a different item word.
        if town_return && matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(
                ObjectConsumable::Recovery(_) | ObjectConsumable::Cure(_) | ObjectConsumable::ItemMall(ObjectConsumableItemMall::Buff)
                | ObjectConsumable::Scroll(ObjectConsumableScroll::Return | ObjectConsumableScroll::Reverse)
            ))))
        {
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            continue;
        }
        if !den && keeper.is_some_and(super::companions::PetKeeper::has_cargo)
            && matches!(ObjectType::from_type_id(&reference.common.type_id),
                Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(
                    ObjectConsumableScroll::Return | ObjectConsumableScroll::Reverse)))))
        {
            client.send(ItemUseResponse::Failure { error_code: super::companions::NO_TELEPORT_WITH_TRANSPORT });
            continue;
        }
        let reverse_destination = if matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Reverse))))) {
            if pending_return_point || channeling || status.is_action_blocked() || raw_slot < 17
                || health.is_dead() || player.character.state != silkroad_game_base::SpawningState::Finished
                || !names_item(&event.input, raw_slot, reference.common.type_id.to_packed_le_bytes())
            {
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
                continue;
            }
            let target = match reverse {
                Some(ReverseTarget::Location(id)) => {
                    // iSRO closes the map silently on a rejected item use. Reply to the owner
                    // before scheduling a return, starting cooldowns or mutating the stack.
                    let current = level.current_level();
                    if WorldData::optional_teleports().get(&id)
                        .is_some_and(|dest| reject_low_reverse_level(client, dest, current))
                    {
                        continue;
                    }
                    optional_teleport_to_id(id, current, &navmesh)
                }
                Some(ReverseTarget::Party(_)) => reverse_party_pos,
                Some(other) => player.reverse.destination(other),
                None => None,
            };
            target.filter(|pos| super::reverse::allowed(pos, &navmesh)
                && !settings.disabled_regions.contains(&pos.position().region().id()))
        } else { None };
        if reverse_destination.is_some_and(|pos| !super::caves::admits(pos.location().region(), level.current_level(), &navmesh)) {
            client.send(ItemUseResponse::Failure { error_code: LEVEL_TOO_LOW });
            continue;
        }
        let Some((family, ms, channel)) = ready_item_reuse(
            &player.timers,
            reference,
            matches!(player.character.race, silkroad_game_base::Race::European),
            status.bad_status.bitmask_u32(),
            time.elapsed(),
        ) else {
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            continue;
        };
        if let Some(expansion) = checkout::Expansion::for_code(reference.code()) {
            if health.is_dead() || channeling || status.is_action_blocked()
                || player.character.state != silkroad_game_base::SpawningState::Finished
            {
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
                continue;
            }
            match expansion.plan(&inventory, *gold, chest, &event.input, level.current_level(), (family, ms)) {
                Ok((draft, receipt)) => store.submit(event.player, &player, &mut inventory, draft, receipt, client),
                Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
            }
            continue;
        }
        if reference.common.type_id.to_packed_le_bytes() == BERSERK_REFILL_TYPE || event.input.kind() == BERSERK_REFILL_TYPE {
            if health.is_dead() || channeling || status.is_action_blocked() || status.is_berserk()
                || player.character.state != silkroad_game_base::SpawningState::Finished
            {
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
                continue;
            }
            match checkout::Draft::berserk_refill(
                &inventory, *gold, &event.input, level.current_level(), player.character.berserk_points,
                (family, ms),
            ) {
                Ok((draft, receipt)) => store.submit(event.player, &player, &mut inventory, draft, receipt, client),
                Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
            }
            continue;
        }
        #[cfg(feature = "riding-horses")]
        if matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Transport))))) {
            tracing::info!(item = reference.common.ref_id, level = level.current_level(),
                slot = event.input.slot, kind = ?event.input.type_id, expected = ?reference.common.type_id.to_packed_le_bytes(),
                channeling, pending_return_point, goal = goals.has_goal(), blocked = status.is_action_blocked(),
                "704C transport scroll");
        }
        if health.is_dead() || (channeling && channel>0) {
            client.send(ItemUseResponse::Failure{error_code:INVALID_ITEM});continue
        }
        if super::remaking::handles(reference) {
            let allowed = player.character.state == silkroad_game_base::SpawningState::Finished
                && !channeling && !pending_return_point && !status.is_action_blocked();
            let planned = match points {
                _ if !allowed => Err(NOT_NOW),
                Some(points) => super::remaking::plan(WorldData::items(), &inventory, *gold, &event.input, level.max_level_reached(), points),
                None => Err(INVALID_ITEM),
            };
            match planned {
                Ok((draft, receipt)) => store.submit(event.player, &player, &mut inventory, draft, receipt, client),
                Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
            }
            continue;
        }
        if super::devil::handles(reference.common.type_id) {
            let mut draft = checkout::Draft::new(&inventory, *gold);
            let allowed = player.character.state == silkroad_game_base::SpawningState::Finished
                && !channeling && !pending_return_point && !status.is_action_blocked();
            let used = allowed.then(|| super::devil::use_item(&mut draft.inventory, &event.input,
                level.current_level(), chrono::Utc::now().timestamp().max(0) as u64)).flatten();
            tracing::info!(slot=raw_slot, kind=?event.input.type_id, extra=extra.len(), accepted=used.is_some(), "704C Devil's Spirit");
            match used {
                Some(reply) => store.submit(event.player, &player, &mut inventory, draft, checkout::Receipt::Spirit(reply), client),
                None => client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM }),
            }
            continue;
        }
        if super::devil::boost::handles(reference.common.type_id) {
            let mut draft = checkout::Draft::new(&inventory, *gold);
            let used = if player.character.state != silkroad_game_base::SpawningState::Finished
                || channeling || pending_return_point || status.is_action_blocked() {
                Err(0x181e)
            } else {
                super::devil::boost::use_scroll(&mut draft.inventory, &event.input, level.current_level(),
                    chrono::Utc::now().timestamp().max(0) as u64, |most| rand::random_range(1..=most))
            };
            match used {
                Ok((reply, update)) => store.submit(event.player, &player, &mut inventory, draft,
                    checkout::Receipt::SpiritBoost(reply, update), client),
                Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
            }
            continue;
        }
        // Check both sides before dispatching any other use (including mounts).
        // A stale hammer confirmation must not consume a replacement item.
        if concerns_hammer(&event.input, reference.common.type_id.to_packed_le_bytes()) {
            if player.character.state != silkroad_game_base::SpawningState::Finished || channeling {
                client.send(ItemUseResponse::Failure { error_code: 0x181e });
                continue;
            }
            match checkout::Draft::hammer(&inventory, *gold, &event.input, level.current_level(), family, ms) {
                Ok((draft, receipt)) => store.submit(event.player, &player, &mut inventory, draft, receipt, client),
                Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
            }
            continue;
        }
        #[cfg(feature = "riding-horses")]
        if matches!(ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Scroll(ObjectConsumableScroll::Transport))))) {
            let type_id = event.input.type_id;
            let result = if channeling || pending_return_point || goals.has_goal() || status.is_action_blocked()
                || !names_item(&event.input, raw_slot, reference.common.type_id.to_packed_le_bytes()) {
                Err(INVALID_ITEM)
            } else if super::disguise::is_monster(&status) {
                Err(super::disguise::ITEM_REFUSED)
            } else if position.copy_number() != 0 || position.location().region().is_dungeon() {
                Err(super::companions::NO_VEHICLE_IN_DUNGEON)
            } else if fights.recent(event.player) {
                Err(super::companions::SUMMON_AFTER_FIGHT)
            } else {
                inventory.slot_from_raw(raw_slot).map_err(|_| INVALID_ITEM).and_then(|slot|
                    rides.summon(event.player, *game_entity, &mut inventory, slot, level.current_level(),
                        WorldData::characters(), &mut id_pool))
            };
            match result {
                Ok(remaining_amount) => {
                    player.timers.items.insert(family, time.elapsed() + Duration::from_millis(ms.into()));
                    client.send(ItemUseResponse::Success { slot: raw_slot, remaining_amount, type_id: event.input.type_id });
                }
                Err(error_code) => {
                    tracing::warn!(item = reference.common.ref_id, error_code, "B04C transport refused");
                    client.send(ItemUseResponse::Failure { error_code });
                }
            }
            continue;
        }
        // A cure is kept when there is nothing that it could end. The client has a
        // text for that, but automatic cures come again while any state is left,
        // so the text only comes to a healthy player.
        let ending = Cure::of(reference).map(|cure| cure.ending(&status.bad_status));
        if ending.as_ref().is_some_and(Vec::is_empty) {
            let error_code = if status.bad_status.bitmask_u32() == 0 { NOT_NOW } else { INVALID_ITEM };
            client.send(ItemUseResponse::Failure { error_code });
            continue;
        }
        if reference.code().contains("SUMMON_FLOWER") {
            let error_code = if wars.as_ref().is_some_and(|wars| wars.rages_at(&position)) {
                Some(NOT_IN_A_WAR)
            } else {
                super::flowers::forbidden(position.location().region()).then_some(NOT_NOW)
            };
            if let Some(error_code) = error_code {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            }
        }
        let side = career.then(|| super::jobs::side_of(&inventory)).flatten();
        if super::disguise::essence_kind(reference) && super::disguise::fights(side, pvp, contestant) {
            client.send(ItemUseResponse::Failure { error_code: NOT_NOW });
            continue;
        }
        #[cfg(feature = "riding-horses")]
        if rides.mounted(event.player) && super::disguise::essence_kind(reference) {
            client.send(ItemUseResponse::Failure { error_code: NOT_NOW });
            continue;
        }
        let (item, effect, remaining_amount) = match take_usable_item(
            &mut inventory,
            &event.input,
            level.current_level(),
            destination,
            reverse_destination,
            &status,
        ) {
            Ok(usable_item) => usable_item,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        player.timers.items.insert(family,time.elapsed()+Duration::from_millis(ms.into()));
        client.send(ItemUseResponse::Success {
            slot: raw_slot,
            remaining_amount,
            type_id: answered_word(&event.input, item.reference.common.type_id.to_packed_le_bytes()),
        });

        let params = item.reference.params;
        let code = item.reference.code();
        // Everybody sees the circle of a scroll and the flower.
        if matches!(effect, ItemUseEffect::Return(_) | ItemUseEffect::ReverseReturn(_) | ItemUseEffect::FlowerSummon { .. }
            | ItemUseEffect::Transform(..)) {
            super::stealth::end(event.player, &mut status, false, &collector);
        }
        match effect {
            ItemUseEffect::Transform(skill, monster) => {
                // A monster uses no skill, also none that waits for its target.
                goals.reset();
                super::disguise::become_monster(
                    (event.player, game_entity.unique_id), (skill, monster), &mut status, &tokens, &collector, &mut cmd,
                );
            },
            ItemUseEffect::TimedSkill(skill) => {
                let token = match tokens.next() {
                    0 => tokens.next(),
                    token => token,
                };
                let buff = super::status::build_skill_buff(skill, token, 0, 0);
                super::action::apply_buff(event.player, game_entity.unique_id, &mut status, buff, &collector);
            },
            ItemUseEffect::Recovery(recovery) => {
                if remaining_amount == 0 && macros.is_some_and(|m| m.uses_potion(reference.common.ref_id)) {
                    if let Some(update) = refill_potion(&mut inventory, raw_slot, &item) {
                        client.send(update);
                    }
                }
                let stats = points.map_or(player.character.stats, |points| {
                    super::combat_stats::effective_stats(points, Some(&inventory), Some(&status))
                });
                cmd.write_message(super::titles::Achieved {
                    player: event.player,
                    deed: super::titles::catalog::Deed::UseItem(reference.common.type_id.to_packed_le_bytes()),
                });
                let inverted = potions.drink(
                    time.elapsed(), params, level.current_level(), stats, &status, &mut health, &mut mana,
                );
                if health.is_dead() {
                    super::potion::fatal_hit(&mut cmd, &mut state_queue, event.player, *game_entity);
                }
                // Show a single use effect even when the bar is full. Later ticks
                // go through ordinary bar sync. Preserve changes on the other bar.
                let updates = match recovery {
                    ObjectConsumableRecovery::HP => {
                        health.change = None;
                        EntityBarUpdates::HP { amount: health.current_health }
                    },
                    ObjectConsumableRecovery::MP => {
                        mana.change = None;
                        EntityBarUpdates::MP { amount: mana.current_mana }
                    },
                    _ => {
                        health.change = None;
                        mana.change = None;
                        EntityBarUpdates::Both { hp: health.current_health, mp: mana.current_mana }
                    },
                };
                let source = if inverted { EntityBarUpdateSource::Damage } else { EntityBarUpdateSource::Potion };
                collector.send_update(Update::update_all(
                    event.player,
                    EntityBarsUpdate { unique_id: game_entity.unique_id, source, updates },
                ));
            },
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
                persist_speed_drug(&mut store.progression, &store.tasks, &store.pool, &player, skill_id, bonus_percent, duration_ms, expires_at_unix_ms);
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
                    starting.insert(event.player);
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
                        kind: if den { ReturnKind::ThiefDen } else { ReturnKind::Town },
                        settling: true,
                    });
                } else {
                    if !den { player.reverse.recall(*position); }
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
                        kind: ReturnKind::Recall { start_hp: health.current_health },
                        settling: true,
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
            // `tick_status_and_buffs` tells everybody who sees the player.
            ItemUseEffect::Cure => {
                for state in ending.into_iter().flatten() {
                    status.bad_status.cure(state);
                }
                let seen = MedicineSeen { entity: game_entity.unique_id, item: item.reference.common.ref_id };
                collector.send_update(Update::others_update(event.player, seen));
            },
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

                    let mut flower = cmd.spawn((
                        MonsterBundle {
                            monster: Monster {
                                target: None,
                                rarity: EntityRarityType::Normal.into(),
                            },
                            health: Health::new(hp),
                            position: spawn_pos.beside(flower_pos, spawn_pos.rotation()),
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
                    let effect = WorldData::skills().find_id(skill_id);
                    if let Some(effect) = effect {
                        flower.insert(super::flowers::Flower::new(effect, player.character.id));
                    }
                    // The flower itself gives this icon to everybody it helps.

                    if !effect.is_some_and(super::flowers::helps) {
                        let token = match tokens.next() {
                            0 => tokens.next(),
                            token => token,
                        };
                        let expires_at = time.elapsed() + Duration::from_millis(u64::from(duration_ms));
                        start_flower_buff(&mut buffs, FlowerBuff { token, skill_id, expires_at }, event.player,
                            game_entity.unique_id, duration_ms, &collector);
                    }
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

// Ordered with the other saves so that a rejoin reads the latest buff. Losing a
// buff is no reason to end the session, so an error is only logged.
pub(crate) fn persist_speed_drug(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &DbPool,
    player: &Player,
    skill_id: u32,
    bonus_percent: u32,
    duration_ms: u32,
    expires_at_unix_ms: i64,
) {
    let db = (**pool).clone();
    let character_id = player.character.id;
    let _ = writes.enqueue(tasks, player.user.id, async move {
        let result = sqlx::query(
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
        if let Err(error) = result {
            tracing::error!(%error, character_id, "Could not save the speed drug");
        }
    });
}

pub(crate) fn clear_persisted_speed_drug(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &DbPool,
    player: &Player,
) {
    let db = (**pool).clone();
    let character_id = player.character.id;
    let _ = writes.enqueue(tasks, player.user.id, async move {
        let result = sqlx::query("DELETE FROM public.character_active_buffs WHERE character_id = $1")
            .bind(character_id as i32)
            .execute(&db)
            .await;
        if let Err(error) = result {
            tracing::error!(%error, character_id, "Could not remove the saved speed drug");
        }
    });
}

pub(crate) fn tick_pending_return_scrolls(
    riders: super::caves::Riders,
    inventories: Query<&PlayerInventory>,
    companions: Option<Res<super::companions::Companions>>,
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
            &mut PendingReturnScroll,
            Has<Moving>,
            Has<PerformingSkill>,
            Has<Dead>,
            Option<&super::companions::PetKeeper>,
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
        mut scroll,
        is_moving,
        is_casting,
        is_dead,
        keeper,
    ) in &mut query
    {
        // A transport can come after the scroll was used.
        let cargo = if matches!(scroll.kind, ReturnKind::ThiefDen) {
            !settings.systems.jobs || position.copy_number() != 0 || position.location().region().is_dungeon()
                || !super::recovery::den_access(player.user.job, inventories.get(entity).ok().and_then(|bag| super::jobs::side_of(bag)),
                    true, riders.mounted(entity), keeper.is_some_and(super::companions::PetKeeper::blocks_den_travel)
                    || companions.as_ref().is_some_and(|c| c.has_transport(entity)))
        } else {
            keeper.is_some_and(super::companions::PetKeeper::has_cargo)
        };
        // The item is spent and the goal is gone, but the last swing or step
        // before it still ends. A new goal is a new action. During a town
        // return `handle_action` and `movement_input` refuse those.
        scroll.settling &= (is_moving || is_casting) && !goals.has_goal();
        let acting = (is_moving || is_casting) && !scroll.settling;
        let broken_recall = matches!(scroll.kind, ReturnKind::Recall { start_hp }
            if acting || health.current_health < start_hp);
        let interrupted = cargo || is_dead || health.is_dead() || broken_recall;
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
        if is_moving {
            goals.reset();
            state_queue.clear();
            use crate::agent::state::{AgentState, Transition};
            state_queue.push(Transition::force(AgentState::Idle));
        }
        if now >= scroll.expires_at {
            collector.send_update(Update::update_all(
                entity,
                EntityUpdateState {
                    unique_id: game_entity.unique_id,
                    update: UpdatedState::Scroll(0),
                },
            ));
            if matches!(scroll.kind, ReturnKind::Town) {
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
    mut writes: ResMut<ProgressionWrites>,
    time: Res<Time>,
) {
    for (entity, player, mut buffs) in &mut players {
        if let Some(buff) = buffs.take_expired_speed_drug(time.elapsed()) {
            collector.send_update(Update::update_all(
                entity,
                SingleBuffRemoved { count: 1, token: buff.token },
            ));
            clear_persisted_speed_drug(&mut writes, &tasks, &pool, player);
        }
    }
}

/// Everybody in sight gets the start and the end. A client that comes later
/// reads the active flower from the spawn data.
pub(super) fn start_flower_buff(
    buffs: &mut Buffed,
    flower: FlowerBuff,
    entity: Entity,
    unique_id: u32,
    duration_ms: u32,
    collector: &SynchronizationCollector,
) {
    let added = TimedItemBuffAdded {
        entity: unique_id,
        skill_id: flower.skill_id,
        token: flower.token,
        timer_mode: 0,
        remaining_ms: duration_ms,
    };
    if let Some(previous) = buffs.flower_buff.replace(flower) {
        collector.send_update(Update::update_all(entity, SingleBuffRemoved { count: 1, token: previous.token }));
    }
    collector.send_update(Update::update_all(entity, added));
}

pub(crate) fn expire_flower_buffs(
    mut players: Query<(Entity, &mut Buffed)>,
    collector: Res<SynchronizationCollector>,
    time: Res<Time>,
) {
    for (entity, mut buffs) in &mut players {
        if let Some(buff) = buffs.take_expired_flower_buff(time.elapsed()) {
            collector.send_update(Update::update_all(
                entity,
                SingleBuffRemoved { count: 1, token: buff.token },
            ));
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

    #[test]
    fn reverse_map_notice_uses_the_active_destinations_minimum() {
        use silkroad_protocol::chat::{ChatSource, ChatUpdate};

        let mut dest: silkroad_data::teleport::OptionalTeleportLocation =
            "1\t41\t0\tSN_ZONE_21836_16\t23603\t1030\t80\t512\t1\t-1\t1\t95\t999".parse().unwrap();
        let (connection, peer) = skrillax_server::Connection::detached();
        let client = Client(connection);
        for level in [90, 94] {
            assert!(reject_low_reverse_level(&client, &dest, level));
            assert!(matches!(peer.sent().unwrap().into_packet::<ItemUseResponse>(),
                Ok(ItemUseResponse::Failure { error_code: LEVEL_TOO_LOW })));
            let notice = peer.sent().unwrap().into_packet::<ChatUpdate>().ok().unwrap();
            assert!(matches!(notice.source, ChatSource::Notice));
            assert_eq!(notice.message, format!(
                "Reverse Return requires level 95 for this destination. You are level {level}. Your scroll was not used."));
        }
        assert!(!reject_low_reverse_level(&client, &dest, 95));
        assert!(dest.available(95));
        dest.active = false;
        assert!(!reject_low_reverse_level(&client, &dest, 90));
        dest.active = true;
        dest.name_key = "xxx".into();
        assert!(!reject_low_reverse_level(&client, &dest, 90));
        assert!(peer.sent().is_none());
    }

    #[test]
    fn rejected_reverse_scroll_preserves_the_stack() {
        let (mut inventory, slot) = inventory_with(ObjectConsumable::Scroll(ObjectConsumableScroll::Reverse));
        let word = inventory.get_item_at(slot).unwrap().reference.common.type_id.to_packed_le_bytes();
        assert!(take_usable_item(&mut inventory, &use_request(slot, word), 90, None, None,
            &ActiveStatusEffects::default()).is_err());
        assert_eq!(inventory.get_item_at(slot).unwrap().stack_size(), 2);
        assert!(inventory.changes().is_empty());
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn mall_combat_items_packed() {
        let items = crate::world::packed_test_items();
        let skills = crate::world::packed_test_skills();
        let mut count = 0;
        for item in items.iter().filter(|r| {
            let suffix = r.code().strip_prefix("ITEM_PRE_MALL_").or_else(|| r.code().strip_prefix("ITEM_MALL_"));
            suffix.is_some_and(|s| s.starts_with("DAMAGE_") ||
                matches!(s, "HP_INC_1000_POTION" | "HP_INC_2000_POTION" | "MP_INC_1000_POTION" | "MP_INC_2000_POTION"))
        }) {
            // The pack also contains two _A event copies outside the storefront.
            if item.code().ends_with("_SCROLL_A") { continue; }
            let skill = skills.find_code(item.linked_skill.as_deref().unwrap()).unwrap();
            if !matches!(skill.ref_id, 3109 | 3110 | 32880..=32887) { continue; }
            let mut status = ActiveStatusEffects::default();
            assert!(mall_buff(skill, &status).is_ok(), "{}", item.code());
            let buff = super::super::status::build_skill_buff(skill, 1, 0, 0);
            assert_eq!(buff.remaining_ms, 1_800_000);
            let pct = if item.code().contains("_20P") { 20.0 } else { 10.0 };
            let flat = if item.code().contains("_1000_") { 1000 } else { 2000 };
            if item.code().contains("HP_INC") { assert_eq!(buff.bonus_hp, flat); }
            if item.code().contains("MP_INC") { assert_eq!(buff.bonus_mp, flat); }
            if item.code().contains("DAMAGE_INC") { assert_eq!(buff.mods.phy_atk_pct, pct); }
            if item.code().contains("ABS_") { assert_eq!(buff.mods.absorb_magical_pct, pct); }
            status.add_or_replace_buff(buff);
            assert!(mall_buff(skill, &status).is_err());
            assert!(status.tick_buffs(1_799_999).is_empty());
            assert_eq!(status.tick_buffs(1).len(), 1);
            assert!(mall_buff(skill, &status).is_ok());
            count += 1;
        }
        assert_eq!(count, 20);
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn the_essences_of_mount_roc_work() {
        let items = crate::world::packed_test_items();
        let skills = crate::world::packed_test_skills();
        let item = |id| items.find_id(id).unwrap();
        // Recovery: all HP and MP at once, by the ordinary potions.
        assert!(matches!(ObjectType::from_type_id(&item(24168).common.type_id),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Recovery(ObjectConsumableRecovery::Vigor))))));
        // Resurrection: the scroll that gives back half of the lost experience.
        assert!(item(24170).common.type_id == silkroad_definitions::type_id::TypeId(3, 3, 13, 6));
        assert_eq!(item(24170).params[2], 50);
        let skill = skills.find_code(item(24169).linked_skill.as_deref().unwrap()).unwrap();
        assert_eq!(skill.ref_id, COMBAT_ESSENCE);
        let mut status = ActiveStatusEffects::default();
        assert!(mall_buff(skill, &status).is_ok());
        let buff = super::super::status::build_skill_buff(skill, 1, 0, 0);
        assert_eq!((buff.remaining_ms, buff.mods.hit_rate_flat, buff.mods.parry_rate_flat), (3_600_000, 30.0, 30.0));
        status.add_or_replace_buff(buff);
        assert!(mall_buff(skill, &status).is_err());
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_quest_buff_scrolls_work_and_do_not_replace_each_other() {
        let items = crate::world::packed_test_items();
        let skills = crate::world::packed_test_skills();
        let skill = |id| skills.find_code(items.find_id(id).unwrap().linked_skill.as_deref().unwrap()).unwrap();
        let running = |id| {
            let mut status = ActiveStatusEffects::default();
            status.add_or_replace_buff(super::super::status::build_skill_buff(skill(id), 1, 1000, 2000));
            status
        };
        for (id, hours, hit, parry, hp, mp) in [
            (5915, 2, 20.0, 0.0, 0, 0), (5942, 3, 0.0, 0.0, 200, 400), (6098, 1, 0.0, 30.0, 0, 0),
            (6099, 1, 30.0, 0.0, 0, 0), (6101, 1, 30.0, 30.0, 0, 0),
        ] {
            assert!(mall_buff(skill(id), &ActiveStatusEffects::default()).is_ok(), "{id}");
            let status = running(id);
            let buff = &status.buffs[0];
            assert_eq!((buff.remaining_ms, buff.mods.hit_rate_flat, buff.mods.parry_rate_flat), (hours * 3_600_000, hit, parry), "{id}");
            assert_eq!((buff.bonus_hp, buff.bonus_mp), (hp, mp), "{id}");
            for next in [5915, 5942, 6098, 6099, 6101, 24169] {
                let both = [hit > 0.0, parry > 0.0, hp > 0];
                let raises = |id| match id { 5915 | 6099 => [true, false, false], 6098 => [false, true, false], 5942 => [false, false, true], _ => [true, true, false] };
                let overlap = both.iter().zip(raises(next)).any(|(a, b)| *a && b);
                assert_eq!(mall_buff(skill(next), &status).is_err(), overlap, "{id} then {next}");
            }
        }
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_event_and_quest_scrolls_apply_what_their_text_promises() {
        let items = crate::world::packed_test_items();
        let skills = crate::world::packed_test_skills();
        let skill = |id| skills.find_code(items.find_id(id).unwrap().linked_skill.as_deref().unwrap()).unwrap();
        let start = |id| super::super::status::build_skill_buff(skill(id), 1, 1000, 2000);
        let own = silkroad_game_base::Stats::new_preallocated(100, 90);
        // Item, minutes, STR, INT, HP, MP, hit rate, parry rate, damage and absorption in percent.
        for (id, minutes, expected) in [
            (6102, 30, [0, 0, 500, 0, 0, 0, 0, 0]), (6103, 30, [0, 0, 0, 500, 0, 0, 0, 0]),
            (24330, 60, [5, 0, 0, 0, 0, 0, 0, 0]), (24331, 60, [0, 5, 0, 0, 0, 0, 0, 0]),
            (24619, 30, [0, 0, 0, 0, 0, 0, 1, 0]), (24620, 30, [0, 0, 0, 0, 0, 0, 0, 1]),
            (24621, 30, [3, 0, 0, 0, 0, 0, 0, 0]), (24622, 30, [0, 3, 0, 0, 0, 0, 0, 0]),
            (41445, 60, [0, 0, 0, 0, 100, 0, 0, 0]), (41446, 60, [0, 0, 0, 0, 0, 100, 0, 0]),
        ] {
            let (mut bag, slot) = inventory_with(ObjectConsumable::ItemMall(ObjectConsumableItemMall::Buff));
            bag.set_item(slot, Item { reference: items.find_id(id).unwrap(), ..*bag.get_item_at(slot).unwrap() }).unwrap();
            let level = bag.get_item_at(slot).unwrap().reference.required_level.map_or(1, |level| level.get());
            assert_eq!(items.find_id(id).unwrap().common.type_id.to_packed_le_bytes(), [0x30, 0x0c, 13, 1], "{id}");
            assert!(mall_buff(skill(id), &ActiveStatusEffects::default()).is_ok() && level <= 140, "{id}");
            let mut status = ActiveStatusEffects::default();
            status.add_or_replace_buff(start(id));
            let buff = &status.buffs[0];
            let gear = status.blessed(Default::default(), own);
            let found = [gear.strength.into(), gear.intelligence.into(), buff.bonus_hp, buff.bonus_mp,
                buff.mods.hit_rate_flat as u32, buff.mods.parry_rate_flat as u32,
                buff.mods.phy_atk_pct as u32, buff.mods.absorb_physical_pct as u32];
            assert_eq!((buff.remaining_ms, found), (minutes * 60_000, expected), "{id}");
            assert!(matches!(mall_buff(skill(id), &status), Err(NOT_NOW)), "{id} twice");
        }
        // The same value from another scroll waits, another value does not.
        for (first, next, refused) in [(24330, 24621, true), (24330, 24331, false), (24622, 24331, true),
            (6099, 41445, true), (41446, 6101, true), (41445, 41446, false), (6102, 5942, true), (6102, 6103, false)] {
            let mut status = ActiveStatusEffects::default();
            status.add_or_replace_buff(start(first));
            assert_eq!(mall_buff(skill(next), &status).is_err(), refused, "{first} then {next}");
        }
        assert!(items.find_id(10526).unwrap().is_repair_hammer());
    }

    fn use_request(slot: MainInventorySlot, type_id: [u8; 4]) -> ItemUseRequest {
        ItemUseRequest { slot: slot.as_raw() | 0x80, type_id, extra: Vec::new() }
    }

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
            can_trade: true,
            can_store: true,
            storage_unit_price: 0,
            standard_exchange_flags: true,
            max_stack_size: 20,
            durability_range: [0; 2],
            range: None,
            required_level: None,
            equip_requirements: Default::default(),
            biological_type: RefBiologicalType::Both,
            params: [25, 0, 0, 0],
            linked_skill: None,
            extra_params: [0; 4],
            stone_option: None,
            socket_skills: None,
            processing: None,
            combat: Default::default(),
        }));
        let mut inventory = Inventory::new(49);
        let slot = MainInventorySlot::Bag(BagSlot::new(0).unwrap());
        inventory
            .set_item(
                slot,
                Item {
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    reference,
                    variance: None,
                    type_data: ItemTypeData::Consumable { amount: 2 },
                },
            )
            .unwrap();
        inventory.changes();
        (inventory, slot)
    }

    #[test]
    fn the_flags_of_an_item_word_do_not_count_and_go_back() {
        let transport = silkroad_definitions::TypeId(3, 3, 3, 2).to_packed_le_bytes();
        let flagged = [transport[0] | 0xf, transport[1], transport[2], transport[3]];
        let request = ItemUseRequest { slot: 20, type_id: flagged, extra: Vec::new() };
        assert!(names_item(&request, 20, transport));
        assert!(!names_item(&request, 21, transport));
        assert!(!names_item(&request, 20, REPAIR_HAMMER_TYPE));
        assert!(!concerns_hammer(&request, transport));
        assert!(concerns_hammer(&request, REPAIR_HAMMER_TYPE));
        let (_, hammer) = hammer_case("ITEM_MALL_REPAIR_HAMMER");
        assert_ne!(hammer.type_id, REPAIR_HAMMER_TYPE);
        assert!(concerns_hammer(&hammer, transport));
        // The word of a hammer never uses up the potion that took its slot.
        let (mut inv, slot) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::HP));
        let stale = use_request(slot, hammer.type_id);
        assert!(matches!(take_usable_item(&mut inv, &stale, 110, None, None, &ActiveStatusEffects::default()), Err(INVALID_ITEM)));
        assert!(inv.changes().is_empty());
        assert_eq!(answered_word(&request, transport), flagged);
        assert_eq!(answered_word(&request, REPAIR_HAMMER_TYPE), REPAIR_HAMMER_TYPE);
    }

    #[test]
    fn exhausted_mp_stack_selects_only_the_first_identical_reserve_without_spending_it() {
        let (mut bag, first) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::MP));
        let potion = *bag.get_item_at(first).unwrap();
        let slot = |n| MainInventorySlot::Bag(BagSlot::new(n).unwrap());
        let mut other = potion;
        let mut reference = potion.reference.clone();
        reference.common.ref_id += 1;
        other.reference = Box::leak(Box::new(reference));
        bag.set_item(slot(1), other).unwrap();
        bag.take_from_slot(first, 2).unwrap();
        assert!(refill_potion(&mut bag, first.into(), &potion).is_none());
        bag.set_item(slot(9), potion).unwrap();
        bag.set_item(slot(4), potion).unwrap();
        bag.changes();
        assert!(refill_potion(&mut bag, first.into(), &potion).is_some());
        assert_eq!(bag.get_item_at(first).unwrap().stack_size(), 2);
        assert!(bag.get_item_at(slot(4)).is_none());
        assert_eq!(bag.get_item_at(slot(9)).unwrap().stack_size(), 2);
        assert_eq!(bag.get_item_at(slot(1)).unwrap().reference.common.ref_id, other.reference.common.ref_id);
        bag.changes();
        assert!(refill_potion(&mut bag, first.into(), &potion).is_none());
        assert!(bag.changes().is_empty());
    }

    #[test]
    fn berserk_refill_checks_the_real_stack_before_preparing_a_dose() {
        let (bag, slot) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::Berserk));
        let mut item = *bag.get_item_at(slot).unwrap();
        let mut reference = item.reference.clone();
        reference.common.ref_id = 24778;
        reference.common.id = "ITEM_EVENT_HWAN_POTION".into();
        reference.params = [5, -1, -1, -1];
        reference.required_level = std::num::NonZeroU8::new(20);
        item.reference = Box::leak(Box::new(reference));
        let mut inventory = PlayerInventory::for_test(49);
        let request = use_request(slot, [0x31, 12, 1, 8]);
        let plan = |inv: &PlayerInventory, level, points| {
            checkout::Draft::berserk_refill(inv, GoldPouch::new(0), &request, level, points, (1, 1000))
        };
        for amount in [0, 21, 1] {
            item.type_data = ItemTypeData::Consumable { amount };
            inventory.set_item(slot, item).unwrap();
            inventory.changes();
            assert!(plan(&inventory, 19, 0).is_err());
            assert!(plan(&inventory, 20, 5).is_err());
            let result = plan(&inventory, 20, 4);
            if amount == 1 {
                let (draft, receipt) = result.unwrap();
                assert!(draft.inventory.get_item_at(slot).is_none());
                assert!(matches!(receipt, checkout::Receipt::Berserk {
                    used: ItemUseResponse::Success { slot: 17, remaining_amount: 0, type_id: [0x31, 12, 1, 8] }, ..
                }));
            } else {
                assert!(result.is_err());
            }
            assert_eq!(inventory.get_item_at(slot).unwrap().stack_size(), amount);
            assert!(inventory.changes().is_empty());
        }
    }

    fn hammer_case(code: &str) -> (Inventory, ItemUseRequest) {
        let (mut inv, slot) = inventory_with(ObjectConsumable::ItemMall(ObjectConsumableItemMall::Repair));
        let mut hammer = *inv.get_item_at(slot).unwrap();
        let mut reference = hammer.reference.clone();
        reference.common.id = code.into();
        reference.common.ref_id = 3784;
        hammer.reference = Box::leak(Box::new(reference));
        inv.set_item(slot, hammer).unwrap();
        // The low four bits are flags. The hammer is a cash item.
        let [first, a, b, c] = REPAIR_HAMMER_TYPE;
        (inv, use_request(slot, [first | 1, a, b, c]))
    }

    fn add_worn_gear(inv: &mut Inventory, raw: u8, durability: u32, variance: u64) {
        let mut gear = inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap().reference.clone();
        gear.common.ref_id = 10775;
        gear.common.id = "ITEM_TEST_SWORD".into();
        gear.common.type_id = silkroad_definitions::type_id::TypeId(3, 1, 6, 2);
        gear.repair_cost = 100;
        gear.durability_range = [60, 91];
        inv.set_item(inv.slot_from_raw(raw).unwrap(), Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: Box::leak(Box::new(gear)),
            type_data: ItemTypeData::Equipment { upgrade_level: 3, durability: Some(durability) },
            variance: Some(variance),
        }).unwrap();
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn alchemy_honor_repairs_spend_one_limit_only_on_restoration() {
        use crate::game::alchemy::stones;
        stones::load_test_catalog();
        let data = crate::world::packed_test_items();
        let gear = data.find_id(19611).unwrap();
        let stone = data.find_id(19641).unwrap();
        let (mut inv, request) = hammer_case("ITEM_MALL_REPAIR_HAMMER");
        let slot = inv.slot_from_raw(18).unwrap();
        let mut item = Item {
            reference: gear,
            variance: None,
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            type_data: ItemTypeData::Equipment { upgrade_level: 3, durability: Some(1) },
        };
        // The packed zero limit stays on the weapon after its final repair.
        let exhausted = (1u64 << 32) | 241;
        item.magic[0] = exhausted;
        inv.set_item(slot, item).unwrap();
        assert!(repair_quote(&inv, Some(18)).is_err());
        assert!(take_repair_hammer(&mut inv, &request, 110).is_err());
        for _ in 0..2 {
            let result = stones::apply_with_catalyst(gear, 0, item.magic_options(), stone, 0, None, &mut rand::rng()).unwrap();
            item.set_magic(&result.magic);
        }
        inv.set_item(slot, item).unwrap();
        assert!(repair_quote(&inv, Some(18)).unwrap().0 > 0);
        assert_eq!(inv.get_item_at(slot).unwrap().magic[0] >> 32, 3);
        assert_eq!(take_repair_hammer(&mut inv, &request, 110).unwrap().1, 1);
        assert_eq!(inv.get_item_at(slot).unwrap().magic[0] >> 32, 2);
        assert!(take_repair_hammer(&mut inv, &request, 110).is_err());
        assert!(inv.set_durability(slot, 1));
        let (_, updates) = repair_quote(&inv, Some(18)).unwrap();
        restore_durability(&mut inv, &updates);
        assert_eq!(inv.get_item_at(slot).unwrap().magic_options(), &[exhausted]);
        assert!(inv.set_durability(slot, 1));
        assert!(repair_quote(&inv, Some(18)).is_err());
        assert!(take_repair_hammer(&mut inv, &request, 110).is_err());
        assert_eq!(inv.get_item_at(slot).unwrap().magic_options(), &[exhausted]);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn honor_repair_all_selects_the_quoted_blades_even_when_totals_match() {
        use super::merchant::tests::request;
        crate::game::alchemy::stones::load_test_catalog();
        let data = crate::world::packed_test_items();
        let mut inv = Inventory::new(49);
        let last = (2u64 << 32) | 241;
        let exhausted = (1u64 << 32) | 241;
        for (raw, option) in [(36, last), (37, 0), (38, exhausted)] {
            let mut magic = [0; 11];
            magic[0] = option;
            let slot = inv.slot_from_raw(raw).unwrap();
            inv.set_item(slot, Item {
                reference: data.find_id(23388).unwrap(),
                variance: Some(0),
                magic,
                advanced: 0,
                sockets: [-1; 3],
                type_data: ItemTypeData::Equipment { upgrade_level: 2, durability: Some(7) },
            }).unwrap();
        }
        inv.changes();
        let mut short = GoldPouch::new(6_357);
        assert_eq!(repair(&mut inv, &mut short, 95, request(None)).unwrap_err(), 0x180f);
        assert_eq!(short.amount(), 6_357);
        assert!(inv.changes().is_empty());
        let mut gold = GoldPouch::new(100_000);
        let (cost, updates) = repair(&mut inv, &mut gold, 95, request(None)).unwrap();
        assert_eq!((cost, gold.amount()), (6_358, 93_642));
        assert_eq!(updates.iter().map(|u| u.slot).collect::<Vec<_>>(), [36, 37]);
        for (raw, durability, option) in [(36, 78, exhausted), (37, 78, 0), (38, 7, exhausted)] {
            let item = inv.get_item_at(inv.slot_from_raw(raw).unwrap()).unwrap();
            assert_eq!((item.durability(), item.magic[0]), (durability, option));
        }
        inv.changes();
        assert!(repair(&mut inv, &mut gold, 95, request(Some(38))).is_err());
        assert!(repair(&mut inv, &mut gold, 95, request(None)).unwrap().1.is_empty());
        assert!(inv.changes().is_empty());
        assert_eq!(gold.amount(), 93_642);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn repair_penalty_matches_the_displayed_price_and_full_condition() {
        use super::merchant::tests::request;
        crate::game::alchemy::stones::load_test_catalog();
        let mut inv = Inventory::new(49);
        let slot = inv.slot_from_raw(35).unwrap();
        let mut sword = Item {
            reference: crate::world::packed_test_items().find_id(10775).unwrap(),
            variance: Some(0),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            type_data: ItemTypeData::Equipment { upgrade_level: 2, durability: Some(7) },
        };
        sword.set_magic(&[(15u64 << 32) | 1]);
        inv.set_item(slot, sword).unwrap();
        inv.changes();
        let mut short = GoldPouch::new(162);
        assert_eq!(repair(&mut inv, &mut short, 95, request(None)).unwrap_err(), 0x180f);
        assert_eq!(short.amount(), 162);
        assert!(inv.changes().is_empty());

        let mut gold = GoldPouch::new(9_832);
        let (cost, updates) = repair(&mut inv, &mut gold, 95, request(Some(35))).unwrap();
        assert_eq!((cost, gold.amount()), (163, 9_669));
        assert_eq!(updates.len(), 1);
        assert_eq!((updates[0].slot, updates[0].durability), (35, 40));
        let full = inv.get_item_at(slot).unwrap();
        assert_eq!(full.durability(), 40);
        assert_eq!(full.magic_options(), sword.magic_options());
        assert!(repair(&mut inv, &mut gold, 95, request(None)).unwrap().1.is_empty());
        assert_eq!(gold.amount(), 9_669);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn repair_invalid_skips_payment_and_restoration_even_in_mixed_bags() {
        crate::game::alchemy::stones::load_test_catalog();
        let (mut inv, hammer) = hammer_case("ITEM_MALL_REPAIR_HAMMER");
        let restricted = inv.slot_from_raw(34).unwrap();
        let normal = inv.slot_from_raw(35).unwrap();
        let sword = Item {
            reference: crate::world::packed_test_items().find_id(10775).unwrap(),
            variance: Some(0),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            type_data: ItemTypeData::Equipment { upgrade_level: 2, durability: Some(7) },
        };
        let mut flagged = sword;
        flagged.set_magic(&[(1u64 << 32) | 65]);
        assert_eq!(flagged.max_durability(), 235);
        inv.set_item(restricted, flagged).unwrap();
        inv.set_item(normal, sword).unwrap();
        inv.changes();
        let mut gold = GoldPouch::new(10_000);
        let single = ItemRepairRequest { npc_unique_id: 42, repair_type: 0x81, slot: Some(34) };
        assert!(repair(&mut inv, &mut gold, 95, single).is_err());
        assert!(inv.changes().is_empty());

        let all = || ItemRepairRequest { npc_unique_id: 42, repair_type: 0x82, slot: None };
        let (cost, updates) = repair(&mut inv, &mut gold, 95, all()).unwrap();
        assert_eq!((cost, gold.amount()), (168, 9_832));
        assert_eq!(updates.len(), 1);
        assert_eq!((updates[0].slot, updates[0].durability), (35, 47));
        assert_eq!(inv.get_item_at(normal).unwrap().durability(), 47);
        assert_eq!(inv.changes().len(), 1);
        assert!(repair(&mut inv, &mut gold, 95, all()).unwrap().1.is_empty());
        assert_eq!(gold.amount(), 9_832);
        assert!(matches!(take_repair_hammer(&mut inv, &hammer, 95), Err(NOTHING_TO_REPAIR)));
        assert!(inv.changes().is_empty());

        assert!(inv.set_durability(normal, 0));
        assert!(inv.set_durability(restricted, 0));
        let (updates, remaining) = take_repair_hammer(&mut inv, &hammer, 95).unwrap();
        assert_eq!((updates.len(), updates[0].slot, remaining), (1, 35, 1));
        let broken = inv.get_item_at(restricted).unwrap();
        assert!(broken.broken());
        assert_eq!(broken.magic_options(), flagged.magic_options());
    }

    #[test]
    fn portable_repair_restores_equipped_and_bag_rolls_once() {
        let (mut inv, request) = hammer_case("ITEM_MALL_REPAIR_HAMMER");
        add_worn_gear(&mut inv, 6, 0, 31);
        add_worn_gear(&mut inv, 18, 57, 0);
        add_worn_gear(&mut inv, 19, 61, 1);
        add_worn_gear(&mut inv, 9, 1, 0);
        for (raw, family) in [(20, 5), (21, 12)] {
            let mut jewelry = *inv.weapon().unwrap();
            let mut reference = jewelry.reference.clone();
            reference.common.type_id = silkroad_definitions::type_id::TypeId(3, 1, family, 1);
            jewelry.reference = Box::leak(Box::new(reference));
            inv.set_item(inv.slot_from_raw(raw).unwrap(), jewelry).unwrap();
        }
        inv.changes();
        let (updates, remaining) = take_repair_hammer(&mut inv, &request, 1).unwrap();
        assert_eq!(remaining, 1);
        assert_eq!(updates.iter().map(|u| (u.slot, u.durability)).collect::<Vec<_>>(), [(6, 91), (18, 60)]);
        assert_eq!(inv.changes().len(), 3);
        for (slot, durability) in [(6, 91), (18, 60), (19, 61), (9, 1)] {
            let item = inv.get_item_at(inv.slot_from_raw(slot).unwrap()).unwrap();
            assert_eq!(item.durability(), durability);
            assert_eq!(item.type_data.upgrade_level(), Some(3));
        }
        assert!(matches!(take_repair_hammer(&mut inv, &request, 1), Err(NOTHING_TO_REPAIR)));
        assert_eq!(inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap().stack_size(), 1);
        assert!(inv.changes().is_empty());
    }

    #[test]
    fn portable_repair_is_valid_for_bag_only_and_rejects_stale_or_unrelated_uses() {
        for code in ["ITEM_EVENT_REPAIR_HAMMER", "ITEM_PRE_MALL_REPAIR_HAMMER", "ITEM_EVENT_REPAIR_HAMMER_SUPPORT",
            "ITEM_QNO_TQ_FINDTHIEF_2_02"] {
            let (mut inv, mut req) = hammer_case(code);
            assert!(matches!(take_repair_hammer(&mut inv, &req, 1), Err(NOTHING_TO_REPAIR)));
            add_worn_gear(&mut inv, 18, 2, 31);
            req.extra.push(1);
            assert!(matches!(take_repair_hammer(&mut inv, &req, 1), Err(INVALID_ITEM)));
            req.extra.clear();
            req.type_id = [0x30, 0x0c, 1, 1];
            assert!(matches!(take_repair_hammer(&mut inv, &req, 1), Err(INVALID_ITEM)));
            assert!(inv.changes().is_empty());
            // The low four bits are flags and not part of the type.
            req.type_id = [0x3c, 0x0c, 13, 7];
            req.slot = 17;
            assert_eq!(take_repair_hammer(&mut inv, &req, 1).unwrap().1, 1);
        }
        let (mut quest, req) = hammer_case("ITEM_QNO_EU_IVY_1_02");
        let (mut kit, slot) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::Repair));
        let (mut potion, _) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::HP));
        add_worn_gear(&mut quest, 6, 0, 0);
        assert!(matches!(take_repair_hammer(&mut quest, &req, 1), Err(INVALID_ITEM)));
        assert!(matches!(take_repair_hammer(&mut potion, &req, 1), Err(INVALID_ITEM)));
        assert!(matches!(take_usable_item(&mut potion, &req, 1, None, None, &ActiveStatusEffects::default()), Err(INVALID_ITEM)));
        add_worn_gear(&mut kit, 6, 0, 0);
        let use_kit = use_request(slot, [0x30, 0x0c, 1, 10]);
        assert!(matches!(take_usable_item(&mut kit, &use_kit, 1, None, None, &ActiveStatusEffects::default()), Err(INVALID_ITEM)));
        assert!(kit.changes().is_empty() && quest.changes().is_empty() && potion.changes().is_empty());
    }

    #[tokio::test]
    #[ignore = "requires local Postgres, uses temporary tables only"]
    async fn bag_full_stack_swap_commits_both_cells_or_neither() -> Result<(), sqlx::Error> {
        use crate::comp::inventory::save_inventory;
        use crate::game::equipment::{move_player_item, Wearer};
        let (mut bag, from) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::HP));
        let to = bag.slot_from_raw(18).unwrap();
        let stack = *bag.get_item_at(from).unwrap();
        bag.put_item_at(from, stack).unwrap();
        bag.put_item_at(to, Item { type_data: ItemTypeData::Consumable { amount: 20 }, ..stack }).unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            }))
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
        sqlx::raw_sql("CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot),
            CONSTRAINT reject_swap CHECK (slot <> 17 OR amount <> 20))")
            .execute(&pool).await?;
        save_inventory(&pool, 1, &bag.changes(), None).await?;
        let state = || sqlx::query_as::<_, (i16, i16)>(
            "SELECT slot, amount FROM pg_temp.character_items ORDER BY slot").fetch_all(&pool);
        let wearer = Wearer::from_model(40, silkroad_game_base::Race::Chinese, "CHAR_CH_MAN_TEST", None);
        assert!(move_player_item(&mut bag, wearer, from, to, 1).is_err());
        assert!(bag.changes().is_empty());
        assert_eq!(move_player_item(&mut bag, wearer, from, to, 2).unwrap(), 2);
        let changes = bag.changes();
        let error = save_inventory(&pool, 1, &changes, None).await.unwrap_err();
        assert_eq!(error.as_database_error().unwrap().constraint(), Some("reject_swap"));
        assert_eq!(state().await?, [(17, 2), (18, 20)]);
        sqlx::query("ALTER TABLE pg_temp.character_items DROP CONSTRAINT reject_swap").execute(&pool).await?;
        save_inventory(&pool, 1, &changes, None).await?;
        assert_eq!(state().await?, [(17, 20), (18, 2)]);
        assert_eq!(move_player_item(&mut bag, wearer, from, to, 20).unwrap(), 18);
        save_inventory(&pool, 1, &bag.changes(), None).await?;
        assert_eq!(state().await?, [(17, 2), (18, 20)]);
        Ok(())
    }

    #[test]
    fn splits_and_drops_unlock_the_bag_only_when_the_result_is_known() {
        let (preview, from) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::HP));
        let item = Item { type_data: ItemTypeData::Consumable { amount: 10 }, ..*preview.get_item_at(from).unwrap() };
        for outcome in [WriteOutcome::Stored, WriteOutcome::Rejected, WriteOutcome::Uncertain] {
            let bag = || {
                let mut bag = PlayerInventory::for_test(49);
                bag.put_item_at(from, item).unwrap();
                bag.take_final_slots();
                bag.quest_pending = true;
                bag
            };
            let known = outcome != WriteOutcome::Uncertain;
            let stored = outcome == WriteOutcome::Stored;

            let mut inv = bag();
            let to = inv.slot_from_raw(19).unwrap();
            let mut next = inv.preview();
            next.move_item(from, to, 3).unwrap();
            let (_, result) = tokio::sync::oneshot::channel();
            let split = stack_split::Split { source: 17, target: 19, amount: 3 };
            let mut pending = stack_split::Pending::new(Entity::PLACEHOLDER, 1, split, next, result);
            assert_eq!(pending.poll(), Some(WriteOutcome::Uncertain), "a lost reply is not a failure");
            let reply = pending.settle(&mut inv, outcome);
            assert_eq!((reply.is_some(), inv.busy()), (known, !known));
            assert_eq!(matches!(reply, Some(InventoryOperationResult::Success(_))), stored);
            assert_eq!(inv.get_item_at(to).map(Item::stack_size), stored.then_some(3));
            assert!(inv.take_final_slots().is_empty(), "nothing is saved a second time");

            let mut inv = bag();
            let reply = public_drop::settle(&mut inv, from, outcome);
            assert_eq!((reply.is_some(), inv.busy()), (known, !known));
            assert_eq!(inv.get_item_at(from).is_none(), stored);
            assert!(inv.take_final_slots().is_empty());
        }
    }

    #[tokio::test]
    #[ignore = "requires local Postgres, uses temporary tables only"]
    async fn stack_split_database_rejects_stale_source_and_occupied_target() -> Result<(), sqlx::Error> {
        let (mut bag, from) = inventory_with(ObjectConsumable::Recovery(ObjectConsumableRecovery::HP));
        let mut item = *bag.get_item_at(from).unwrap();
        item.variance = Some(42);
        item.type_data = ItemTypeData::Consumable { amount: 10 };
        bag.put_item_at(from, item).unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            }))
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
        sqlx::raw_sql("CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot))")
            .execute(&pool).await?;
        crate::comp::inventory::save_inventory(&pool, 1, &bag.changes(), None).await?;
        sqlx::query("INSERT INTO pg_temp.character_items VALUES (1,18,5,0,0,1,NULL)").execute(&pool).await?;
        let state = || sqlx::query_as::<_, (i16, i32, i16, i64)>(
            "SELECT slot, item_obj_id, amount, variance FROM pg_temp.character_items ORDER BY slot").fetch_all(&pool);
        let split = stack_split::Split { source: 17, target: 19, amount: 3 };
        let occupied = stack_split::Split { target: 18, ..split };
        assert_eq!(occupied.commit(&pool, 1, item).await, WriteOutcome::Rejected);
        assert_eq!(split.commit(&pool, 1, Item { variance: None, ..item }).await, WriteOutcome::Rejected);
        assert_eq!(state().await?, [(17, 1, 10, 42), (18, 5, 1, 0)]);
        assert_eq!(split.commit(&pool, 1, item).await, WriteOutcome::Stored);
        let stale = stack_split::Split { target: 20, ..split };
        assert_eq!(stale.commit(&pool, 1, item).await, WriteOutcome::Rejected);
        assert_eq!(state().await?, [(17, 1, 7, 42), (18, 5, 1, 0), (19, 1, 3, 42)]);
        Ok(())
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
        assert_eq!(public_drop::commit(&pool, 1, raw, stale).await, WriteOutcome::Rejected);
        assert_eq!(public_drop::commit(&pool, 1, raw, item).await, WriteOutcome::Stored);
        assert_eq!(public_drop::commit(&pool, 1, raw, item).await, WriteOutcome::Rejected);
        let mut recipient = Inventory::new(49);
        recipient.add_pickup(item).unwrap().for_each(drop);
        save_inventory(&pool, 2, &recipient.changes(), None).await?;
        let rows: Vec<(i32, i16)> = sqlx::query_as("SELECT character_id, amount FROM pg_temp.character_items")
            .fetch_all(&pool).await?;
        assert_eq!(rows, [(2, 2)]);

        // Legacy grants can store zero for a consumable with no durability field.
        sqlx::query("UPDATE pg_temp.character_items SET durability=0 WHERE character_id=2")
            .execute(&pool).await?;
        assert_eq!(public_drop::commit(&pool, 2, raw, item).await, WriteOutcome::Stored);

        let broken = merchant::tests::weapon(0);
        let full = Item {
            type_data: ItemTypeData::Equipment { upgrade_level: 7, durability: None },
            ..broken
        };
        for (saved, stale) in [(full, broken), (broken, full), (broken, merchant::tests::weapon(1))] {
            let mut bag = Inventory::new(49);
            bag.add_pickup(saved).unwrap().for_each(drop);
            save_inventory(&pool, 1, &bag.changes(), None).await?;
            assert_eq!(public_drop::commit(&pool, 1, raw, stale).await, WriteOutcome::Rejected);
            assert_eq!(public_drop::commit(&pool, 1, raw, saved).await, WriteOutcome::Stored);
            assert_eq!(public_drop::commit(&pool, 1, raw, saved).await, WriteOutcome::Rejected);
        }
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
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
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
            take_usable_item(&mut inventory, &use_request(slot, [0x30, 0x0c, 3, 1]), 1, None, None, &ActiveStatusEffects::default()),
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
            take_usable_item(&mut inventory, &use_request(slot, [0x30, 0x0c, 1, 1]), 1, None, None, &ActiveStatusEffects::default()).unwrap();

        assert!(matches!(effect, ItemUseEffect::Recovery(ObjectConsumableRecovery::HP)));
        assert_eq!(taken.stack_size(), 1);
        assert_eq!(remaining, 1);
        assert_eq!(inventory.get_item_at(slot).unwrap().stack_size(), 1);
        assert_eq!(inventory.changes().len(), 1);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to the local 1.696 Media.pk2"]
    fn packed_potion_links_block_swaps_until_the_initiators_exact_deadline() {
        use silkroad_game_base::BadStatusType::{Combustion, Panic};
        let items = crate::world::packed_test_items();
        let links = [[4, 5, 6, 7, 8, 9], [11, 12, 13, 14, 15, 16], [18, 19, 20, 21, 22, 23]];
        let now = Duration::from_secs(33);
        for (index, ids) in links.iter().enumerate() {
            for &source in ids {
                let item = items.find_id(source).unwrap();
                for (eu, flat) in [(false, 1000), (true, 15000)] {
                    let mut timers = crate::game::hwan::Timers::default();
                    let mask = Panic.bit() | Combustion.bit();
                    let (family, ms, channel) = ready_item_reuse(&timers, item, eu, mask, now).unwrap();
                    let base = if source == ids[5] { 4000 } else { flat };
                    assert_eq!((ms, channel), (base + if index < 2 { 4000 } else { 0 }, 0));
                    let until = now + Duration::from_millis(ms.into());
                    timers.items.insert(family, until);
                    for (other, group) in links.iter().enumerate() {
                        for &id in group {
                            let target = items.find_id(id).unwrap();
                            let ready = |t| ready_item_reuse(&timers, target, eu, 0, t).is_some();
                            assert_eq!(ready(now), other != index);
                            assert_eq!(ready(until - Duration::from_millis(1)), other != index);
                            assert!(ready(until));
                        }
                    }
                    assert_eq!(timers.items[&family], until);
                }
            }
        }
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
