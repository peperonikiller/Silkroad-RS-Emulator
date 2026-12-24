//! The prize draw: a window with offers (B679, 34FA) and entries whose result
//! is known at once (74F6).
use super::claims::Claim;
use super::config::OfferConfig;
use super::doors::{Doors, Host};
use super::rewards::Items;
use super::{collect, schedule, Guest, Hosts, Reply};
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::config::GameConfig;
use crate::game::inventory::checkout::{Draft, Progress, Receipt, Store};
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use rand::{Rng, RngExt};
use silkroad_protocol::prize_draw::{EnterPrizeDraw, PrizeDrawReply, PrizeResult, PrizeTable, PrizeTableRequest, PrizeWindow};

fn table(settings: &GameConfig) -> PrizeTable {
    let items = super::goods();
    PrizeTable { offers: settings.events.prize_draw.offers.iter().filter_map(|offer| offer.listed(items)).collect() }
}

/// The client asks once, when it knows no offers.
pub(super) fn list(
    mut requests: MessageReader<PlayerInputEvent<PrizeTableRequest>>,
    players: Query<&Client>,
    settings: Res<GameConfig>,
) {
    for event in requests.read() {
        if let Ok(client) = players.get(event.player) {
            client.send(table(&settings));
        }
    }
}

/// The window needs the table first. A client that entered the world before the
/// offers existed never asked for it, and a repeated offer changes nothing.
pub(super) fn open_window(client: &Client, settings: &GameConfig, doors: &Doors) {
    if doors.draw.is_none() {
        return;
    }
    let table = table(settings);
    let offers = table.offers.iter().map(|offer| offer.id).collect();
    client.send(table);
    client.send(PrizeWindow { offers });
}

/// Take the costs, roll, and add the prize. Returns whether the player won.
pub(super) fn plan(
    offer: &OfferConfig, draft: &mut Draft, claim: Claim, level: u8, items: Items, rng: &mut impl Rng,
) -> Result<bool, PrizeResult> {
    if !(offer.min_level..=offer.max_level).contains(&level) {
        return Err(PrizeResult::NotAllowed);
    }
    for cost in &offer.costs {
        collect(draft, &cost.item, cost.amount).ok_or(PrizeResult::NotAllowed)?;
    }
    // Try the prize before the roll, so that a full bag says nothing about it.
    offer.prize.give(&mut Draft::new(&draft.inventory, draft.gold), items).map_err(|_| PrizeResult::BagFull)?;
    let won = rng.random::<f64>() < offer.prize.chance;
    if won {
        offer.prize.give(draft, items).map_err(|_| PrizeResult::BagFull)?;
    }
    draft.progress = Some(Progress::Event(claim));
    Ok(won)
}

pub(super) fn enter(
    mut requests: MessageReader<PlayerInputEvent<EnterPrizeDraw>>,
    mut players: Query<(&Client, Guest, &Leveled, &mut PlayerInventory, &GoldPouch)>,
    hosts: Hosts,
    doors: Res<Doors>,
    settings: Res<GameConfig>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok((client, guest, level, mut bag, gold)) = players.get_mut(event.player) else { continue };
        let id = event.input.offer;
        let refuse = |result| client.send(PrizeDrawReply { offer: id, result });
        // Talking ends the selection of the NPC, so the distance decides.
        let near = guest.free() && hosts.iter().any(|(place, host)| *host == Host::SoOk && guest.reaches(place));
        let offer = settings.events.prize_draw.offers.iter().find(|offer| offer.id == id);
        let (Some(offer), Some(claims), true) = (offer, guest.claims, near && doors.draw.is_some()) else {
            refuse(PrizeResult::NotAllowed);
            continue;
        };
        let claim = Claim::daily(&format!("prize-draw:{id}"), offer.daily_limit, schedule::now());
        if bag.busy() {
            continue;
        }
        if !claims.allows(&claim) {
            refuse(PrizeResult::NoEntriesLeft);
            continue;
        }
        let mut draft = Draft::new(&bag, *gold);
        match plan(offer, &mut draft, claim, level.current_level(), super::goods(), &mut rand::rng()) {
            Ok(won) => {
                let receipt = Receipt::Event(Reply::Draw { offer: id, won });
                store.submit(event.player, guest.player, &mut bag, draft, receipt, client);
            },
            Err(result) => refuse(result),
        }
    }
}
