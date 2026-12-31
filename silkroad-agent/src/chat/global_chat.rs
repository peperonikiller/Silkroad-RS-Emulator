//! Global chat scrolls: one scroll carries one line to every player.
//! See docs/systems/global-chat.md.
use super::limits::{chat_line, Throttle};
use super::links::{visible_length, AnnounceLinks, ItemLinks};
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::Health;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::chat::{ChatMessage, ChatSource, ChatTarget, ChatUpdate, GlobalChatText};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use std::time::Duration;

pub(super) const SCROLL: TypeId = TypeId(3, 3, 3, 5);
/// Its line should have another colour, probably 3026 kind 19. That is not
/// certain and the Rust client cannot read it, so it is sent as kind 6.
const VIP_SCROLL: TypeId = TypeId(3, 3, 3, 22);
/// The input field of the client takes no more (00CFD6AB).
const TEXT_LIMIT: usize = 100;

const INVALID_ITEM: u16 = 0x1803;
/// "User is busy."
const BUSY: u16 = 0x181e;
/// "The selected item is unusable." The client has no code for a bad text.
const BAD_TEXT: u16 = 0x183e;
/// "Still have time to reuse the item."
const TOO_SOON: u16 = 0x185b;
/// "Cannot use the selected item while dead."
const DEAD: u16 = 0x1889;

/// A burst of six lines, then one per second, like the other channels.
pub(super) struct ScrollRate(Throttle);

impl Default for ScrollRate {
    fn default() -> Self {
        ScrollRate(Throttle::new(6, Duration::from_secs(1)))
    }
}

pub(super) fn is_scroll(kind: TypeId) -> bool { [SCROLL, VIP_SCROLL].contains(&kind) }

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    is_scroll(item.reference.common.type_id).then_some((slot, item))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<ItemUseRequest>>().add_systems(Update, use_scroll.after(AnnounceLinks));
}

pub(super) fn use_scroll(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut users: Query<(&Client, &Player, &mut PlayerInventory, &Health), Without<Recovery>>,
    listeners: Query<(&Client, &Player)>,
    mut links: ResMut<ItemLinks>,
    time: Res<Time>,
    mut rate: Local<ScrollRate>,
    mut broadcasts: Option<ResMut<crate::game::community::Broadcasts>>,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, health)) = users.get_mut(event.player) else { continue };
        let Some((slot, item)) = scroll_at(&bag, event.input.slot) else { continue };
        let refuse = |error_code| {
            super::web::record(client,"Log","","","Global refused. Check cooldown and inventory.");
            client.send(ItemUseResponse::Failure { error_code })
        };
        if !event.input.is_for(item.reference.common.type_id) {
            refuse(INVALID_ITEM);
            continue;
        }
        if health.is_dead() {
            refuse(DEAD);
            continue;
        }
        if player.character.state != SpawningState::Finished || bag.busy() {
            refuse(BUSY);
            continue;
        }
        let Some(request) = GlobalChatText::parse(&event.input.extra) else {
            refuse(BAD_TEXT);
            continue;
        };
        let chat = ChatMessage {
            target: ChatTarget::Global,
            index: 0,
            contains_link: request.links > 0,
            unknown: 0,
            recipient: None,
            message: request.text,
        };
        let (line, linked) = match links.claim(event.player, &chat) {
            Some((line, items)) => (Some(line), Some(items)),
            None => (chat_line(&chat.message), None),
        };
        let Some(line) = line.filter(|line| visible_length(line) <= TEXT_LIMIT) else {
            refuse(BAD_TEXT);
            continue;
        };
        // Last, so that a refused use costs nothing.
        if !rate.0.allow(player.user.id, time.elapsed()) {
            refuse(TOO_SOON);
            continue;
        }
        if bag.take_from_slot(slot, 1).is_err() {
            refuse(INVALID_ITEM);
            continue;
        }
        client.send(ItemUseResponse::Success {
            slot: event.input.slot,
            remaining_amount: bag.get_item_at(slot).map_or(0, |left| left.stack_size()),
            type_id: event.input.type_id,
        });
        let sender = player.character.name.clone();
        info!(user_id = player.user.id, character = player.character.id, "Global chat scroll used");
        let update = ChatUpdate::new(ChatSource::global(sender), line);
        if let Some(relay) = broadcasts.as_mut() {
            relay.global(&player.character.name, &update.message);
        }
        // The writer too: the client does not show the own line by itself.
        for (listener, _) in listeners.iter().filter(|(_, p)| p.character.state == SpawningState::Finished) {
            if let Some(items) = &linked {
                items.send(listener);
            }
            super::web::record(listener,"Global",&player.character.name,"",&update.message);
            listener.send(update.clone());
        }
    }
}

#[cfg(test)]
#[path = "global_chat_tests.rs"]
mod tests;
