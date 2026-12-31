//! So-Ok's native menu entry is independent of her quest dialogue and prize draw.
use super::doors::{Doors, Host};
use super::rewards::{Items, Reward};
use super::{collect, schedule, Guest, Hosts, Reply};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::config::GameConfig;
use crate::game::inventory::checkout::{Draft, Receipt, Store};
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::christmas::{SockReply, SockRequest, NPC_MENU_BIT_SOCKS};

pub(super) const SOCK: &str = "ITEM_ETC_E041225_RED_SOCKS";
const BIT: u64 = 1 << NPC_MENU_BIT_SOCKS;

pub(super) fn menu(mask: u64, open: bool) -> u64 {
    if open { mask | BIT } else { mask & !BIT }
}

/// Discard the entire draft on error. A last sock frees a slot for the gift.
pub(super) fn plan(draft: &mut Draft, gift: &Reward, items: Items) -> Result<(), SockReply> {
    collect(draft, SOCK, 1).ok_or(SockReply::Failure(3))?;
    gift.give(draft, items).map_err(|_| SockReply::Failure(4))
}

pub(super) fn exchange(
    mut requests: MessageReader<PlayerInputEvent<SockRequest>>,
    mut players: Query<(&Client, Guest, &mut PlayerInventory, &GoldPouch)>,
    hosts: Hosts,
    menus: Query<&NPC>,
    doors: Res<Doors>,
    settings: Res<GameConfig>,
    mut store: Store,
) {
    let event = &settings.events.christmas_socks;
    for request in requests.read() {
        // The menu clock is cached. Recheck the exact cutoff when spending an item.
        if !doors.socks || !event.open(schedule::now()) {
            continue;
        }
        let Ok((client, guest, mut bag, gold)) = players.get_mut(request.player) else { continue };
        let Some((npc, Host::SoOk)) = guest.visits(&hosts) else { continue };
        if bag.busy() || !menus.get(npc).is_ok_and(|menu| menu.option_mask & BIT != 0) {
            continue;
        }
        // A validated table totals one. Cover a rounding gap at its upper edge.
        let Some(gift) = event.gifts.draw(&mut rand::rng()).or_else(|| event.gifts.0.last()) else { continue };
        let mut draft = Draft::new(&bag, *gold);
        match plan(&mut draft, gift, super::goods()) {
            Ok(()) => {
                store.submit(request.player, guest.player, &mut bag, draft, Receipt::Event(Reply::Socks), client);
            },
            Err(error) => client.send(error),
        }
    }
}
