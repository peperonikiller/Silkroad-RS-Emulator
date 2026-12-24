//! Events with a time table and rewards from `[game.events]`. See
//! docs/systems/balloon-event.md, christmas-socks.md and prize-draw.md.
//! Every gift is one checkout transaction: what the player gives, what the
//! player gets, and the count of the day.
use crate::agent::state::PerformingSkill;
use crate::comp::net::Client;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::chest::build_item_content_data;
use crate::game::inventory::checkout::{self, Draft};
use crate::game::recovery::Recovery;
use crate::game::target::{open_npc_shop, player_update_target, Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use bevy::ecs::query::QueryData;
use bevy::prelude::*;
use cgmath::MetricSpace;
use claims::Claims;
use doors::Host;
use silkroad_game_base::{MainInventorySlot, SpawningState};
use silkroad_protocol::balloon::{self as balloon_wire, BalloonReply, BalloonRequest};
use silkroad_protocol::christmas::{GiveSocks, GiveSocksReply, SocksError};
use silkroad_protocol::inventory::InventoryOperationResult;
use silkroad_protocol::prize_draw::{self as draw_wire, EnterPrizeDraw, PrizeDrawReply, PrizeResult, PrizeTableRequest};

mod balloon;
pub(crate) mod claims;
pub(crate) mod config;
mod doors;
mod draw;
// Arenas and the fortress war use more of these two than the events here.
#[allow(dead_code)]
pub(crate) mod rewards;
#[allow(dead_code)]
pub(crate) mod schedule;
mod socks;
mod talk;
#[cfg(test)]
mod tests;

pub(crate) use balloon::claims_item_use;
pub(crate) use doors::HoldsEvent;

pub(super) fn install(app: &mut App) {
    let any = |settings: Res<GameConfig>| {
        let systems = &settings.systems;
        systems.balloon_event || systems.christmas_socks || systems.prize_draw
    };
    let balloon = |settings: Res<GameConfig>| settings.systems.balloon_event;
    let socks = |settings: Res<GameConfig>| settings.systems.christmas_socks;
    let draw = |settings: Res<GameConfig>| settings.systems.prize_draw;
    app.init_resource::<doors::Doors>()
        .init_resource::<balloon::Scores>()
        .add_message::<PlayerInputEvent<BalloonRequest>>()
        .add_message::<PlayerInputEvent<GiveSocks>>()
        .add_message::<PlayerInputEvent<PrizeTableRequest>>()
        .add_message::<PlayerInputEvent<EnterPrizeDraw>>()
        .add_systems(
            Update,
            (
                (doors::label, doors::watch, claims::load, talk::open, talk::choose).chain().run_if(any),
                (balloon::announce, balloon::summon, balloon::press, balloon::settle).chain().run_if(balloon),
                socks::give.run_if(socks),
                (draw::list, draw::enter).chain().run_if(draw),
            )
                .chain()
                .after(checkout::finish)
                .after(player_update_target)
                .after(open_npc_shop),
        )
        .add_systems(PostUpdate, balloon::show.after(super::visibility::player_visibility_update).run_if(balloon));
}

#[cfg(not(test))]
fn goods() -> rewards::Items {
    crate::world::WorldData::items()
}

#[cfg(test)]
fn goods() -> rewards::Items {
    tests::items()
}

/// Bits of the event mask that the client gets when it enters the world.
pub(crate) fn client_flags(settings: &GameConfig) -> u32 {
    let (systems, events) = (&settings.systems, &settings.events);
    let mut flags = 0;
    if systems.balloon_event && events.balloon.planned() {
        flags |= balloon_wire::EVENT_FLAG;
    }
    if systems.prize_draw && events.prize_draw.planned() {
        flags |= draw_wire::EVENT_FLAG;
    }
    flags
}

/// What the player hears once a transaction has an end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) enum Reply {
    /// The Carnival Manager says this line.
    Balloon { line: &'static str },
    Settled(BalloonReply),
    Socks,
    Draw { offer: u32, won: bool },
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        match self {
            Self::Balloon { line } => talk::say(client, line),
            Self::Settled(reply) => client.send(reply),
            Self::Socks => client.send(GiveSocksReply::Success),
            Self::Draw { offer, won } => {
                client.send(PrizeDrawReply { offer, result: if won { PrizeResult::Won } else { PrizeResult::Lost } })
            },
        }
    }

    /// Nothing was stored. The client has no text for that, so it gets the
    /// nearest one that it can show.
    pub(in crate::game) fn reject(&self, client: &Client) {
        match self {
            Self::Balloon { .. } => talk::say(client, talk::BAG_FULL),
            Self::Settled(BalloonReply::Pump(_)) => client.send(balloon::PUMP_FAILED),
            Self::Settled(BalloonReply::Tack(_)) => client.send(balloon::TACK_FAILED),
            Self::Socks => client.send(GiveSocksReply::Failure(SocksError::BagFull)),
            Self::Draw { offer, .. } => client.send(PrizeDrawReply { offer: *offer, result: PrizeResult::NotAllowed }),
        }
    }
}

type Hosts<'w, 's> = Query<'w, 's, (&'static Position, &'static Host)>;

/// Whether the player can act at all, and what is selected.
#[derive(QueryData)]
struct Guest {
    player: &'static Player,
    position: &'static Position,
    health: &'static Health,
    target: Option<&'static Target>,
    claims: Option<&'static Claims>,
    busy: (Has<PendingReturnScroll>, Has<PerformingSkill>, Has<Recovery>),
}

impl GuestItem<'_, '_> {
    fn free(&self) -> bool {
        self.player.character.state == SpawningState::Finished && !self.health.is_dead() && self.busy == (false, false, false)
    }

    /// The selected NPC, if the player stands at it.
    fn visits(&self, hosts: &Hosts) -> Option<(Entity, Host)> {
        let npc = self.target?.entity();
        let (place, host) = hosts.get(npc).ok()?;
        (self.free() && self.reaches(place)).then_some((npc, *host))
    }

    fn reaches(&self, place: &Position) -> bool {
        place.position().distance2(self.position.position().0) < MAX_TARGET_DISTANCE
    }
}

/// Take items from one bag slot of a planned change, and note the packet that
/// shows it. Returns nothing if the slot holds too few.
fn take(draft: &mut Draft, slot: MainInventorySlot, amount: u16) -> Option<()> {
    draft.inventory.take_from_slot(slot, amount).ok()?;
    let raw = slot.as_raw();
    draft.debits.push(match draft.inventory.get_item_at(slot) {
        Some(item) => InventoryOperationResult::success_gain_item(raw, build_item_content_data(item)),
        None => InventoryOperationResult::success_remove_item(raw),
    });
    Some(())
}

/// Take items with this code from the bag, the first slots first.
fn collect(draft: &mut Draft, code: &str, mut amount: u16) -> Option<()> {
    use silkroad_data::DataEntry;
    let mut stacks: Vec<_> = draft
        .inventory
        .items()
        .filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && item.reference.code() == code)
        .map(|(slot, item)| (slot, item.stack_size()))
        .collect();
    stacks.sort_by_key(|(slot, _)| slot.as_raw());
    for (slot, held) in stacks {
        let part = held.min(amount);
        if part > 0 {
            take(draft, slot, part)?;
            amount -= part;
        }
    }
    (amount == 0).then_some(())
}
