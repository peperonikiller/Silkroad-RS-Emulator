//! Item links in chat lines. The switch is `item-links`. While it is off the
//! requests are ignored and chat lines lose their link marks, as before.
//! See docs/systems/item-links.md.
use super::limits::{chat_line, Throttle};
use super::system::handle_chat;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::config::GameConfig;
use crate::game::chest::build_item_content_data;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_game_base::MainInventorySlot;
use silkroad_protocol::chat::ChatMessage;
use silkroad_protocol::inventory::RentInfo;
use silkroad_protocol::item_link::{
    ItemLinkAnnounce, ItemLinkCreate, ItemLinkCreated, LinkedItem, LinkedItems, LINKS_PER_LINE, LINK_END, LINK_START,
};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

/// Links that one player can still use. Older ones expire. Local choice.
const KEPT_LINKS: usize = 16;
/// Announced lines that wait for their chat line. The client sends the line
/// right after the announcement. Local choice.
const WAITING_LINES: usize = 4;
/// The first bag position on the wire. Worn items cannot be linked.
const FIRST_BAG_SLOT: u8 = 17;
/// The client drops this code without showing it (00DBDFA0).
const REFUSED: u16 = 0;
/// Longest item name that is sent back, in characters. Local choice.
const NAME_LIMIT: usize = 64;

#[derive(Default)]
struct Shelf {
    items: VecDeque<LinkedItem>,
    waiting: VecDeque<ItemLinkAnnounce>,
}

#[derive(Resource, Default)]
pub(crate) struct ItemLinks {
    last: u64,
    shelves: HashMap<Entity, Shelf>,
}

impl ItemLinks {
    fn create(&mut self, player: Entity, item: impl FnOnce(u64) -> LinkedItem) -> u64 {
        self.last += 1;
        let shelf = self.shelves.entry(player).or_default();
        shelf.items.push_back(item(self.last));
        while shelf.items.len() > KEPT_LINKS {
            shelf.items.pop_front();
        }
        self.last
    }

    fn announce(&mut self, player: Entity, line: &ItemLinkAnnounce) {
        let Some(shelf) = self.shelves.get_mut(&player) else { return };
        let owned = line.links.iter().all(|link| shelf.items.iter().any(|item| item.link == *link));
        if line.links.is_empty() || line.links.len() > LINKS_PER_LINE || !owned {
            return;
        }
        shelf.waiting.push_back(line.clone());
        while shelf.waiting.len() > WAITING_LINES {
            shelf.waiting.pop_front();
        }
    }

    /// The cleaned text of a chat line and the items it links. Only links that
    /// this player announced for this line survive.
    pub(super) fn claim(&mut self, player: Entity, chat: &ChatMessage) -> Option<(String, LinkedItems)> {
        let used = marks(&chat.message);
        let shelf = self.shelves.get_mut(&player)?;
        if used.is_empty() || used.len() > LINKS_PER_LINE {
            return None;
        }
        let found = shelf.waiting.iter().position(|line| {
            line.target == chat.target && line.recipient == chat.recipient && used.iter().all(|id| line.links.contains(id))
        })?;
        shelf.waiting.drain(..=found);
        let mut items: Vec<LinkedItem> = Vec::new();
        for link in &used {
            if items.iter().all(|item| item.link != *link) {
                items.push(shelf.items.iter().find(|item| item.link == *link)?.clone());
            }
        }
        Some((linked_line(&chat.message)?, LinkedItems::Success { items }))
    }
}

/// Splits off a link at the start of the text: its ID and the rest.
fn mark(text: &str) -> Option<(u64, &str)> {
    let (digits, rest) = text.strip_prefix(LINK_START)?.split_once(LINK_END)?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, rest))
}

fn marks(text: &str) -> Vec<u64> {
    text.match_indices(LINK_START).filter_map(|(at, _)| mark(&text[at..])).map(|(link, _)| link).collect()
}

/// Same rules as [`chat_line`], but whole link marks stay.
fn linked_line(text: &str) -> Option<String> {
    chat_line(text)?;
    let mut line = String::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((link, after)) = mark(rest) {
            line.push_str(&clean(&std::mem::take(&mut plain)));
            line.push_str(&format!("{LINK_START}{link}{LINK_END}"));
            rest = after;
        } else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    line.push_str(&clean(&plain));
    Some(line)
}

/// A part between two links may be blank, which is no reason to refuse it.
fn clean(part: &str) -> String {
    chat_line(part).unwrap_or_else(|| " ".repeat(part.chars().filter(|c| c.is_whitespace()).count()))
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<ItemLinks>()
        .add_message::<PlayerInputEvent<ItemLinkCreate>>()
        .add_message::<PlayerInputEvent<ItemLinkAnnounce>>()
        .add_systems(
            Update,
            serve.before(handle_chat).run_if(|config: Res<GameConfig>| config.systems.item_links),
        );
}

struct LinkRate(Throttle);

impl Default for LinkRate {
    fn default() -> Self {
        LinkRate(Throttle::new(6, Duration::from_secs(1)))
    }
}

fn serve(
    mut created: MessageReader<PlayerInputEvent<ItemLinkCreate>>,
    mut announced: MessageReader<PlayerInputEvent<ItemLinkAnnounce>>,
    players: Query<(&Client, &Player, &PlayerInventory)>,
    mut links: ResMut<ItemLinks>,
    time: Res<Time>,
    mut rate: Local<LinkRate>,
) {
    if links.shelves.keys().any(|&player| !players.contains(player)) {
        links.shelves.retain(|&player, _| players.contains(player));
    }
    for request in created.read() {
        let Ok((client, player, inventory)) = players.get(request.player) else {
            continue;
        };
        let item = u8::try_from(request.input.slot)
            .ok()
            .filter(|&slot| slot >= FIRST_BAG_SLOT)
            .and_then(|slot| MainInventorySlot::from_raw(slot).ok())
            .and_then(|slot| inventory.get_item_at(slot));
        let Some(item) = item.filter(|_| rate.0.allow(player.user.id, time.elapsed())) else {
            client.send(ItemLinkCreated::Failure { code: REFUSED });
            continue;
        };
        let content = build_item_content_data(item);
        let link = links.create(request.player, |link| LinkedItem { link, rent: RentInfo::Empty, content });
        // Only this player sees the name. Everybody else reads it from the item.
        let name = request.input.name.chars().filter(|c| !c.is_control()).take(NAME_LIMIT).collect();
        client.send(ItemLinkCreated::Success { link, name });
    }
    for request in announced.read() {
        if players.contains(request.player) {
            links.announce(request.player, &request.input);
        }
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
