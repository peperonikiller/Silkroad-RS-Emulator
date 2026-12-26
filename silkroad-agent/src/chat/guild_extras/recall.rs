//! The guild recall scroll, item 9267. The master uses it in a town and every
//! member who agrees is brought there.
use super::super::guild::{Directory, Queue};
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, Dead, Moving, PerformingSkill};
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::recovery::{Recovery, ReturnPointSave};
use crate::input::PlayerInputEvent;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::guild_events::{RecallAnswer, RecallOffer, RecallReply};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::local_guild::GuildAck;
use std::collections::HashSet;
use std::time::Duration;

const SCROLL: TypeId = TypeId(3, 3, 12, 3);
const INVALID_ITEM: u16 = 0x1803;
const BUSY: u16 = 0x181e;
/// "Recall is not possible" for the member and for the place.
const NOT_RECALLED: u16 = 0x18c1;
const ONLY_IN_TOWN: u16 = 0x1903;
/// The client closes the question after this time.
const OFFER_TIME: Duration = Duration::from_secs(180);

struct Call {
    job: u32,
    sender: u32,
    caller: Entity,
    guild: u32,
    /// Where the master stood. It is always in a town.
    spot: Position,
    seconds: u32,
    expires_at: Duration,
    asked: Option<HashSet<Entity>>,
}

#[derive(Resource, Default)]
pub(super) struct Calls {
    job: u32,
    open: Vec<Call>,
}

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    (item.reference.common.type_id == SCROLL).then_some((slot, item))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

type User = (
    &'static Client,
    &'static mut Player,
    &'static mut PlayerInventory,
    &'static Health,
    &'static Position,
    &'static ActiveStatusEffects,
    Has<PendingReturnScroll>,
);

pub(super) fn use_scroll(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<User, Without<Recovery>>,
    mut calls: ResMut<Calls>,
    directory: Res<Directory>,
    queue: Res<Queue>,
    settings: Res<GameConfig>,
    time: Res<Time>,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Ok((client, mut player, mut bag, health, position, status, casting)) = players.get_mut(event.player) else {
            continue;
        };
        let Some((slot, item)) = scroll_at(&bag, event.input.slot) else { continue };
        let family = u32::from_le_bytes(SCROLL.to_packed_le_bytes());
        // Reuse delay, time until the members move, and the lowest guild level.
        let [reuse, cast, level, _] = item.reference.params;
        let region = position.position().region();
        let guild = directory.0.get(&event.player).map(|guild| guild.0);
        // Local choice: only the master may use it.
        let sheet = queue.sheet(event.player).filter(|sheet| Some(sheet.guild) == guild && queue.is_master(event.player));
        let refusal = if event.input.kind() != SCROLL.to_packed_le_bytes() || health.is_dead() {
            Some(INVALID_ITEM)
        } else if player.character.state != SpawningState::Finished || bag.busy() || casting || status.is_action_blocked() {
            Some(BUSY)
        } else if player.timers.items.get(&family).is_some_and(|end| *end > now) {
            Some(INVALID_ITEM)
        } else if !is_town(region) || settings.disabled_regions.contains(&region.id()) {
            Some(ONLY_IN_TOWN)
        } else if sheet.is_none_or(|sheet| isize::from(sheet.level) < level) {
            Some(NOT_RECALLED)
        } else {
            None
        };
        if let Some(error_code) = refusal {
            client.send(ItemUseResponse::Failure { error_code });
            continue;
        }
        if bag.take_from_slot(slot, 1).is_err() {
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            continue;
        }
        let millis = |value: isize| Duration::from_millis(value.max(0) as u64);
        player.timers.items.insert(family, now + millis(reuse));
        client.send(ItemUseResponse::Success {
            slot: event.input.slot,
            remaining_amount: bag.get_item_at(slot).map_or(0, |left| left.stack_size()),
            type_id: event.input.type_id,
        });
        calls.job += 1;
        let job = calls.job;
        calls.open.push(Call {
            job,
            sender: player.character.id,
            caller: event.player,
            guild: guild.unwrap_or_default(),
            spot: *position,
            seconds: millis(cast).as_secs().clamp(1, 600) as u32,
            expires_at: now + OFFER_TIME,
            asked: None,
        });
    }
}

/// Asks the members who are online now. Nobody is asked later.
pub(super) fn offer(
    mut calls: ResMut<Calls>,
    directory: Res<Directory>,
    queue: Res<Queue>,
    members: Query<(&Client, &Player, &Health), Without<Recovery>>,
    time: Res<Time>,
) {
    calls.open.retain(|call| time.elapsed() < call.expires_at);
    for call in calls.open.iter_mut().filter(|call| call.asked.is_none()) {
        let mut asked = HashSet::new();
        for (&entity, _) in directory.0.iter().filter(|(_, guild)| guild.0 == call.guild) {
            let Ok((client, player, health)) = members.get(entity) else { continue };
            if entity == call.caller
                || queue.is_local(entity)
                || health.is_dead()
                || player.character.state != SpawningState::Finished
            {
                continue;
            }
            client.send(RecallOffer { job: call.job, sender: call.sender, seconds: call.seconds });
            asked.insert(entity);
        }
        call.asked = Some(asked);
    }
}

type Member = (
    &'static Client,
    &'static Player,
    &'static Health,
    &'static Position,
    &'static PlayerInventory,
    &'static ActiveStatusEffects,
    &'static mut GoalTracker,
    &'static mut AgentStateQueue,
    (Has<PendingReturnScroll>, Has<ReturnPointSave>, Has<Moving>, Has<PerformingSkill>, Has<Dead>),
    Option<&'static crate::game::companions::PetKeeper>,
);

/// The rest is the same as for a return scroll: moving, casting or damage
/// breaks it off, and the teleport starts after the time of the bar.
pub(super) fn answers(
    mut answers: MessageReader<PlayerInputEvent<RecallAnswer>>,
    mut calls: ResMut<Calls>,
    directory: Res<Directory>,
    exchanges: Res<crate::game::exchange::Exchanges>,
    mut members: Query<Member, Without<Recovery>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let mut started = HashSet::new();
    for event in answers.read() {
        let (entity, answer) = (event.player, &event.input);
        // One answer for each question. Everything else is ignored.
        let Some(call) = calls.open.iter_mut().find(|call| (call.job, call.sender) == (answer.job, answer.sender)) else {
            continue;
        };
        if !call.asked.as_mut().is_some_and(|asked| asked.remove(&entity)) {
            continue;
        }
        if answer.accept != 1 {
            continue;
        }
        let Ok((client, player, health, position, bag, status, mut goals, mut states, blocked, pets)) = members.get_mut(entity)
        else {
            continue;
        };
        let free = !health.is_dead()
            && player.character.state == SpawningState::Finished
            && directory.0.get(&entity).is_some_and(|guild| guild.0 == call.guild)
            && position.copy_number() == 0
            && !bag.busy()
            && !exchanges.busy(entity)
            && !status.is_action_blocked()
            // The same rule as for a return scroll.
            && !pets.is_some_and(crate::game::companions::PetKeeper::has_cargo)
            && blocked == (false, false, false, false, false)
            && started.insert(entity);
        if !free {
            client.send(RecallReply { result: GuildAck::Failure { error: NOT_RECALLED } });
            continue;
        }
        goals.reset();
        states.clear();
        commands.entity(entity).try_insert(PendingReturnScroll {
            destination: call.spot,
            expires_at: time.elapsed() + Duration::from_secs(call.seconds.into()),
            kind: crate::comp::player::ReturnKind::Recall { start_hp: health.current_health },
            settling: false,
        });
        client.send(RecallReply { result: GuildAck::Success });
    }
}

#[cfg(test)]
#[path = "recall_tests.rs"]
mod tests;
