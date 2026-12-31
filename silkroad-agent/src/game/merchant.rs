//! Server-authoritative NPC purchases. Validate the complete trade, including
//! every token stack and destination, before changing the live inventory.
use super::*;
use crate::game::companions::{Companions, PetKeeper, PetSale};
use crate::world::ShopOffer;
use silkroad_data::itemdata::RefItemData;
use silkroad_protocol::inventory::InventoryOperationError as Error;
use silkroad_protocol::world::NPC_MENU_BIT_SHOP;

pub(in crate::game) fn shop_id(
    lookup: &EntityLookup,
    npcs: &Query<(&Position, &NPC, &GameEntity)>,
    player: &Position,
    uid: u32,
    (health, target, open): ShopContext<'_>,
) -> Option<u32> {
    let id = lookup.get_entity_for_id(uid)?;
    if health.is_dead() || open?.0 != id || target?.entity() != id { return None; }
    nearby_shop(npcs, player, id)
}

pub(super) fn nearby_shop(
    npcs: &Query<(&Position, &NPC, &GameEntity)>,
    player: &Position,
    id: Entity,
) -> Option<u32> {
    let (position, npc, entity) = npcs.get(id).ok()?;
    (npc.menu == NpcMenu::Shop
        && npc.option_mask & (1u64 << NPC_MENU_BIT_SHOP) != 0
        && position.gap_to(player) < MAX_SHOP_INTERACTION_DISTANCE_SQ)
        .then_some(entity.ref_id)
}

pub(crate) fn can_repair(code: &str) -> bool {
    code.ends_with("_SMITH") || code.ends_with("_ARMOR")
}

struct Purchase {
    debits: Vec<(MainInventorySlot, Option<Item>)>,
    destinations: Vec<MainInventorySlot>,
    reply_amount: u16,
    product: Item,
    price: u64,
}

fn bag_slots(inventory: &Inventory) -> impl Iterator<Item = MainInventorySlot> + '_ {
    (0..inventory.size() as u8).filter_map(|raw| match inventory.slot_from_raw(raw) {
        Ok(slot @ MainInventorySlot::Bag(_)) => Some(slot),
        _ => None,
    })
}

impl Purchase {
    fn plan(
        inventory: &Inventory,
        balance: u64,
        offer: &ShopOffer,
        reference: &'static RefItemData,
        packages: u16,
    ) -> Result<Self, Error> {
        let quantity = packages.checked_mul(offer.units).ok_or(Error::InvalidTarget)?;
        if quantity == 0
            || quantity > i16::MAX as u16
            || !reference.common.service
            || reference.ref_id() != offer.item_id
        {
            return Err(Error::InvalidTarget);
        }
        let price = offer
            .gold
            .checked_mul(u64::from(packages))
            .ok_or(Error::InvalidTarget)?;
        if price > balance {
            return Err(Error::NotEnoughGold);
        }
        let type_data = match ObjectType::from_type_id(&reference.common.type_id) {
            Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Trade(_))) if quantity == 1 => ItemTypeData::Equipment {
                durability: None,
                upgrade_level: offer.upgrade,
            },
            // An unused transport scroll. `companions::may_buy` lets it through.
            Some(ObjectType::Item(ObjectItem::Summon(_))) if quantity == 1 && offer.upgrade == 0 => {
                ItemTypeData::Consumable { amount: 1 }
            },
            Some(ObjectType::Item(ObjectItem::Consumable(_))) if quantity <= reference.max_stack_size => {
                ItemTypeData::Consumable { amount: quantity }
            },
            _ => return Err(Error::InvalidTarget),
        };
        let mut product = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference,
            variance: type_data.upgrade_level().map(|_| 0),
            type_data,
        };
        if offer.honor_points > 0 {
            crate::game::alchemy::stones::limit_repairs(&mut product);
        }
        let mut preview = inventory.preview();
        let mut debits = Vec::new();
        for &(id, unit_cost) in &offer.tokens {
            let mut owed = unit_cost.checked_mul(u64::from(packages)).ok_or(Error::InvalidTarget)?;
            for slot in bag_slots(inventory) {
                let Some(item) = preview.get_item_at(slot) else {
                    continue;
                };
                if item.reference.ref_id() != id || !matches!(item.type_data, ItemTypeData::Consumable { .. }) {
                    continue;
                }
                let count = owed.min(u64::from(item.stack_size())) as u16;
                if count == 0 || count > i16::MAX as u16 {
                    return Err(Error::InvalidTarget);
                }
                preview.take_from_slot(slot, count).map_err(|_| Error::InvalidTarget)?;
                debits.push((slot, preview.get_item_at(slot).copied()));
                owed -= u64::from(count);
                if owed == 0 {
                    break;
                }
            }
            if owed != 0 {
                return Err(Error::InsufficientCoins);
            }
        }
        // 00D9C7A0 iterates the destination vector once per fixed package.
        // 00DAC660 copies the package's configured count into each cell.
        // Even an identical partial stack would be overwritten there.
        let slots = bag_slots(&preview).filter(|&slot| u8::from(slot) <= 0x77);
        if offer.units > 1 {
            let destinations: Vec<_> = slots
                .filter(|&slot| preview.get_item_at(slot).is_none())
                .take(usize::from(packages))
                .collect();
            if destinations.len() != usize::from(packages) {
                return Err(Error::InventoryFull);
            }
            product.type_data = ItemTypeData::Consumable { amount: offer.units };
            return Ok(Self {
                debits, destinations, product, price, reply_amount: packages,
            });
        }
        // For variable quantities, the client replaces the slot with the
        // amount in the reply. The wallet still pays only for purchased units.
        let mut destination = None;
        for slot in slots {
            let Some(existing) = preview.get_item_at(slot) else {
                destination.get_or_insert(slot);
                continue;
            };
            if !existing.same_stack_kind(&product)
                || !matches!(product.type_data, ItemTypeData::Consumable { .. })
                || !matches!(existing.type_data, ItemTypeData::Consumable { .. })
            {
                continue;
            }
            if let Some(amount) = existing
                .stack_size()
                .checked_add(quantity)
                .filter(|&n| n <= reference.max_stack_size && n <= i16::MAX as u16)
            {
                product.type_data = ItemTypeData::Consumable { amount };
                destination = Some(slot);
                break;
            }
        }
        Ok(Self {
            debits,
            destinations: vec![destination.ok_or(Error::InventoryFull)?],
            reply_amount: product.stack_size(),
            product,
            price,
        })
    }

    fn apply(
        self,
        inventory: &mut Inventory,
        gold: &mut GoldPouch,
        mut paid: impl FnMut(MainInventorySlot, Option<u16>),
    ) -> (u16, Vec<u8>) {
        for (slot, after) in self.debits {
            if let Some(item) = after {
                inventory.put_item_at(slot, item).expect("validated payment slot");
                paid(slot, Some(item.stack_size()));
            } else {
                inventory.remove_from_slot(slot);
                paid(slot, None);
            }
        }
        for &destination in &self.destinations {
            inventory.put_item_at(destination, self.product).expect("validated purchase slot");
        }
        gold.spend(self.price);
        (self.reply_amount, self.destinations.into_iter().map(u8::from).collect())
    }
}

fn sell(inventory: &mut Inventory, gold: &mut GoldPouch, raw_slot: u8, amount: u16) -> Result<(Item, u64), Error> {
    let Ok(slot @ MainInventorySlot::Bag(_)) = inventory.slot_from_raw(raw_slot) else {
        return Err(Error::InvalidTarget);
    };
    let item = inventory.get_item_at(slot).ok_or(Error::InvalidTarget)?;
    if amount == 0 || amount > item.stack_size() || amount > i16::MAX as u16 {
        return Err(Error::InvalidTarget);
    }
    let price = sale_price(item)?;
    let gain = price
        .checked_mul(u64::from(amount))
        .filter(|&value| gold.amount().saturating_add(value) <= i64::MAX as u64)
        .ok_or(Error::Indisposable)?;
    let sold = inventory
        .take_from_slot(slot, amount)
        .map_err(|_| Error::InvalidTarget)?;
    gold.gain(gain);
    Ok((sold, gain))
}

pub(in crate::game) fn sale_price(item: &Item) -> Result<u64, Error> {
    if !item.reference.common.service
        || crate::game::quest::is_quest_item(item)
        || crate::game::companions::is_trade_goods(item.reference)
        || !matches!(
            item.type_data,
            ItemTypeData::Consumable { .. } | ItemTypeData::Equipment { .. }
        )
    {
        return Err(Error::Indisposable);
    }
    let mut price = item.reference.npc_sell_price.ok_or(Error::Indisposable)?;
    // Rusty pays at least one gold per unit when the item cannot be dropped
    // for another player. This never overrides the NPC sale permission.
    if price == 0 && (!item.reference.public_drop || !item.reference.allows_ground_loot()) {
        price = 1;
    }
    // Both 1.696 dialogs quote one gold for specific repair restrictions.
    // The buyback list records the actual proceeds, including this adjustment.
    if price > 0
        && matches!(item.type_data, ItemTypeData::Equipment { .. })
        && crate::game::alchemy::stones::one_gold_resale(item)
    {
        price = 1;
    }
    Ok(price)
}

/// Use the normal prices and placement rules, but only generate ordinary bag
/// notifications. The game has no open shop or pending purchase to resolve.
pub(in crate::game) fn supply_trade(
    draft: &mut checkout::Draft, shop: u32, request: InventoryOperationRequest,
) -> Result<(), Error> {
    match request {
        InventoryOperationRequest::SellItem { slot, amount, .. } => {
            // The server and client must keep the same manual buyback indexes.
            // A confirmed automatic sale is final and never enters that list.
            sell(&mut draft.inventory, &mut draft.gold, slot, amount)?;
            let source = draft.inventory.slot_from_raw(slot).map_err(|_| Error::InvalidTarget)?;
            draft.show_rest(source);
        }
        InventoryOperationRequest::BuyItem { tab, slot, amount, .. } => {
            let offer = WorldData::get_npc_shop_item(shop, tab, slot).ok_or(Error::InvalidTarget)?;
            if !offer.tokens.is_empty() || offer.honor_points != 0 || offer.guild_points != 0 {
                return Err(Error::InvalidTarget);
            }
            let reference = WorldData::items().find_id(offer.item_id).ok_or(Error::InvalidTarget)?;
            let plan = Purchase::plan(&draft.inventory, draft.gold.amount(), offer, reference, amount)?;
            if !plan.debits.is_empty() { return Err(Error::InvalidTarget) }
            let fresh: Vec<_> = plan.destinations.iter().map(|&slot| draft.inventory.get_item_at(slot).is_none()).collect();
            let (_, slots) = plan.apply(&mut draft.inventory, &mut draft.gold, |_, _| {});
            for (raw, new) in slots.into_iter().zip(fresh) {
                let slot = draft.inventory.slot_from_raw(raw).map_err(|_| Error::InvalidTarget)?;
                let item = draft.inventory.get_item_at(slot).ok_or(Error::InvalidTarget)?;
                if new {
                    let data = crate::game::chest::build_item_content_data(item);
                    draft.debits.push(InventoryOperationResult::success_gain_item(raw, data));
                } else {
                    draft.show_rest(slot);
                }
            }
        }
        _ => return Err(Error::InvalidTarget),
    }
    Ok(())
}

fn record_sale(inventory: &mut PlayerInventory, sale: (Item, u64)) -> u8 {
    if inventory.sold.len() == 5 { inventory.sold.pop_front(); }
    inventory.sold.push_back(sale);
    inventory.sold.len() as u8
}

pub(super) fn buyback(
    inventory: &mut PlayerInventory, gold: &mut GoldPouch, index: u8,
) -> Result<InventoryOperationResponseData, Error> {
    let (item, price) = inventory.sold.get(index as usize).copied().ok_or(Error::BuybackUnavailable)?;
    if gold.amount() < price { return Err(Error::NotEnoughGold); }
    // Restores one complete object. 1.696 clones it into an empty bag slot.
    let slot = bag_slots(inventory).find(|&s| inventory.get_item_at(s).is_none()).ok_or(Error::InventoryFull)?;
    inventory.put_item_at(slot, item).map_err(|_| Error::InvalidTarget)?;
    inventory.sold.remove(index as usize);
    gold.spend(price);
    Ok(InventoryOperationResponseData::Buyback {
        destination: slot.into(), index, amount: item.stack_size(),
    })
}

/// Resolve the selected dealer before accepting a token purchase. Normalize
/// before the companion, guild and academy checks so they see a regular buy.
pub(super) fn checkout_request(shop: u32, request: InventoryOperationRequest) -> Result<InventoryOperationRequest, Error> {
    let InventoryOperationRequest::BuyWithTokens { tab, slot, amount, npc_unique_id } = request else {
        return Ok(request);
    };
    let offer = WorldData::get_npc_shop_item(shop, tab, slot).ok_or(Error::InvalidTarget)?;
    if offer.tokens.is_empty() {
        return Err(Error::InvalidTarget);
    }
    Ok(InventoryOperationRequest::BuyItem { tab, slot, amount, npc_unique_id })
}

pub(super) fn trade(
    draft: &mut checkout::Draft,
    shop: u32,
    request: InventoryOperationRequest,
    pets: Option<(Entity, &PetKeeper, &Companions)>,
) -> Result<InventoryOperationResponseData, Error> {
    match request {
        InventoryOperationRequest::BuyItem { tab, slot, amount, .. } => {
            let offer = WorldData::get_npc_shop_item(shop, tab, slot).ok_or(Error::InvalidTarget)?;
            let reference = WorldData::items().find_id(offer.item_id).ok_or(Error::InvalidTarget)?;
            let plan = Purchase::plan(&draft.inventory, draft.gold.amount(), offer, reference, amount)?;
            let mut paid = Vec::new();
            let (reply_amount, destinations) =
                plan.apply(&mut draft.inventory, &mut draft.gold, |slot, left| paid.push((slot, left)));
            for (slot, left) in paid {
                draft.show_left(slot, left);
            }
            Ok(InventoryOperationResponseData::buy_item(tab, slot, reply_amount, destinations))
        },
        InventoryOperationRequest::SellItem {
            slot,
            amount,
            npc_unique_id,
        } => {
            let source = draft.inventory.slot_from_raw(slot).map_err(|_| Error::InvalidTarget)?;
            let item = draft.inventory.get_item_at(source).ok_or(Error::InvalidTarget)?;
            let pet = PetSale::plan(item, pets)?;
            let sale = sell(&mut draft.inventory, &mut draft.gold, slot, amount)?;
            if let Some(pet) = pet {
                draft.pet_sale = Some(pet);
                // 1.696 adds even a slot-zero SellItem to buyback. A final
                // sale only removes the scroll after checkout commits.
                return Ok(InventoryOperationResponseData::RemovedByServer { slot, reason: 0 });
            }
            Ok(InventoryOperationResponseData::sell_item(
                slot,
                amount,
                npc_unique_id,
                record_sale(&mut draft.inventory, sale),
            ))
        },
        _ => Err(Error::InvalidTarget),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemRarity};
    use silkroad_game_base::{ChangeTracked, EquipmentSlot};

    fn stack(id: u32, amount: u16, sale: Option<u64>) -> Item {
        let kind = ObjectConsumable::Recovery(ObjectConsumableRecovery::HP);
        let reference = Box::leak(Box::new(RefItemData {
            common: RefCommon {
                service: true,
                ref_id: id,
                id: format!("ITEM_TEST_{id}"),
                type_id: ObjectType::Item(ObjectItem::Consumable(kind)).type_id(),
                country: RefOrigin::General,
                despawn_time: Duration::ZERO,
            },
            price: 100,
            npc_sell_price: sale,
            repair_cost: 0,
            broken_repair_cost: 0,
            rarity: RefItemRarity::General,
            can_drop: true,
            public_drop: false,
            can_trade: true,
            can_store: true,
            storage_unit_price: 0,
            standard_exchange_flags: false,
            max_stack_size: 250,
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
        }));
        Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference,
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        }
    }

    pub(in crate::game::inventory) fn weapon(durability: u32) -> Item {
        let mut item = stack(71, 1, Some(21));
        let mut reference = item.reference.clone();
        reference.durability_range = [62; 2];
        reference.repair_cost = 198;
        reference.broken_repair_cost = 297;
        item.reference = Box::leak(Box::new(reference));
        item.variance = Some(42);
        item.type_data = ItemTypeData::Equipment { upgrade_level: 7, durability: Some(durability) };
        item
    }

    pub(in crate::game::inventory) fn request(slot: Option<u8>) -> ItemRepairRequest {
        ItemRepairRequest { npc_unique_id: 42, repair_type: if slot.is_some() { 0x81 } else { 0x82 }, slot }
    }

    #[test]
    fn free_npc_repair_restores_broken_and_bag_gear_and_still_validates_requests() {
        let mut inv = Inventory::new(30);
        bag(&mut inv, 6, weapon(0));
        bag(&mut inv, 17, weapon(60));
        bag(&mut inv, 18, stack(1, 5, None));
        let mut gold = GoldPouch::new(0);
        assert_eq!(repair(&mut inv, &mut gold, 72, request(Some(18))).unwrap_err(), 3);
        assert_eq!(repair(&mut inv, &mut gold, 73, request(Some(6))).unwrap_err(), 0x180f);
        assert!(inv.changes().is_empty());
        assert_eq!(repair_quote(&inv, None).unwrap().0, 497);
        let (cost, single) = repair(&mut inv, &mut gold, 72, request(Some(6))).unwrap();
        assert_eq!((cost, single.len(), single[0].slot, single[0].durability), (0, 1, 6, 62));
        assert_eq!(repair_quote(&inv, None).unwrap().0, 6);
        let (cost, all) = repair(&mut inv, &mut gold, 72, request(None)).unwrap();
        assert_eq!((cost, all.len(), all[0].slot, all[0].durability), (0, 1, 17, 62));
        assert_eq!(gold.amount(), 0);
        assert_eq!(inv.changes().len(), 2);
        assert!(repair(&mut inv, &mut gold, 72, request(None)).unwrap().1.is_empty());
        assert!(inv.changes().is_empty());
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn broken_sword_repair_restores_attack_only_after_full_payment() {
        use crate::comp::player::StatPoints;
        use crate::game::combat_stats::compute_player_combat_stats;
        use silkroad_game_base::Stats;

        let items = crate::world::packed_test_items();
        let mut inv = PlayerInventory::for_test(30);
        let sword = Item {
            reference: items.find_id(10775).unwrap(),
            variance: Some(0),
            type_data: ItemTypeData::Equipment { upgrade_level: 3, durability: Some(0) },
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
        };
        bag(&mut inv, 6, sword);
        let points = StatPoints::new(Stats::new_preallocated(20, 20), 0);
        let state = |inv: &PlayerInventory| {
            let attack = compute_player_combat_stats(1, &points, Some(inv), None, None);
            let item = inv.get_equipment_item(EquipmentSlot::Weapon).unwrap();
            (item.upgrade_level(), item.durability(), attack.display_phy_atk_max())
        };
        let mut gold = GoldPouch::new(489);
        assert_eq!(state(&inv), (3, 0, 7));
        assert_eq!(repair(&mut inv, &mut gold, 73, request(Some(6))).unwrap_err(), 0x180f);
        assert_eq!(gold.amount(), 489);
        assert_eq!(state(&inv), (3, 0, 7));

        gold.gain(1);
        let (cost, updates) = repair(&mut inv, &mut gold, 73, request(Some(6))).unwrap();
        assert_eq!((cost, gold.amount(), updates.len()), (490, 0, 1));
        assert_eq!((updates[0].slot, updates[0].durability), (6, 47));
        assert_eq!(state(&inv), (3, 47, 42));

        let (cost, updates) = repair(&mut inv, &mut gold, 73, request(Some(6))).unwrap();
        assert_eq!((cost, gold.amount(), updates.len()), (0, 0, 0));
        assert_eq!(state(&inv), (3, 47, 42));
    }

    #[test]
    fn repair_is_quoted_per_item_and_rejected_as_a_whole() {
        let mut inv = Inventory::new(30);
        bag(&mut inv, 6, weapon(0));
        bag(&mut inv, 1, weapon(62));
        bag(&mut inv, 17, weapon(60));
        bag(&mut inv, 18, stack(1, 5, None));
        let mut gold = GoldPouch::new(495);
        assert_eq!(repair(&mut inv, &mut gold, 73, request(None)).unwrap_err(), 0x180f);
        for invalid in [request(Some(18)), request(Some(24)), ItemRepairRequest { repair_type: 1, ..request(Some(6)) }] {
            assert_eq!(repair(&mut inv, &mut gold, 73, invalid).unwrap_err(), 3);
        }
        assert_eq!(gold.amount(), 495);
        assert!(inv.changes().is_empty());
        gold.gain(2);
        let (cost, updates) = repair(&mut inv, &mut gold, 73, request(None)).unwrap();
        assert_eq!(cost, 297 + 194 + 6);
        assert_eq!(gold.amount(), 0);
        assert_eq!(updates.iter().map(|p| (p.slot, p.durability)).collect::<Vec<_>>(), [(6, 62), (17, 62)]);
        assert_eq!(inv.changes().len(), 2);
        assert_eq!(repair(&mut inv, &mut gold, 73, request(None)).unwrap().0, 0);
        assert!(inv.changes().is_empty());
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn repair_invalid_sale_and_buyback_use_the_displayed_price() {
        crate::game::alchemy::stones::load_test_catalog();
        let mut sword = Item {
            reference: crate::world::packed_test_items().find_id(10775).unwrap(),
            variance: Some(0),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            type_data: ItemTypeData::Equipment { upgrade_level: 2, durability: Some(7) },
        };
        let mut inv = PlayerInventory::for_test(18);
        let mut gold = GoldPouch::new(9_832);
        for (option, price) in [(0, 427), ((1u64 << 32) | 65, 1)] {
            sword.magic[0] = option;
            bag(&mut inv, 17, sword);
            let sale = sell(&mut inv, &mut gold, 17, 1).unwrap();
            assert_eq!((sale.1, gold.amount()), (price, 9_832 + price));
            assert_eq!(record_sale(&mut inv, sale), 1);
            assert!(sell(&mut inv, &mut gold, 17, 1).is_err());
            buyback(&mut inv, &mut gold, 0).unwrap();
            assert!(buyback(&mut inv, &mut gold, 0).is_err());
            assert_eq!(gold.amount(), 9_832);
            let item = inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap();
            assert_eq!(item.magic_options(), sword.magic_options());
            assert_eq!((item.upgrade_level(), item.durability(), item.variance), (2, 7, Some(0)));
        }

        // A repair restriction cannot create proceeds on a free item.
        inv.changes();
        let mut def = sword.reference.clone();
        def.npc_sell_price = Some(0);
        bag(&mut inv, 17, Item { reference: Box::leak(Box::new(def)), ..sword });
        assert_eq!(sell(&mut inv, &mut gold, 17, 1).unwrap().1, 0);
        assert_eq!(gold.amount(), 9_832);
    }

    #[test]
    fn zero_gold_partial_sale_and_buyback_work_with_an_empty_wallet() {
        let mut inv = PlayerInventory::for_test(19);
        let mut gold = GoldPouch::new(0);
        let mut potion = stack(5, 3, Some(0));
        let mut def = potion.reference.clone();
        def.public_drop = true;
        potion.reference = Box::leak(Box::new(def));
        bag(&mut inv, 17, potion);
        let sale = sell(&mut inv, &mut gold, 17, 2).unwrap();
        assert_eq!((sale.0.stack_size(), sale.1), (2, 0));
        assert_eq!(record_sale(&mut inv, sale), 1);
        assert!(sell(&mut inv, &mut gold, 17, 2).is_err());
        assert_eq!(inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap().stack_size(), 1);
        assert!(matches!(buyback(&mut inv, &mut gold, 0).unwrap(),
            InventoryOperationResponseData::Buyback { destination: 18, index: 0, amount: 2 }));
        assert!(buyback(&mut inv, &mut gold, 0).is_err());
        assert_eq!(gold.amount(), 0);
    }

    #[test]
    fn non_droppable_resale_only_raises_the_zero_quote_on_eligible_items() {
        for (price, trade, public, expected) in [
            (Some(0), false, false, Some(1)),
            (Some(80), false, false, Some(80)),
            (None, false, false, None),
            (Some(0), true, false, Some(1)),
            (Some(0), false, true, Some(1)),
            (Some(0), true, true, Some(0)),
        ] {
            let mut inv = PlayerInventory::for_test(18);
            let mut gold = GoldPouch::new(0);
            let mut item = weapon(7);
            let mut def = item.reference.clone();
            def.npc_sell_price = price;
            def.can_trade = trade;
            def.public_drop = public;
            item.reference = Box::leak(Box::new(def));
            bag(&mut inv, 17, item);
            assert_eq!(sell(&mut inv, &mut gold, 17, 1).ok().map(|sale| sale.1), expected);
            assert_eq!(gold.amount(), expected.unwrap_or(0));
            assert_eq!(inv.get_item_at(inv.slot_from_raw(17).unwrap()).is_some(), expected.is_none());
        }
    }

    #[tokio::test]
    #[ignore = "requires local Media.pk2 and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
    async fn account_bound_sale_and_buyback_commit_the_same_stack_value() -> Result<(), sqlx::Error> {
        let pool = checkout::merchant_test_pool().await?;
        let mut inv = PlayerInventory::for_test(19);
        let reference = crate::world::packed_test_items().find_id(3795).unwrap();
        assert!(reference.can_store && !reference.can_trade);
        assert_eq!(reference.npc_sell_price, Some(0));
        let slot = inv.slot_from_raw(17).unwrap();
        inv.put_item_at(slot, Item { reference, ..stack(3795, 5, None) }).unwrap();
        sqlx::query("INSERT INTO characters VALUES (1,5,NULL,0)").execute(&pool).await?;
        crate::comp::inventory::save_inventory(&pool, 1, &inv.changes(), None).await?;
        let mut sale = checkout::Draft::new(&inv, GoldPouch::new(0));
        trade(&mut sale, 2003, InventoryOperationRequest::SellItem {
            slot: 17, amount: 2, npc_unique_id: 42,
        }, None).unwrap();
        checkout::persist_test_draft(&pool, &inv, &mut sale).await?;
        let saved = "SELECT gold, (SELECT sum(amount) FROM character_items) FROM characters WHERE id=1";
        assert_eq!(sqlx::query_as::<_, (i64, i64)>(saved).fetch_one(&pool).await?, (2, 3));
        let mut restore = checkout::Draft::new(&sale.inventory, sale.gold);
        buyback(&mut restore.inventory, &mut restore.gold, 0).unwrap();
        checkout::persist_test_draft(&pool, &sale.inventory, &mut restore).await?;
        assert_eq!(sqlx::query_as::<_, (i64, i64)>(saved).fetch_one(&pool).await?, (0, 5));
        assert!(buyback(&mut restore.inventory, &mut restore.gold, 0).is_err());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires local Media.pk2 and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
    async fn bound_and_quest_sales_restore_the_exact_item_and_gold() -> Result<(), sqlx::Error> {
        let pool = checkout::merchant_test_pool().await?;
        let items = crate::world::packed_test_items();
        sqlx::query("INSERT INTO characters VALUES (1,5,NULL,0)").execute(&pool).await?;
        for id in [38362, 35141, 36249, 40583, 2200, 10292, 10128, 23441, 24610] {
            let mut inv = PlayerInventory::for_test(19);
            let reference = items.find_id(id).unwrap();
            let slot = inv.slot_from_raw(17).unwrap();
            inv.put_item_at(slot, Item { reference, ..stack(id, 1, None) }).unwrap();
            crate::comp::inventory::save_inventory(&pool, 1, &inv.changes(), None).await?;
            let mut draft = checkout::Draft::new(&inv, GoldPouch::new(0));
            let request = InventoryOperationRequest::SellItem { slot: 17, amount: 1, npc_unique_id: 42 };
            let saved = "SELECT gold, (SELECT count(*) FROM character_items) FROM characters WHERE id=1";
            if id != 24610 {
                assert!(matches!(trade(&mut draft, 2003, request, None), Err(Error::Indisposable)));
                assert!(draft.inventory.changes().is_empty() && draft.inventory.sold.is_empty());
                assert_eq!(draft.gold.amount(), 0);
                assert_eq!(sqlx::query_as::<_, (i64, i64)>(saved).fetch_one(&pool).await?, (0, 1));
                sqlx::query("DELETE FROM character_items").execute(&pool).await?;
                continue;
            }
            // A permitted, bound starter potion still uses the existing one-gold floor.
            trade(&mut draft, 2003, request, None).unwrap();
            assert!(trade(&mut draft, 2003, request, None).is_err());
            checkout::persist_test_draft(&pool, &inv, &mut draft).await?;
            assert_eq!(sqlx::query_as::<_, (i64, i64)>(saved).fetch_one(&pool).await?, (1, 0));
            let mut restore = checkout::Draft::new(&draft.inventory, draft.gold);
            buyback(&mut restore.inventory, &mut restore.gold, 0).unwrap();
            assert!(buyback(&mut restore.inventory, &mut restore.gold, 0).is_err());
            checkout::persist_test_draft(&pool, &draft.inventory, &mut restore).await?;
            assert_eq!(sqlx::query_as::<_, (i64, i64)>(saved).fetch_one(&pool).await?, (0, 1));
            let restored: i32 = sqlx::query_scalar("DELETE FROM character_items RETURNING item_obj_id")
                .fetch_one(&pool).await?;
            assert_eq!(restored, id as i32);
        }
        Ok(())
    }

    #[test]
    fn quest_items_and_unverified_scrolls_reject_sale_before_recording_buyback() {
        use silkroad_definitions::TypeId;
        for (kind, variance) in [
            (TypeId(3, 3, 9, 0), None), (TypeId(3, 3, 9, 1), None),
            (TypeId(3, 2, 1, 1), None), (TypeId(3, 2, 1, 2), None),
            (TypeId(3, 2, 1, 3), None), (TypeId(3, 2, 1, 4), None),
            (TypeId(3, 2, 1, 2), Some(42)),
        ] {
            for price in [0, 400] {
                let mut inv = PlayerInventory::for_test(18);
                let mut item = stack(42, 1, Some(price));
                let mut def = item.reference.clone();
                def.common.type_id = kind;
                item.reference = Box::leak(Box::new(def));
                item.variance = variance;
                bag(&mut inv, 17, item);
                let mut draft = checkout::Draft::new(&inv, GoldPouch::new(10));
                let request = InventoryOperationRequest::SellItem { slot: 17, amount: 1, npc_unique_id: 42 };
                assert!(matches!(trade(&mut draft, 2003, request, None), Err(Error::Indisposable)));
                assert!(draft.inventory.changes().is_empty() && draft.inventory.sold.is_empty());
                assert_eq!(draft.gold.amount(), 10);
            }
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn bound_and_ordinary_items_use_the_resale_floor_only_when_needed() {
        let items = crate::world::packed_test_items();
        assert!(!items.find_id(24610).unwrap().standard_exchange_flags);
        for (id, price) in [(24610, 1), (40978, 1), (25959, 1), (5, 0), (12, 0), (7, 140), (19, 83)] {
            let mut inv = PlayerInventory::for_test(18);
            let mut gold = GoldPouch::new(0);
            let reference = items.find_id(id).unwrap();
            let instance = if id == 25959 { weapon(7) } else { stack(id, 1, None) };
            bag(&mut inv, 17, Item { reference, ..instance });
            let sale = sell(&mut inv, &mut gold, 17, 1).unwrap();
            assert_eq!((sale.1, gold.amount()), (price, price));
            record_sale(&mut inv, sale);
            buyback(&mut inv, &mut gold, 0).unwrap();
            assert_eq!(gold.amount(), 0);
            assert_eq!(inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap().reference.ref_id(), id);
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn dismissed_wolves_pay_the_scroll_resale_price_without_buyback() {
        let items = crate::world::packed_test_items();
        for (id, price) in [(7488, 350_000), (10123, 1)] {
            let (bag, keeper) = crate::game::companions::tests::shop_wolf(items.find_id(id).unwrap());
            let mut draft = checkout::Draft::new(&bag, GoldPouch::new(9_832));
            let active = Companions::default();
            let reply = trade(
                &mut draft, 2003,
                InventoryOperationRequest::SellItem { slot: 17, amount: 1, npc_unique_id: 42 },
                Some((Entity::PLACEHOLDER, &keeper, &active)),
            ).unwrap();
            assert!(matches!(reply, InventoryOperationResponseData::RemovedByServer { slot: 17, .. }));
            assert_eq!(draft.gold.amount(), 9_832 + price);
            assert!(draft.pet_sale.is_some());
            assert!(buyback(&mut draft.inventory, &mut draft.gold, 0).is_err());
        }
    }

    #[test]
    fn buyback_preserves_instance_and_does_not_consume_failed_requests() {
        let mut inv = PlayerInventory::for_test(18);
        let mut gold = GoldPouch::new(0);
        bag(&mut inv, 17, weapon(12));
        let sale = sell(&mut inv, &mut gold, 17, 1).unwrap();
        assert_eq!(record_sale(&mut inv, sale), 1);
        gold.spend(1);
        assert!(matches!(buyback(&mut inv, &mut gold, 0), Err(Error::NotEnoughGold)));
        gold.gain(1);
        bag(&mut inv, 17, stack(2, 1, None));
        assert!(matches!(buyback(&mut inv, &mut gold, 0), Err(Error::InventoryFull)));
        assert_eq!((inv.sold.len(), gold.amount()), (1, 21));
        let slot = inv.slot_from_raw(17).unwrap();
        inv.remove_from_slot(slot);
        buyback(&mut inv, &mut gold, 0).unwrap();
        let item = inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap();
        assert_eq!((item.upgrade_level(), item.variance, item.durability()), (7, Some(42), 12));
        assert_eq!(gold.amount(), 0);
        assert!(buyback(&mut inv, &mut gold, 0).is_err());
    }

    #[test]
    fn buyback_is_a_five_entry_queue_with_zero_based_removals() {
        let mut inv = PlayerInventory::for_test(21);
        let mut gold = GoldPouch::new(0);
        for n in 1..=6 {
            bag(&mut inv, 17, stack(n, 10, Some(2)));
            let sale = sell(&mut inv, &mut gold, 17, n as u16).unwrap();
            assert_eq!(record_sale(&mut inv, sale), n.min(5) as u8);
        }
        assert_eq!(inv.sold[0].0.stack_size(), 2);
        assert!(matches!(buyback(&mut inv, &mut gold, 1).unwrap(),
            InventoryOperationResponseData::Buyback { destination: 18, index: 1, amount: 3 }));
        assert_eq!(inv.sold[1].0.stack_size(), 4);
        assert_eq!(gold.amount(), 36);
    }

    #[test]
    fn rolled_limits_are_shared_by_wear_breakage_and_repair() {
        let mut sword = weapon(63);
        let mut reference = sword.reference.clone();
        reference.durability_range = [47, 70];
        sword.reference = Box::leak(Box::new(reference));
        for (roll, expected) in [(0, 47), (1, 47), (16, 58), (30, 69), (31, 70), (95, 70)] {
            sword.variance = Some(roll);
            assert_eq!(sword.max_durability(), expected);
        }
        assert_eq!(sword.durability(), 63);
        let mut inv = Inventory::new(30);
        bag(&mut inv, 6, sword);
        let mut gold = GoldPouch::new(19);
        let (cost, updates) = repair(&mut inv, &mut gold, 73, request(Some(6))).unwrap();
        assert_eq!((cost, updates[0].durability, gold.amount()), (19, 70, 0));
        assert_eq!(inv.weapon().unwrap().type_data.durability(), None);
        assert_eq!(inv.weapon().unwrap().durability(), 70);
        assert_eq!(repair(&mut inv, &mut gold, 73, request(None)).unwrap().0, 0);
        assert!(inv.set_durability(EquipmentSlot::Weapon.into(), 69));
        assert_eq!(inv.weapon().unwrap().type_data.durability(), Some(69));
        assert!(inv.set_durability(EquipmentSlot::Weapon.into(), 0));
        assert_eq!(sword.reference.repair_price(0, 95), 297 + 195);
        assert!(repair(&mut inv, &mut gold, 73, request(None)).is_err());
        assert!(inv.weapon().unwrap().broken());
    }

    #[test]
    fn wear_breaks_equipment_and_leaves_ammunition_alone() {
        use crate::game::damage::{wear_hit, HITS_PER_POINT};
        let mut inv = PlayerInventory::for_test(30);
        bag(&mut inv, 6, weapon(1));
        bag(&mut inv, 7, stack(62, 250, None));
        bag(&mut inv, 1, weapon(22));
        for _ in 1..HITS_PER_POINT {
            assert!(wear_hit(&mut inv, true).is_none());
            assert!(wear_hit(&mut inv, false).is_none());
        }
        let hit = wear_hit(&mut inv, true).unwrap();
        assert_eq!((hit.slot, hit.durability), (6, 0));
        assert!(inv.get_equipment_item(EquipmentSlot::Weapon).unwrap().broken());
        let hit = wear_hit(&mut inv, false).unwrap();
        assert_eq!((hit.slot, hit.durability), (1, 21));
        assert_eq!(inv.get_equipment_item(EquipmentSlot::SecondaryWeapon).unwrap().stack_size(), 250);
        assert_eq!(inv.changes().len(), 2);
        for _ in 0..HITS_PER_POINT { assert!(wear_hit(&mut inv, true).is_none()); }
        let mut gold = GoldPouch::new(500);
        repair(&mut inv, &mut gold, 73, request(Some(6))).unwrap();
        assert!(!inv.get_equipment_item(EquipmentSlot::Weapon).unwrap().broken());
        assert_eq!(gold.amount(), 9);
    }

    #[test]
    fn wear_counts_every_hundred_hits_separately_and_rotates_defense() {
        use crate::game::damage::wear_hit;
        let mut inv = PlayerInventory::for_test(30);
        bag(&mut inv, 6, weapon(40));
        bag(&mut inv, 1, weapon(30));
        bag(&mut inv, 7, weapon(20));
        for _ in 0..99 {
            assert!(wear_hit(&mut inv, true).is_none());
            assert!(wear_hit(&mut inv, false).is_none());
        }
        assert!(inv.changes().is_empty());
        let first = wear_hit(&mut inv, true).unwrap();
        assert_eq!((first.slot, first.durability), (6, 39));
        for _ in 0..99 {
            assert!(wear_hit(&mut inv, true).is_none());
        }
        let chest = wear_hit(&mut inv, false).unwrap();
        assert_eq!((chest.slot, chest.durability), (1, 29));
        let second = wear_hit(&mut inv, true).unwrap();
        assert_eq!((second.slot, second.durability), (6, 38));
        for _ in 0..99 {
            assert!(wear_hit(&mut inv, false).is_none());
        }
        let shield = wear_hit(&mut inv, false).unwrap();
        assert_eq!((shield.slot, shield.durability), (7, 19));
    }

    #[test]
    fn fellow_purchase_requires_a_free_slot_and_exactly_one_package() {
        use silkroad_definitions::type_id::ObjectItemPet;
        let mut def = stack(38417, 1, Some(165)).reference.clone();
        def.common.type_id = ObjectType::Item(ObjectItem::Pet(ObjectItemPet::Charm)).type_id();
        def.max_stack_size = 1;
        def.durability_range = [61; 2];
        let item = Box::leak(Box::new(def));
        let offer = ShopOffer { item_id: 38417, gold: 495, units: 1, tokens: vec![], upgrade: 0, guild_points: 0, honor_points: 0 };
        let mut inv = Inventory::new(18);
        let mut gold = GoldPouch::new(1000);
        assert!(Purchase::plan(&inv, 494, &offer, item, 1).is_err());
        assert!(Purchase::plan(&inv, gold.amount(), &offer, item, 2).is_err());
        assert!(inv.changes().is_empty());
        let plan = Purchase::plan(&inv, gold.amount(), &offer, item, 1).unwrap();
        assert_eq!(plan.apply(&mut inv, &mut gold, |_, _| unreachable!()), (1, vec![17]));
        assert_eq!(gold.amount(), 505);
        assert!(Purchase::plan(&inv, gold.amount(), &offer, item, 1).is_err());
        let purchased = inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap();
        let wire = crate::game::chest::build_item_content_data(purchased);
        assert_eq!(wire.equipment_data.unwrap().durability, 61);
        assert!(wire.expendable_data.is_none());
    }

    fn offer() -> ShopOffer {
        ShopOffer {
            item_id: 1,
            gold: 30,
            tokens: vec![(2, 3), (3, 1)],
            units: 100,
            upgrade: 0,
            guild_points: 0,
            honor_points: 0,
        }
    }

    fn bag(inventory: &mut Inventory, raw: u8, item: Item) {
        let slot = inventory.slot_from_raw(raw).unwrap();
        inventory.set_item(slot, item).unwrap();
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local Media.pk2"]
    fn token_dealer_checkout_uses_the_catalog_price() {
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841",
        ).unwrap();
        WorldData::load_data_from(&media).unwrap();
        let buy = |tab| InventoryOperationRequest::BuyWithTokens { tab, slot: 0, amount: 1, npc_unique_id: 9 };
        assert!(matches!(checkout_request(2003, buy(0)), Err(Error::InvalidTarget)));
        assert!(matches!(checkout_request(38654, buy(255)), Err(Error::InvalidTarget)));
        for (shop, tab, product, price) in [
            (38654, 6, 25834, 3), (38654, 9, 39008, 6), (38659, 6, 26041, 3),
            (38655, 9, 38990, 3), (38660, 9, 38990, 3),
        ] {
            let request = checkout_request(shop, buy(tab)).unwrap();
            let mut inv = PlayerInventory::for_test(19);
            bag(&mut inv, 17, stack(38989, 10, None));
            let mut draft = checkout::Draft::new(&inv, GoldPouch::new(12345));
            trade(&mut draft, shop, request, None).unwrap();
            let item = |slot| draft.inventory.get_item_at(draft.inventory.slot_from_raw(slot).unwrap()).unwrap();
            assert_eq!(item(17).stack_size(), 10 - price);
            assert_eq!(item(18).reference.ref_id(), product);
            assert_eq!(draft.gold.amount(), 12345);
        }
    }

    #[test]
    fn mixed_payment_spans_token_stacks_and_reuses_a_freed_slot() {
        let mut inventory = Inventory::new(20);
        bag(&mut inventory, 17, stack(2, 4, None));
        bag(&mut inventory, 18, stack(2, 8, None));
        bag(&mut inventory, 19, stack(3, 2, None));
        let mut gold = GoldPouch::new(100);
        let plan = Purchase::plan(&inventory, gold.amount(), &offer(), stack(1, 1, None).reference, 2).unwrap();
        let mut updates = Vec::new();
        let result = plan.apply(&mut inventory, &mut gold, |slot, left| updates.push((u8::from(slot), left)));
        assert_eq!(result, (2, vec![17, 19]));
        assert_eq!(gold.amount(), 40);
        assert_eq!(updates, [(17, None), (18, Some(6)), (19, None)]);
        let at = |raw| {
            inventory
                .get_item_at(inventory.slot_from_raw(raw).unwrap())
                .map(|i| (i.reference.ref_id(), i.stack_size()))
        };
        assert_eq!(at(17), Some((1, 100)));
        assert_eq!(at(18), Some((2, 6)));
        assert_eq!(at(19), Some((1, 100)));
        assert_eq!(inventory.changes().len(), 5);
    }

    #[test]
    fn insufficient_currency_oversized_purchase_and_full_bag_have_no_side_effects() {
        let mut inventory = Inventory::new(19);
        let reference = stack(1, 1, None).reference;
        bag(&mut inventory, 17, stack(2, 12, None));
        bag(&mut inventory, 18, stack(3, 1, None));
        let offer = offer();
        for count in [0, 3, u16::MAX] {
            assert!(matches!(
                Purchase::plan(&inventory, 100, &offer, reference, count),
                Err(Error::InvalidTarget)
            ));
        }
        assert!(matches!(
            Purchase::plan(&inventory, 29, &offer, reference, 1),
            Err(Error::NotEnoughGold)
        ));
        assert!(matches!(
            Purchase::plan(&inventory, 60, &offer, reference, 2),
            Err(Error::InsufficientCoins)
        ));
        bag(&mut inventory, 18, stack(3, 10, None));
        assert!(matches!(
            Purchase::plan(&inventory, 60, &offer, reference, 2),
            Err(Error::InventoryFull)
        ));
        assert!(inventory.changes().is_empty());
        assert_eq!(inventory.items().map(|(_, i)| i.stack_size()).sum::<u16>(), 22);
    }

    #[test]
    fn fixed_package_refusal_preserves_coins_when_only_one_slot_would_be_freed() {
        let mut inv = Inventory::new(19);
        bag(&mut inv, 17, stack(2, 6, None));
        bag(&mut inv, 18, stack(3, 4, None));
        assert!(matches!(
            Purchase::plan(&inv, 60, &offer(), stack(1, 1, None).reference, 2),
            Err(Error::InventoryFull)
        ));
        assert!(inv.changes().is_empty());
        assert_eq!(inv.items().map(|(_, item)| item.stack_size()).sum::<u16>(), 10);
    }

    #[test]
    fn paid_tokens_are_never_announced_as_gained() {
        fixed_package_payment();
    }

    pub(in crate::game::inventory) fn fixed_package_payment() -> (PlayerInventory, checkout::Draft) {
        let mut inv = PlayerInventory::for_test(20);
        bag(&mut inv, 17, stack(2, 6, None));
        bag(&mut inv, 18, stack(3, 4, None));
        let mut draft = checkout::Draft::new(&inv, GoldPouch::new(100));
        let plan = Purchase::plan(&inv, 100, &offer(), stack(1, 1, None).reference, 2).unwrap();
        let mut paid = Vec::new();
        let delivered = plan.apply(&mut draft.inventory, &mut draft.gold, |slot, left| paid.push((slot, left)));
        paid.into_iter().for_each(|(slot, left)| draft.show_left(slot, left));
        assert_eq!(delivered, (2, vec![17, 19]));
        // One stack is used up. The rest of the other is not a gain.
        let left = draft.inventory.get_item_at(draft.inventory.slot_from_raw(18).unwrap()).unwrap().stack_size();
        assert_eq!(draft.debits.len(), 1);
        assert_eq!(draft.amounts, [silkroad_protocol::companions::BagItemUpdate::amount(18, left)]);
        (inv, draft)
    }

    #[test]
    fn fixed_packages_require_one_free_slot_each_and_do_not_overwrite_partial_stacks() {
        let item = stack(1, 15, Some(5));
        let mut inventory = Inventory::new(19);
        bag(&mut inventory, 17, item);
        let mut gold = GoldPouch::new(100);
        let offer = ShopOffer { tokens: vec![], ..offer() };
        assert!(matches!(
            Purchase::plan(&inventory, 100, &offer, item.reference, 2),
            Err(Error::InventoryFull)
        ));
        assert!(inventory.changes().is_empty());
        let plan = Purchase::plan(&inventory, 100, &offer, item.reference, 1).unwrap();
        assert_eq!(plan.apply(&mut inventory, &mut gold, |_, _| unreachable!()), (1, vec![18]));
        assert_eq!(gold.amount(), 70);
        for (raw, n) in [(17, 15), (18, 100)] {
            assert_eq!(inventory.get_item_at(inventory.slot_from_raw(raw).unwrap()).unwrap().stack_size(), n);
        }
    }

    #[tokio::test]
    #[ignore = "requires local Media.pk2 and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
    async fn potion_purchase_fills_the_last_stack_and_charges_only_for_new_units() -> Result<(), sqlx::Error> {
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
        ).unwrap();
        WorldData::load_data_from(&media).unwrap();
        // The 1.711 UI required a free slot to complete the purchase.
        check_herb_purchase(false).await?;
        // Also exercise direct requests with every slot occupied.
        check_herb_purchase(true).await
    }

    async fn check_herb_purchase(full: bool) -> Result<(), sqlx::Error> {
        let pool = checkout::merchant_test_pool().await?;
        let mut inv = PlayerInventory::for_test(49);
        let potion = Item {
            reference: WorldData::items().find_id(12).unwrap(),
            type_data: ItemTypeData::Consumable { amount: 50 },
            variance: None,
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
        };
        let herbs = Item {
            reference: WorldData::items().find_id(4).unwrap(),
            type_data: ItemTypeData::Consumable { amount: 47 },
            ..potion
        };
        let first = if full { 17 } else { 18 };
        for raw in first..=48 {
            let slot = inv.slot_from_raw(raw).unwrap();
            inv.put_item_at(slot, if raw == 48 { herbs } else { potion }).unwrap();
        }
        sqlx::query("INSERT INTO characters VALUES (1,5,NULL,10000)").execute(&pool).await?;
        crate::comp::inventory::save_inventory(&pool, 1, &inv.changes(), None).await?;
        let slot = inv.slot_from_raw(48).unwrap();
        let mut draft = checkout::Draft::new(&inv, GoldPouch::new(10_000));
        let buy = |amount| InventoryOperationRequest::BuyItem {
            tab: 0, slot: 0, amount, npc_unique_id: 9,
        };

        if full {
            assert!(matches!(trade(&mut draft, 2005, buy(4), None), Err(Error::InventoryFull)));
            assert_eq!(draft.gold.amount(), 10_000);
            assert_eq!(draft.inventory.get_item_at(slot).unwrap().stack_size(), 47);
        }

        let reply = trade(&mut draft, 2005, buy(3), None).unwrap();
        assert!(matches!(reply, InventoryOperationResponseData::BuyItem {
            amount: 50, destinations, ..
        } if destinations == [48]));
        assert_eq!(draft.gold.amount(), 9_820);
        assert_eq!(draft.inventory.get_item_at(slot).unwrap().stack_size(), 50);
        assert_eq!(inv.get_item_at(slot).unwrap().stack_size(), 47);
        checkout::persist_test_draft(&pool, &inv, &mut draft).await?;

        if full {
            let mut retry = checkout::Draft::new(&draft.inventory, draft.gold);
            assert!(matches!(trade(&mut retry, 2005, buy(3), None), Err(Error::InventoryFull)));
            assert_eq!(retry.gold.amount(), 9_820);
            assert!(retry.inventory.changes().is_empty());
        }

        let saved = sqlx::query_as::<_, (i64, i16, i64)>(
            "SELECT gold, amount, (SELECT count(*) FROM character_items)
             FROM characters JOIN character_items ON character_id = id
             WHERE slot = 48 AND item_obj_id = 4",
        ).fetch_one(&pool).await?;
        assert_eq!(saved, (9_820, 50, if full { 32 } else { 31 }));
        Ok(())
    }

    #[test]
    fn variable_quantity_purchase_replies_with_stack_total_and_charges_only_the_difference() {
        let item = stack(1, 230, Some(5));
        let mut inventory = Inventory::new(19);
        bag(&mut inventory, 17, item);
        let mut gold = GoldPouch::new(100);
        let offer = ShopOffer { units: 1, gold: 2, tokens: vec![], ..offer() };
        for (amount, expected) in [(10, (240, vec![17])), (12, (12, vec![18]))] {
            let plan = Purchase::plan(&inventory, gold.amount(), &offer, item.reference, amount).unwrap();
            assert_eq!(plan.apply(&mut inventory, &mut gold, |_, _| unreachable!()), expected);
        }
        assert_eq!(gold.amount(), 56);
        for (raw, n) in [(17, 240), (18, 12)] {
            assert_eq!(inventory.get_item_at(inventory.slot_from_raw(raw).unwrap()).unwrap().stack_size(), n);
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn honor_weapon_sale_and_buyback_preserve_binding_and_repair_options() {
        crate::game::alchemy::stones::load_test_catalog();
        let data = crate::world::packed_test_items();
        let mut inv = PlayerInventory::for_test(18);
        let mut gold = GoldPouch::new(9_832);
        for (id, option, price) in [
            (23388, (2u64 << 32) | 241, 1_080_000),
            (23388, (1u64 << 32) | 241, 1),
            (23388, 0, 1_080_000),
            (19611, 0, 1_080_000),
        ] {
            let mut sword = Item {
                reference: data.find_id(id).unwrap(),
                variance: Some(0),
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                type_data: ItemTypeData::Equipment { upgrade_level: 2, durability: Some(7) },
            };
            sword.magic[0] = option;
            bag(&mut inv, 17, sword);
            let sale = sell(&mut inv, &mut gold, 17, 1).unwrap();
            assert_eq!((sale.1, gold.amount()), (price, 9_832 + price));
            assert_eq!(record_sale(&mut inv, sale), 1);
            assert!(sell(&mut inv, &mut gold, 17, 1).is_err());
            buyback(&mut inv, &mut gold, 0).unwrap();
            assert!(buyback(&mut inv, &mut gold, 0).is_err());
            assert_eq!(gold.amount(), 9_832);
            let restored = inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap();
            assert_eq!(restored.reference.ref_id(), id);
            assert_eq!(restored.magic_options(), sword.magic_options());
            assert_eq!((restored.upgrade_level(), restored.durability(), restored.variance), (2, 7, Some(0)));
            assert!(!restored.reference.standard_exchange_flags);
            assert!(!restored.reference.can_store);
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn a_bought_honor_weapon_can_be_repaired_twice() {
        crate::game::alchemy::stones::load_test_catalog();
        let data = crate::world::packed_test_items();
        let inventory = Inventory::new(20);
        let honor = ShopOffer { item_id: 19617, gold: 2_700_000, tokens: vec![], units: 1, honor_points: 1000, ..offer() };
        let plan = Purchase::plan(&inventory, 2_700_000, &honor, data.find_id(19617).unwrap(), 1).unwrap();
        assert_eq!(plan.price, 2_700_000);
        let mut weapon = plan.product;
        assert_eq!(weapon.magic_options()[0] >> 32, 3);
        let repairs = std::iter::repeat_with(|| crate::game::alchemy::stones::spend_honor_repair(&mut weapon));
        assert_eq!(repairs.take_while(|&repaired| repaired).count(), 2);
        // The second tab sells no weapons.
        for id in [19641, 19642] {
            let goods = ShopOffer { item_id: id, gold: 1, tokens: vec![], units: 1, honor_points: 10, ..offer() };
            let plan = Purchase::plan(&inventory, 100, &goods, data.find_id(id).unwrap(), 1).unwrap();
            assert_eq!(plan.product.magic, [0; 11]);
        }
    }

    #[test]
    fn selling_uses_vendor_value_and_never_pays_for_unowned_units() {
        let mut inventory = Inventory::new(20);
        let mut gold = GoldPouch::new(1);
        bag(&mut inventory, 17, stack(1, 3, Some(7)));
        bag(&mut inventory, 18, stack(2, 10, None));
        for (slot, count) in [(0, 1), (17, 0), (17, 4), (17, u16::MAX), (18, 1)] {
            assert!(sell(&mut inventory, &mut gold, slot, count).is_err());
        }
        assert_eq!(gold.amount(), 1);
        assert!(inventory.changes().is_empty());
        sell(&mut inventory, &mut gold, 17, 2).unwrap();
        assert_eq!(gold.amount(), 15);
        assert_eq!(
            inventory
                .get_item_at(inventory.slot_from_raw(17).unwrap())
                .unwrap()
                .stack_size(),
            1
        );
        sell(&mut inventory, &mut gold, 17, 1).unwrap();
        assert_eq!(gold.amount(), 22);
        assert!(inventory.get_item_at(inventory.slot_from_raw(17).unwrap()).is_none());
    }

    #[test]
    fn repair_requires_an_equipment_vendor() {
        assert!(can_repair("NPC_CH_SMITH"));
        assert!(can_repair("NPC_SD_M_AREA_ARMOR"));
        assert!(!can_repair("NPC_CH_POTION"));
        assert!(!can_repair("NPC_CH_WAREHOUSE"));
    }
}
