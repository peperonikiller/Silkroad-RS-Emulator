//! The balloon event: a balloon from the Carnival Manager, summoned with 704C
//! and pumped up with 7574. The balloon item stays in the bag until the balloon
//! bursts, so a logout loses only the level.
use super::claims::{Claim, Claims};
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
use crate::game::alchemy::processing::output;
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
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use std::collections::{HashMap, HashSet};

pub(super) const GIFT: &str = "balloon-gift";
const FINISHED: &str = "balloon-finished";
const RUBBER: &str = "ITEM_ETC_E101216_RUBBER";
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
    slot: u8,
    level: u8,
    /// A button that waits, because the bag may be locked for a moment.
    pressed: Option<BalloonRequest>,
    over: bool,
    /// Who sees the balloon, and the level that they see.
    viewers: HashSet<Entity>,
    shown: u8,
}

impl Balloon {
    pub(super) fn new(item: u32, slot: u8) -> Self {
        Self { item, slot, level: 1, pressed: None, over: false, viewers: HashSet::new(), shown: 1 }
    }
}

/// The client shows the best score and one's own (3573). Source both from
/// committed event claims, including scores earned before a server restart.
#[derive(Resource, Default)]
pub(super) struct Scores {
    giveaway: Option<Opening>,
    best: u32,
    shown: HashMap<Entity, (u32, u32)>,
    refresh: Option<tokio::sync::oneshot::Receiver<Result<i32, sqlx::Error>>>,
    next: std::time::Duration,
}

fn score_key(settings: &BalloonConfig) -> String {
    format!("balloon-score-{}", settings.season)
}

pub(super) fn ranking(
    doors: Res<Doors>, mut scores: ResMut<Scores>, settings: Res<GameConfig>, tasks: Res<crate::tasks::TaskCreator>,
    pool: Res<crate::ext::DbPool>, clock: Res<Time<Real>>, players: Query<(Entity, &Client, &Player, &Claims)>,
) {
    if doors.balloon.is_none() { return; }
    let key = score_key(&settings.events.balloon);
    if clock.elapsed() >= scores.next && scores.refresh.is_none() {
        let pool = (**pool).clone();
        let event = key.clone();
        scores.refresh = Some(tasks.create_task(async move {
            sqlx::query_scalar("SELECT COALESCE(MAX(uses),0) FROM character_event_claims WHERE event=$1")
                .bind(event).fetch_one(&pool).await
        }));
        scores.next = clock.elapsed() + std::time::Duration::from_secs(30);
    }
    if let Some(pending) = scores.refresh.as_mut() {
        match pending.try_recv() {
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {},
            result => {
                match result {
                    Ok(Ok(best)) => scores.best = scores.best.max(best.max(0) as u32),
                    failure => tracing::warn!(?failure, "could not load carnival leader"),
                }
                scores.refresh = None;
            }
        }
    }
    for (_, _, _, claims) in &players { scores.best = scores.best.max(claims.points(&key)); }
    let best = scores.best;
    scores.shown.retain(|entity, _| players.get(*entity).is_ok_and(|(_,_,p,_)| p.character.state == SpawningState::Finished));
    for (entity, client, player, claims) in &players {
        if player.character.state != SpawningState::Finished { continue; }
        let own = claims.points(&key);
        let was = scores.shown.insert(entity, (best, own));
        if was != Some((best, own)) && best > 0 {
            client.send(BalloonNotice::Scores { best, own });
            if was.is_some_and(|(old, _)| old < best) {
                client.send(BalloonNotice::BestScore { best });
            }
        }
    }
}

pub(super) fn finished_today(settings: &BalloonConfig) -> Claim {
    Claim::daily(FINISHED, settings.daily_limit, schedule::now())
}

fn give(draft: &mut Draft, items: Items, code: &str) -> Option<()> {
    super::rewards::Reward::item(code, 1, 1.0).give(draft, items).ok()
}

pub(super) fn hand_out(draft: &mut Draft, items: Items, gift: Claim, rng: &mut impl Rng) -> Option<&'static str> {
    for _ in 0..2 {
        give(draft, items, BALLOONS[rng.random_range(0..4)])?;
    }
    draft.progress = Some(Progress::Event(gift));
    Some("SN_TALK_QEV_CH_EVENT_CLOWN_101216_C_1")
}

pub(super) fn eligible(settings: &BalloonConfig, level: u8, monster: u8, roll: f64) -> bool {
    level.abs_diff(monster) <= settings.level_gap && roll < settings.rubber_chance
}

pub(super) fn rubber_drops(
    mut deaths: MessageReader<crate::event::EntityDeath>, doors: Res<Doors>, settings: Res<GameConfig>,
    monsters: Query<(&crate::comp::pos::Position, &crate::comp::monster::SpawnedBy), With<crate::comp::monster::Monster>>,
    players: Query<&crate::comp::exp::Leveled, With<Player>>, parties: Res<crate::game::party::Parties>,
    mut drops: MessageWriter<crate::game::drop::SpawnDrop>,
) {
    use crate::comp::monster::SpawnedBy;
    for death in deaths.read() {
        if doors.balloon.is_none() { continue; }
        let Some(killer) = death.killer else { continue };
        let Ok(level) = players.get(killer.0) else { continue };
        let Ok((pos, SpawnedBy::Spawner(_) | SpawnedBy::None)) = monsters.get(death.died.0) else { continue };
        let Some(data) = crate::world::WorldData::characters().find_id(death.died.1.ref_id) else { continue };
        if !eligible(&settings.events.balloon, level.current_level(), data.level, rand::rng().random()) { continue; }
        let Ok(item) = output(super::goods(), RUBBER) else { continue };
        let shared_party = parties.loot_party(killer.0);
        drops.write(crate::game::drop::SpawnDrop {
            item, origin: *pos, fallback_y: pos.position().y, owner: death.killer.filter(|_| shared_party.is_none()),
            shared_party, quest_id: None, trader: None,
        });
    }
}

/// The Carnival counts this quest item in the bag without a journal entry.
pub(crate) fn is_carnival_rubber(item: &Item) -> bool {
    item.reference.code() == RUBBER
}

fn rubber_count(bag: &Inventory) -> u32 {
    bag.items().filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && is_carnival_rubber(item))
        .map(|(_, item)| u32::from(item.stack_size())).sum()
}

pub(super) fn has_rubber(bag: &Inventory) -> bool { rubber_count(bag) >= 10 }

/// The native choice says "Exchange all". Only submit the draft if every
/// complete group fits. Never charge for a remainder or a failed exchange.
pub(super) fn exchange(draft: &mut Draft, items: Items) -> Option<&'static str> {
    let count = rubber_count(&draft.inventory) / 10;
    if count == 0 { return None; }
    super::collect(draft, RUBBER, u16::try_from(count * 10).ok()?)?;
    for _ in 0..count { give(draft, items, UNICORN)?; }
    Some("SN_TALK_QEV_CH_EVENT_CLOWN_101216_C")
}

pub(super) fn points(settings: &BalloonConfig, code: &str) -> Option<u8> {
    let index = BALLOONS.iter().position(|&name| name == code)?;
    Some((usize::from(settings.points) * (5 - index) / 5) as u8)
}

fn balloon_at(bag: &Inventory, raw: u8) -> Option<&Item> {
    let slot = bag.slot_from_raw(raw & 0x7f).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = bag.get_item_at(slot)?;
    BALLOONS.contains(&item.reference.code()).then_some(item)
}

fn slot_of(bag: &Inventory, balloon: &Balloon) -> Option<MainInventorySlot> {
    // Jooa can hand out two identical balloons. Only spend the one selected.
    let slot = bag.slot_from_raw(balloon.slot).ok()?;
    let held = bag.get_item_at(slot)?;
    (held.reference.common.ref_id == balloon.item).then_some(slot)
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    balloon_at(bag, request.slot).is_some()
}

/// The native START and END texts refer to the ten-minute giveaway only.
/// Trading rubber, inflating balloons and scoring remain open in between.
pub(super) fn announce(doors: Res<Doors>, mut scores: ResMut<Scores>, players: Query<(&Client, &Player)>) {
    if doors.giveaway == scores.giveaway { return; }
    for (client, player) in &players {
        if player.character.state != SpawningState::Finished { continue; }
        if scores.giveaway.is_some() { client.send(BalloonNotice::Ended); }
        if doors.giveaway.is_some() { client.send(BalloonNotice::Started); }
    }
    scores.giveaway = doors.giveaway;
}

pub(super) fn summon(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    players: Query<(&Client, Guest, &PlayerInventory, Has<Balloon>, Option<&crate::comp::status::ActiveStatusEffects>)>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
    companions: Option<Res<Companions>>,
    doors: Res<Doors>,
    settings: Res<GameConfig>,
    mut cmd: Commands,
) {
    let mut summoned = HashSet::new();
    for event in requests.read() {
        let Ok((client, guest, bag, has_balloon, status)) = players.get(event.player) else { continue };
        let Some(held) = balloon_at(bag, event.input.slot) else { continue };
        let reference = held.reference;
        #[cfg(feature = "riding-horses")]
        let riding = rides.as_ref().is_some_and(|r| r.mounted(event.player));
        #[cfg(not(feature = "riding-horses"))]
        let riding = false;
        let refusal = if !event.input.is_for(reference.common.type_id) || !event.input.extra.is_empty() {
            Some(INVALID_ITEM)
        } else if !guest.free() || bag.busy() {
            Some(BUSY)
        } else if status.is_some_and(|s| s.is_berserk()) || has_balloon || summoned.contains(&event.player) || doors.balloon.is_none() {
            Some(NOT_NOW)
        } else if !guest.claims.is_some_and(|claims| claims.allows(&finished_today(&settings.events.balloon))) {
            Some(NOT_NOW)
        } else if !town_name(guest.position.position().region()).is_some_and(|town| TOWNS.contains(&town)) {
            Some(WRONG_PLACE)
        } else if riding || companions.as_ref().is_some_and(|companions| companions.accompany(event.player)) {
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
        client.send(ItemUseResponse::Success { slot: event.input.slot & 0x7f, remaining_amount, type_id: event.input.type_id });
        let item = reference.common.ref_id;
        client.send(BalloonSummoned::Own { item });
        cmd.entity(event.player).try_insert(Balloon::new(item, event.input.slot & 0x7f));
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
    /// The balloon is gone. A burst rolls the level-one pool.
    Over { gift: Option<u8>, reply: BalloonReply },
}

/// `roll` is at least 0 and less than 1.
pub(super) fn step(settings: &BalloonConfig, level: u8, request: BalloonRequest, roll: f64, points: u8) -> Step {
    if request == BalloonRequest::Tack {
        return Step::Over { gift: Some(level), reply: BalloonReply::Tack(TackResult::Done) };
    }
    let chance = settings.chances.get(usize::from(level) - 1).copied().unwrap_or(0.0);
    let grown = |level, points| BalloonReply::Pump(PumpResult::Grown { level, points });
    match level + 1 {
        _ if roll >= chance => {
            Step::Over { gift: Some(1), reply: BalloonReply::Pump(PumpResult::Failed(PumpError::Burst { level })) }
        },
        TOP_LEVEL => Step::Over { gift: Some(TOP_LEVEL), reply: grown(TOP_LEVEL, Some(points)) },
        next => Step::Grown(next),
    }
}

/// Plan the end of a balloon: its item leaves the bag, the gift comes in and
/// the day counts it. Returns nothing if the item is gone or nothing fits.
pub(super) fn finish(
    settings: &BalloonConfig, draft: &mut Draft, balloon: &Balloon, gift: Option<u8>, items: Items, rng: &mut impl Rng,
) -> Option<()> {
    let slot = slot_of(&draft.inventory, balloon)?;
    let mut claim = finished_today(settings);
    if gift == Some(TOP_LEVEL) {
        claim = claim.with_score(score_key(settings), points(settings, draft.inventory.get_item_at(slot)?.reference.code())?);
    }
    take(draft, slot, 1)?;
    let rewards = gift.and_then(|level| settings.rewards.get(usize::from(level) - 1));
    if let Some(reward) = rewards.and_then(|rewards| rewards.draw(rng)) {
        reward.give(draft, items).ok()?;
    }
    draft.progress = Some(Progress::Event(claim));
    Some(())
}

pub(super) fn settle(
    mut players: Query<(Entity, &Client, &Player, &mut PlayerInventory, &GoldPouch, &mut Balloon)>,
    settings: Res<GameConfig>,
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
        let Some(points) = slot_of(&bag, &balloon).and_then(|slot| bag.get_item_at(slot))
            .and_then(|held| points(settings, held.reference.code())) else {
            balloon.over = true;
            client.send(if request == BalloonRequest::Pump { PUMP_FAILED } else { TACK_FAILED });
            continue;
        };
        let mut rng = rand::rng();
        match step(settings, balloon.level, request, rng.random(), points) {
            Step::Grown(level) => {
                balloon.level = level;
                client.send(BalloonReply::Pump(PumpResult::Grown { level, points: None }));
            },
            Step::Over { gift, reply } => {
                balloon.over = true;
                let mut draft = Draft::new(&bag, *gold);
                let receipt = Reply::Settled(reply);
                if finish(settings, &mut draft, &balloon, gift, super::goods(), &mut rng).is_none() {
                    receipt.reject(client);
                    continue;
                }
                store.submit(entity, player, &mut bag, draft, Receipt::Event(receipt), client);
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
