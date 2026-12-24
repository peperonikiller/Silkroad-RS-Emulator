//! So-Ok takes one red sock and gives something back (70ED).
use super::claims::Claim;
use super::config::SocksConfig;
use super::doors::{Doors, Host};
use super::rewards::Items;
use super::{collect, schedule, Guest, Hosts, Reply};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::config::GameConfig;
use crate::game::inventory::checkout::{Draft, Progress, Receipt, Store};
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use rand::Rng;
use silkroad_protocol::christmas::{GiveSocks, GiveSocksReply, SocksError};

pub(super) const SOCKS: &str = "ITEM_ETC_E041225_RED_SOCKS";

pub(super) fn plan(
    settings: &SocksConfig, draft: &mut Draft, claim: Claim, items: Items, rng: &mut impl Rng,
) -> Result<(), SocksError> {
    collect(draft, SOCKS, 1).ok_or(SocksError::NoSocks)?;
    settings.rewards.all_fit(draft, items).map_err(|_| SocksError::BagFull)?;
    if let Some(reward) = settings.rewards.draw(rng) {
        reward.give(draft, items).map_err(|_| SocksError::BagFull)?;
    }
    draft.progress = Some(Progress::Event(claim));
    Ok(())
}

pub(super) fn give(
    mut requests: MessageReader<PlayerInputEvent<GiveSocks>>,
    mut players: Query<(&Client, Guest, &mut PlayerInventory, &GoldPouch)>,
    hosts: Hosts,
    doors: Res<Doors>,
    settings: Res<GameConfig>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok((client, guest, mut bag, gold)) = players.get_mut(event.player) else { continue };
        let settings = &settings.events.christmas_socks;
        let at_host = guest.visits(&hosts).is_some_and(|(_, host)| host == Host::SoOk);
        let claim = Claim::daily("christmas-socks", settings.daily_limit, schedule::now());
        // The client knows only two refusals. "No socks" also stands for a closed
        // event and for a day on which the player got every gift already.
        let allowed = at_host && doors.socks.is_some() && guest.claims.is_some_and(|claims| claims.allows(&claim));
        // A second click while the first one is stored gets the answer of the first.
        if allowed && bag.busy() {
            continue;
        }
        let mut draft = Draft::new(&bag, *gold);
        let planned = if allowed { plan(settings, &mut draft, claim, super::goods(), &mut rand::rng()) } else { Err(SocksError::NoSocks) };
        match planned {
            Ok(()) => store.submit(event.player, guest.player, &mut bag, draft, Receipt::Event(Reply::Socks), client),
            Err(error) => client.send(GiveSocksReply::Failure(error)),
        }
    }
}
