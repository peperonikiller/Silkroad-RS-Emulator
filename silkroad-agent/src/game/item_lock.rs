//! Locking an item to the bag of its character. The lock is a column of the bag row, and only a
//! lock tool or its key changes it. See docs/systems/item-lock.md.
//!
//! The lock itself holds even while the switch is off. [`check`] is the rule for every way an
//! item can leave the bag, and `Inventory` refuses to take a locked item out as a second guard.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::chest::build_item_content_data;
use crate::game::crafting::{free, Occupied};
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::inventory::{
    InventoryOperationError, InventoryOperationResponseData, InventoryOperationResult, ItemPickupData,
};
use silkroad_protocol::item_lock::*;
use std::time::Duration;

#[cfg(test)]
#[path = "item_lock_tests.rs"]
mod tests;

const TOOL: TypeId = TypeId(3, 3, 13, 24);
/// The countdown of the client (00DFA040).
const TIME_LIMIT: Duration = Duration::from_secs(7200);
/// Local choice. The client does not name a limit.
const WRONG_CODES: u8 = 5;

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Codes>()
        .add_message::<PlayerInputEvent<LockToolRequest>>()
        .add_message::<PlayerInputEvent<LockCodeRequest>>()
        .add_message::<PlayerInputEvent<LockRequest>>()
        .add_message::<PlayerInputEvent<LockCancel>>()
        .add_systems(
            Update,
            (cancel, open, send_code, change)
                .chain()
                .after(checkout::finish)
                .run_if(|settings: Res<GameConfig>| settings.systems.item_lock),
        );
}

/// Whether an item may leave the bag or be changed.
pub(crate) fn check(item: &Item) -> Result<(), InventoryOperationError> {
    if item.locked {
        return Err(InventoryOperationError::ItemLocked);
    }
    Ok(())
}

/// How a player proves that the account is theirs. The original sends a code by email, and this
/// server cannot. Until the owner decides on a replacement, nobody gets a code, so nobody can
/// lock an item. That is an open decision in docs/systems/item-lock.md.
#[derive(Resource, Default)]
enum Codes {
    #[default]
    Closed,
    #[cfg(test)]
    Fixed(&'static str),
}

impl Codes {
    fn send(&self) -> bool {
        match self {
            Self::Closed => false,
            #[cfg(test)]
            Self::Fixed(_) => true,
        }
    }

    fn accepts(&self, _given: &str) -> bool {
        match self {
            Self::Closed => false,
            #[cfg(test)]
            Self::Fixed(code) => *code == _given,
        }
    }
}

/// Present while the window of a lock tool is open.
#[derive(Component, Debug)]
struct Authentication {
    tool: u8,
    /// Set once a code is on its way.
    sent_at: Option<Duration>,
    wrong: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) struct Reply {
    tool: u8,
    remaining: u32,
    target: u8,
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        let Self { tool, remaining, target } = self;
        client.send(LockReply::Success { tool, remaining, target });
    }

    pub(in crate::game) fn reject(&self, client: &Client) {
        client.send(LockReply::Failure { error: codes::BUSY });
    }
}

fn bag_item(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    Some((slot, *bag.get_item_at(slot)?))
}

/// Whether the tool in this slot locks. A key unlocks.
fn tool(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, bool)> {
    let (slot, item) = bag_item(bag, raw)?;
    let reference = item.reference;
    if reference.common.type_id != TOOL || !reference.common.service || item.stack_size() == 0 {
        return None;
    }
    match reference.params[0] {
        1 => Some((slot, true)),
        0 => Some((slot, false)),
        _ => None,
    }
}

/// The client accepts these two classes (00F4B000), and only their data can show a lock.
fn lockable(item: &Item) -> bool {
    matches!(item.reference.common.type_id, TypeId(3, 1 | 4, ..))
        && matches!(item.type_data, ItemTypeData::Equipment { .. })
        && item.reference.common.service
}

/// Turn the lock of the target and use up one tool.
fn plan(bag: &PlayerInventory, gold: GoldPouch, tool_raw: u8, target_raw: u8) -> Result<(Draft, Reply), u16> {
    let (tool_slot, locks) = tool(bag, tool_raw).ok_or(codes::BUSY)?;
    let (target, mut item) = bag_item(bag, target_raw).ok_or(codes::CANNOT_BE_LOCKED)?;
    if !lockable(&item) || (locks && item.locked) {
        return Err(codes::CANNOT_BE_LOCKED);
    }
    if !locks && !item.locked {
        return Err(codes::NOT_LOCKED);
    }
    item.locked = locks;
    let mut draft = Draft::new(bag, gold);
    draft.inventory.put_item_at(target, item).map_err(|_| codes::BUSY)?;
    draft.inventory.take_from_slot(tool_slot, 1).map_err(|_| codes::BUSY)?;
    // B580 does not touch the icon. The complete item does, and it must come first, because
    // the window closes with B580.
    draft.debits.push(InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(
        ItemPickupData::item(target_raw, super::devil::rent(&item), build_item_content_data(&item)),
    )));
    let remaining = draft.inventory.get_item_at(tool_slot).map_or(0, |item| item.stack_size().into());
    Ok((draft, Reply { tool: tool_raw, remaining, target: target_raw }))
}

fn cancel(mut requests: MessageReader<PlayerInputEvent<LockCancel>>, mut cmd: Commands) {
    for event in requests.read() {
        cmd.entity(event.player).try_remove::<Authentication>();
    }
}

fn open(
    mut requests: MessageReader<PlayerInputEvent<LockToolRequest>>,
    players: Query<(&Client, &Player, &PlayerInventory, &Health, Occupied)>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, player, bag, health, occupied)) = players.get(event.player) else { continue };
        let slot = event.input.slot;
        if bag.busy() || !free(player, health, occupied) || tool(bag, slot).is_none() {
            client.send(LockToolReply::Failure { error: codes::BUSY });
            continue;
        }
        cmd.entity(event.player).try_insert(Authentication { tool: slot, sent_at: None, wrong: 0 });
        client.send(LockToolReply::Success { slot });
    }
}

fn send_code(
    mut requests: MessageReader<PlayerInputEvent<LockCodeRequest>>,
    mut players: Query<(&Client, Option<&mut Authentication>)>,
    rule: Res<Codes>,
    time: Res<Time>,
) {
    for event in requests.read() {
        let Ok((client, session)) = players.get_mut(event.player) else { continue };
        let Some(mut session) = session.filter(|session| session.sent_at.is_none() && rule.send()) else {
            client.send(LockCodeReply::Failure { error: codes::CODE_NOT_SENT });
            continue;
        };
        session.sent_at = Some(time.elapsed());
        client.send(LockCodeReply::Success);
    }
}

fn change(
    mut requests: MessageReader<PlayerInputEvent<LockRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        Option<&mut Authentication>,
        Occupied,
    )>,
    rule: Res<Codes>,
    time: Res<Time>,
    mut store: checkout::Store,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, health, session, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        let request = &event.input;
        let result = if bag.busy() || !free(player, health, occupied) {
            Err(codes::BUSY)
        } else {
            authenticate(session, &rule, request, time.elapsed())
                .and_then(|()| plan(&bag, *gold, request.tool, request.target))
        };
        // The window stays open for another try after a wrong code, and closes otherwise.
        if !matches!(result, Err(codes::WRONG_CODE)) {
            cmd.entity(event.player).try_remove::<Authentication>();
        }
        match result {
            Ok((draft, reply)) => {
                store.submit(event.player, player, &mut bag, draft, Receipt::Lock(reply), client);
            },
            Err(error) => client.send(LockReply::Failure { error }),
        }
    }
}

fn authenticate(
    session: Option<Mut<Authentication>>,
    rule: &Codes,
    request: &LockRequest,
    now: Duration,
) -> Result<(), u16> {
    let mut session = session.filter(|session| session.tool == request.tool).ok_or(codes::TIME_OVER)?;
    let fresh = session.sent_at.is_some_and(|sent| now.saturating_sub(sent) < TIME_LIMIT);
    if !fresh || session.wrong >= WRONG_CODES {
        return Err(codes::TIME_OVER);
    }
    if !rule.accepts(&request.code) {
        session.wrong += 1;
        return Err(if session.wrong < WRONG_CODES { codes::WRONG_CODE } else { codes::TIME_OVER });
    }
    Ok(())
}
