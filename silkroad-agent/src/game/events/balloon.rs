//! The balloon event: a balloon from the Carnival Manager, summoned with 704C
//! and pumped up with 7574. The balloon item stays in the bag until the balloon
//! bursts, so a logout loses only the level.
use super::claims::Claim;
use super::config::BalloonConfig;
use super::doors::Doors;
use super::rewards::Items;
use super::schedule::{self, Opening};
use super::{take, Guest, Reply};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::visibility::Visibility;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::game::alchemy::processing::{deposit, output};
use crate::game::chest::build_item_content_data;
use crate::game::companions::Companions;
use crate::game::inventory::checkout::{Draft, Progress, Receipt, Store};
use crate::input::PlayerInputEvent;
use crate::world::monster_data::town_name;
use bevy::prelude::*;
use rand::{Rng, RngExt};
use silkroad_data::DataEntry;
use silkroad_game_base::{Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::balloon::{
    BalloonLevel, BalloonNotice, BalloonReply, BalloonRequest, BalloonSummoned, PumpError, PumpResult, TackError,
    TackResult, TOP_LEVEL,
};
use silkroad_protocol::inventory::{InventoryOperationResult, ItemUseRequest, ItemUseResponse};
use std::collections::{HashMap, HashSet};

pub(super) const GIFT: &str = "balloon-gift";
const FINISHED: &str = "balloon-finished";
const BALLOON_CODE: &str = "ITEM_ETC_E101216_BALLOON_";
const UNICORN: &str = "ITEM_ETC_E101216_BALLOON_UNICORN";
const BALLOONS: [&str; 5] = [
    "ITEM_ETC_E101216_BALLOON_RAINBOW",
    "ITEM_ETC_E101216_BALLOON_TREASUREBOX",
    "ITEM_ETC_E101216_BALLOON_UFO",
    "ITEM_ETC_E101216_BALLOON_POTION",
    UNICORN,
];
/// eventfestivaldata.txt allows Jangan and Constantinople.
const TOWNS: [&str; 2] = ["Town_Jangan", "Town_Cons"];

// Texts of B04C (00CDE110).
const INVALID_ITEM: u16 = 0x1803;
const BUSY: u16 = 0x181e;
const WRONG_PLACE: u16 = 0x1905;
const PET_IS_OUT: u16 = 0x1906;
const NOT_NOW: u16 = 0x190b;

/// These two close the window. No other code is safe to send.
pub(super) const PUMP_FAILED: BalloonReply = BalloonReply::Pump(PumpResult::Failed(PumpError::BagFull));
pub(super) const TACK_FAILED: BalloonReply = BalloonReply::Tack(TackResult::Failed(TackError::BagFull));

#[derive(Component, Debug)]
pub(super) struct Balloon {
    item: u32,
    level: u8,
    /// A button that waits, because the bag may be locked for a moment.
    pressed: Option<BalloonRequest>,
    over: bool,
    /// Who sees the balloon, and the level that they see.
    viewers: HashSet<Entity>,
    shown: u8,
}

impl Balloon {
    pub(super) fn new(item: u32) -> Self {
        Self { item, level: 1, pressed: None, over: false, viewers: HashSet::new(), shown: 1 }
    }
}

/// Points of the current opening. They only fill the score window, so they are
/// not stored.
#[derive(Resource, Default)]
pub(super) struct Scores {
    opening: Option<Opening>,
    best: u32,
    own: HashMap<u32, u32>,
}

impl Scores {
    /// Returns the best score if this character has just raised it.
    fn add(&mut self, character: u32, points: u32) -> Option<u32> {
        let own = self.own.entry(character).or_default();
        *own += points;
        (*own > self.best).then(|| {
            self.best = *own;
            self.best
        })
    }
}

pub(super) fn finished_today(settings: &BalloonConfig) -> Claim {
    Claim::daily(FINISHED, settings.daily_limit, schedule::now())
}

/// Plan one balloon for the bag. Returns the line that the NPC says.
pub(super) fn hand_out(draft: &mut Draft, items: Items, gift: Claim, rng: &mut impl Rng) -> Option<&'static str> {
    let code = BALLOONS[rng.random_range(0..BALLOONS.len())];
    let mut touched = Vec::new();
    deposit(&mut draft.inventory, output(items, code).ok()?, 1, &mut touched).ok()?;
    for raw in touched {
        let slot = draft.inventory.slot_from_raw(raw).ok()?;
        let content = build_item_content_data(draft.inventory.get_item_at(slot)?);
        draft.debits.push(InventoryOperationResult::success_gain_item(raw, content));
    }
    draft.progress = Some(Progress::Event(gift));
    let unicorn = code == UNICORN;
    Some(if unicorn { "SN_TALK_QEV_CH_EVENT_CLOWN_101216_C" } else { "SN_TALK_QEV_CH_EVENT_CLOWN_101216_C_1" })
}

fn balloon_at(bag: &Inventory, raw: u8) -> Option<&Item> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = bag.get_item_at(slot)?;
    item.reference.code().starts_with(BALLOON_CODE).then_some(item)
}

fn slot_of(bag: &Inventory, balloon: u32) -> Option<MainInventorySlot> {
    let mut slots = bag.items().filter(|(slot, _)| matches!(slot, MainInventorySlot::Bag(_)));
    slots.find(|(_, held)| held.reference.common.ref_id == balloon).map(|(slot, _)| slot)
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    balloon_at(bag, request.slot).is_some()
}

fn everyone<'a>(players: impl Iterator<Item = (&'a Client, &'a Player)>) -> impl Iterator<Item = (&'a Client, u32)> {
    players.filter(|(_, player)| player.character.state == SpawningState::Finished).map(|(client, player)| (client, player.character.id))
}

/// Tell everyone about the start, and about the end with the scores.
pub(super) fn announce(doors: Res<Doors>, mut scores: ResMut<Scores>, players: Query<(&Client, &Player)>) {
    if doors.balloon == scores.opening {
        return;
    }
    if scores.opening.is_some() {
        for (client, character) in everyone(players.iter()) {
            client.send(BalloonNotice::Ended);
            if let Some(&own) = scores.own.get(&character) {
                client.send(BalloonNotice::Scores { best: scores.best, own });
            }
        }
    }
    *scores = Scores { opening: doors.balloon, ..Default::default() };
    if doors.balloon.is_some() {
        for (client, _) in everyone(players.iter()) {
            client.send(BalloonNotice::Started);
        }
    }
}

pub(super) fn summon(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    players: Query<(&Client, Guest, &PlayerInventory, Has<Balloon>)>,
    companions: Option<Res<Companions>>,
    doors: Res<Doors>,
    settings: Res<GameConfig>,
    mut cmd: Commands,
) {
    let mut summoned = HashSet::new();
    for event in requests.read() {
        let Ok((client, guest, bag, has_balloon)) = players.get(event.player) else { continue };
        let Some(held) = balloon_at(bag, event.input.slot) else { continue };
        let reference = held.reference;
        let refusal = if event.input.type_id != reference.common.type_id.to_packed_le_bytes() || !event.input.extra.is_empty() {
            Some(INVALID_ITEM)
        } else if !guest.free() || bag.busy() {
            Some(BUSY)
        } else if has_balloon || summoned.contains(&event.player) || doors.balloon.is_none() {
            Some(NOT_NOW)
        } else if !guest.claims.is_some_and(|claims| claims.allows(&finished_today(&settings.events.balloon))) {
            Some(NOT_NOW)
        } else if !town_name(guest.position.position().region()).is_some_and(|town| TOWNS.contains(&town)) {
            Some(WRONG_PLACE)
        } else if companions.as_ref().is_some_and(|companions| companions.accompany(event.player)) {
            Some(PET_IS_OUT)
        } else {
            None
        };
        if let Some(error_code) = refusal {
            client.send(ItemUseResponse::Failure { error_code });
            continue;
        }
        summoned.insert(event.player);
        // Nothing is used up yet, so the whole stack is left.
        let remaining_amount = held.stack_size();
        client.send(ItemUseResponse::Success { slot: event.input.slot, remaining_amount, type_id: event.input.type_id });
        let item = reference.common.ref_id;
        client.send(BalloonSummoned::Own { item });
        cmd.entity(event.player).try_insert(Balloon::new(item));
    }
}

/// One button at a time. A repeated click before the answer changes nothing.
pub(super) fn press(mut requests: MessageReader<PlayerInputEvent<BalloonRequest>>, mut players: Query<&mut Balloon>) {
    for event in requests.read() {
        if let Ok(mut balloon) = players.get_mut(event.player) {
            balloon.pressed.get_or_insert(event.input);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Grown(u8),
    /// The balloon is gone. A gift belongs to the level, or nothing if it burst.
    Over { gift: Option<u8>, reply: BalloonReply },
}

/// `roll` is at least 0 and less than 1.
pub(super) fn step(settings: &BalloonConfig, level: u8, request: BalloonRequest, roll: f64) -> Step {
    if request == BalloonRequest::Tack {
        return Step::Over { gift: Some(level), reply: BalloonReply::Tack(TackResult::Done) };
    }
    let chance = settings.chances.get(usize::from(level) - 1).copied().unwrap_or(0.0);
    let grown = |level, points| BalloonReply::Pump(PumpResult::Grown { level, points });
    match level + 1 {
        _ if roll >= chance => {
            Step::Over { gift: None, reply: BalloonReply::Pump(PumpResult::Failed(PumpError::Burst { level })) }
        },
        TOP_LEVEL => Step::Over { gift: Some(TOP_LEVEL), reply: grown(TOP_LEVEL, Some(settings.points)) },
        next => Step::Grown(next),
    }
}

/// Plan the end of a balloon: its item leaves the bag, the gift comes in and
/// the day counts it. Returns nothing if the item is gone or nothing fits.
pub(super) fn finish(
    settings: &BalloonConfig, draft: &mut Draft, item: u32, gift: Option<u8>, items: Items, rng: &mut impl Rng,
) -> Option<()> {
    let slot = slot_of(&draft.inventory, item)?;
    take(draft, slot, 1)?;
    let rewards = gift.and_then(|level| settings.rewards.get(usize::from(level) - 1));
    if let Some(reward) = rewards.and_then(|rewards| rewards.draw(rng)) {
        reward.give(draft, items).ok()?;
    }
    draft.progress = Some(Progress::Event(finished_today(settings)));
    Some(())
}

pub(super) fn settle(
    mut players: Query<(Entity, &Client, &Player, &mut PlayerInventory, &GoldPouch, &mut Balloon)>,
    everybody: Query<(&Client, &Player)>,
    settings: Res<GameConfig>,
    mut scores: ResMut<Scores>,
    mut store: Store,
) {
    for (entity, client, player, mut bag, gold, mut balloon) in &mut players {
        // A button waits while another change of the bag is stored.
        if balloon.over || balloon.pressed.is_none() || bag.busy() || player.character.state != SpawningState::Finished {
            continue;
        }
        let Some(request) = balloon.pressed.take() else { continue };
        let settings = &settings.events.balloon;
        // Otherwise a player could put the item away, pump without a risk and
        // bring it back for the gift.
        if slot_of(&bag, balloon.item).is_none() {
            balloon.over = true;
            client.send(if request == BalloonRequest::Pump { PUMP_FAILED } else { TACK_FAILED });
            continue;
        }
        let mut rng = rand::rng();
        match step(settings, balloon.level, request, rng.random()) {
            Step::Grown(level) => {
                balloon.level = level;
                client.send(BalloonReply::Pump(PumpResult::Grown { level, points: None }));
            },
            Step::Over { gift, reply } => {
                balloon.over = true;
                let mut draft = Draft::new(&bag, *gold);
                let receipt = Reply::Settled(reply);
                if finish(settings, &mut draft, balloon.item, gift, super::goods(), &mut rng).is_none() {
                    receipt.reject(client);
                    continue;
                }
                store.submit(entity, player, &mut bag, draft, Receipt::Event(receipt), client);
                if gift == Some(TOP_LEVEL) && scores.opening.is_some() {
                    if let Some(best) = scores.add(player.character.id, settings.points.into()) {
                        for (client, _) in everyone(everybody.iter()) {
                            client.send(BalloonNotice::BestScore { best });
                        }
                    }
                }
            },
        }
    }
}

/// Show each balloon to the players around, after their client got the player
/// who holds it.
pub(super) fn show(
    mut owners: Query<(Entity, &GameEntity, &Player, &mut Balloon)>,
    watchers: Query<(Entity, &Client, &Visibility, &Player)>,
    mut cmd: Commands,
) {
    for (owner, identity, player, mut balloon) in &mut owners {
        // The client drops its balloon when it loads another place.
        let travelling = player.character.state != SpawningState::Finished;
        if travelling || balloon.over {
            cmd.entity(owner).try_remove::<Balloon>();
        }
        if travelling {
            continue;
        }
        let update = |level| BalloonLevel { player: identity.unique_id, item: balloon.item, level };
        let level = if balloon.over { 0 } else { balloon.level };
        let mut viewers = HashSet::new();
        for (viewer, client, visibility, watcher) in &watchers {
            let sees = watcher.character.state == SpawningState::Finished
                && viewer != owner
                && visibility.entities_in_radius.iter().any(|seen| seen.0 == owner);
            if !sees {
                continue;
            }
            viewers.insert(viewer);
            let known = balloon.viewers.contains(&viewer);
            if !known && level > 0 {
                client.send(BalloonSummoned::Other { player: identity.unique_id, item: balloon.item });
            }
            if (known && level != balloon.shown) || (!known && level > 1) {
                client.send(update(level));
            }
        }
        balloon.viewers = viewers;
        balloon.shown = level;
    }
}

#[cfg(test)]
pub(super) fn level_of(balloon: &Balloon) -> (u8, bool) {
    (balloon.level, balloon.over)
}
