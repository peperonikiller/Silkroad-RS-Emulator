use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::input::PlayerInputEvent;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use rand::{rng, RngExt};
use silkroad_data::DataEntry;
use silkroad_definitions::type_id::{ObjectConsumable, ObjectItem, ObjectType};
use silkroad_game_base::{Item, ItemTypeData};
use silkroad_protocol::inventory::{InventoryOperationResult, ItemUseResponse};
use silkroad_protocol::magic_pop::{
    MagicPopOpenRequest, MagicPopOpenResponse, MagicPopPlayRequest, MagicPopPlayResponse,
};

pub(crate) fn handle_magic_pop_open(
    mut reader: MessageReader<PlayerInputEvent<MagicPopOpenRequest>>,
    players: Query<&Client>,
    lookup: Res<EntityLookup>,
) {
    for event in reader.read() {
        let Ok(client) = players.get(event.player) else {
            continue;
        };

        if lookup.get_entity_for_id(event.input.npc_unique_id).is_none() {
            client.send(MagicPopOpenResponse::failure(0x1803));
            continue;
        }

        tracing::info!(
            player = ?event.player,
            npc_unique_id = event.input.npc_unique_id,
            "Player opened Magic Pop / Gacha window"
        );
        client.send(MagicPopOpenResponse::success());
    }
}

pub(crate) fn handle_magic_pop_play(
    mut reader: MessageReader<PlayerInputEvent<MagicPopPlayRequest>>,
    mut players: Query<(&Client, &mut PlayerInventory)>,
) {
    for event in reader.read() {
        let Ok((client, mut inventory)) = players.get_mut(event.player) else {
            continue;
        };

        if inventory.busy() {
            client.send(MagicPopPlayResponse::Failure { error_code: 0x181E });
            continue;
        }
        let raw_slot = event.input.card_slot & 0x7F;
        let Ok(slot) = inventory.slot_from_raw(raw_slot) else {
            client.send(MagicPopPlayResponse::Failure { error_code: 0x1803 });
            continue;
        };

        let Some(item) = inventory.get_item_at(slot) else {
            client.send(MagicPopPlayResponse::Failure { error_code: 0x1803 });
            continue;
        };

        // Validate that this item is a Gacha Card
        let code = item.reference.code();
        let is_gacha_card = code.contains("GACHA_CARD")
            || code.contains("MAGIC_POP")
            || matches!(
                ObjectType::from_type_id(&item.reference.common.type_id),
                Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::MagicPop(_))))
            );

        if !is_gacha_card {
            tracing::warn!(
                player = ?event.player,
                slot = raw_slot,
                item = code,
                "Magic Pop Play rejected: item is not a Gacha Card"
            );
            client.send(MagicPopPlayResponse::Failure { error_code: 0x1803 });
            continue;
        }

        let type_id = item.reference.common.type_id;

        // Deduct 1 card from player inventory
        if inventory.take_from_slot(slot, 1).is_err() {
            client.send(MagicPopPlayResponse::Failure { error_code: 0x1803 });
            continue;
        }

        let remaining = inventory.get_item_at(slot).map_or(0, Item::stack_size);
        client.send(ItemUseResponse::Success {
            slot: raw_slot,
            remaining_amount: remaining,
            type_id: type_id.to_packed_le_bytes(),
        });

        // Roll lottery: 20% win chance
        let mut rng = rng();
        let won = rng.random_range(0..100) < 20;

        if won && event.input.target_item_ref_id != 0 {
            if let Some(target_def) = WorldData::items().find_id(event.input.target_item_ref_id) {
                let object_type = ObjectType::from_type_id(&target_def.common.type_id);
                let is_equipment = matches!(object_type, Some(ObjectType::Item(ObjectItem::Equippable(_))));
                let type_data = if is_equipment {
                    ItemTypeData::Equipment { upgrade_level: 0, durability: None }
                } else {
                    ItemTypeData::Consumable { amount: 1 }
                };
                let reward_item = Item {
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    reference: target_def,
                    variance: if is_equipment { Some(0) } else { None },
                    type_data,
                };
                if let Some(stacks) = inventory.add_pickup(reward_item) {
                    for (slot, stack) in stacks {
                        client.send(InventoryOperationResult::success_gain_item(
                            slot.into(), crate::game::chest::build_item_content_data(&stack),
                        ));
                    }
                }
            }

            tracing::info!(
                player = ?event.player,
                target_item = event.input.target_item_ref_id,
                "Magic Pop WIN!"
            );
            client.send(MagicPopPlayResponse::Success { win_result: 1 });
        } else {
            tracing::info!(
                player = ?event.player,
                target_item = event.input.target_item_ref_id,
                "Magic Pop lose"
            );
            client.send(MagicPopPlayResponse::Success { win_result: 2 });
        }
    }
}

