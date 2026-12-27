//! Native 1.696 alchemy. Build the entire operation on an inventory preview.
//! Only the checkout worker can replace a player's bag or emit success.
pub(in crate::game) mod processing;
mod reinforce;
pub(crate) mod sockets;
pub(crate) mod stones;
mod upgrade;

use crate::agent::state::PerformingSkill;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::Health;
use crate::game::{chest::build_item_content_data, inventory::checkout};
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::alchemy::*;
use silkroad_protocol::inventory::InventoryOperationResult;
use std::time::Duration;

const BUSY: u16 = 0x181e;
const INVALID: u16 = 0x03;
const FULL: u16 = 0x1807;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Reinforce,
    Stone,
    Process,
    Dismantle,
    Socket(u8),
    Upgrade(u8),
}

impl Operation {
    // iSRO 1.696 CAlchemyMgr::update (00E17AF0) normalizes elapsed time
    // against the duration set by each manager's constructor. Both stone
    // and elixir packets originate in CAlchemyMgrReinforce (00E1DFF0).
    fn progress_duration(self) -> Duration {
        Duration::from_millis(match self {
            Self::Reinforce | Self::Stone => 2500,
            Self::Process | Self::Dismantle => 500,
            Self::Upgrade(_) => 3000,
            Self::Socket(_) => 0, // Separate interface, no CAlchemyMgr bar.
        })
    }

    fn reveal_at(self, start: Duration) -> Duration {
        let progress = self.progress_duration();
        // The client records the start on its first redraw after sending.
        // Allow a frame margin even when playing over loopback.
        if progress.is_zero() {
            start
        } else {
            start + progress + Duration::from_millis(100)
        }
    }

    fn reject(self, client: &Client, error_code: u16) {
        match self {
            Self::Reinforce => client.send(ReinforceResponse::Rejected { error_code }),
            Self::Stone => client.send(StoneResponse::Rejected { error_code }),
            Self::Process => client.send(ProcessResponse::Rejected { error_code }),
            Self::Dismantle => client.send(DismantleResponse::Rejected { error_code }),
            Self::Socket(action) => client.send(SocketResponse::Rejected { action, error_code }),
            Self::Upgrade(method) => client.send(UpgradeResponse::Rejected { method, error_code }),
        }
    }

    fn stop(self, client: &Client) {
        match self {
            Self::Reinforce => client.send(ReinforceResponse::Accepted(ReinforceResult::Stopped)),
            Self::Stone => client.send(StoneResponse::Accepted(StoneResult::Stopped)),
            Self::Process => client.send(ProcessResponse::Accepted(ProcessResult::Stopped)),
            Self::Socket(1) => client.send(SocketResponse::Accepted(SocketResult::Stopped { method: 9 })),
            Self::Upgrade(method @ (20 | 23)) => client.send(UpgradeResponse::Accepted {
                method,
                result: UpgradeResult::Cancelled,
            }),
            Self::Dismantle | Self::Socket(_) | Self::Upgrade(_) => self.reject(client, INVALID),
        }
    }
}

pub(in crate::game) enum Reply {
    Reinforce(ReinforceResult),
    Stone(StoneResult),
    Process(ProcessResult),
    Dismantle,
    Socket(SocketResult),
    Upgrade(u8, UpgradeResult),
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        match self {
            Self::Reinforce(r) => client.send(ReinforceResponse::Accepted(r)),
            Self::Stone(r) => client.send(StoneResponse::Accepted(r)),
            Self::Process(r) => client.send(ProcessResponse::Accepted(r)),
            Self::Dismantle => client.send(DismantleResponse::Success),
            Self::Socket(result) => client.send(SocketResponse::Accepted(result)),
            Self::Upgrade(method, result) => client.send(UpgradeResponse::Accepted { method, result }),
        }
    }

    pub(in crate::game) fn reject(&self, client: &Client) {
        match self {
            Self::Reinforce(_) => Operation::Reinforce,
            Self::Stone(_) => Operation::Stone,
            Self::Process(_) => Operation::Process,
            Self::Dismantle => Operation::Dismantle,
            Self::Upgrade(method, _) => Operation::Upgrade(*method),
            Self::Socket(result) => Operation::Socket(match result {
                SocketResult::Inserted { .. } => 2,
                SocketResult::Made { .. } => 3,
                SocketResult::Removed { .. } => 4,
                SocketResult::Stopped { .. } => 1,
            }),
        }
        .reject(client, BUSY)
    }
}

pub(crate) fn handle(
    mut reinforce: MessageReader<PlayerInputEvent<ReinforceRequest>>,
    mut stone: MessageReader<PlayerInputEvent<StoneRequest>>,
    mut process: MessageReader<PlayerInputEvent<ProcessRequest>>,
    mut upgrades: MessageReader<PlayerInputEvent<UpgradeRequest>>,
    mut sockets: MessageReader<PlayerInputEvent<SocketRequest>>,
    mut dismantle: MessageReader<PlayerInputEvent<DismantleRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        Option<&ActiveStatusEffects>,
        Has<PendingReturnScroll>,
        Has<PerformingSkill>,
    )>,
    time: Res<Time>,
    mut store: checkout::Store,
) {
    let requests = reinforce
        .read()
        .map(|e| (e.player, Operation::Reinforce, e.input.action.clone()))
        .chain(
            stone
                .read()
                .map(|e| (e.player, Operation::Stone, e.input.action.clone())),
        )
        .chain(
            process
                .read()
                .map(|e| (e.player, Operation::Process, e.input.action.clone())),
        )
        .chain(dismantle.read().map(|e| {
            (
                e.player,
                Operation::Dismantle,
                AlchemyAction::Combine {
                    method: 0,
                    slots: e.input.slots.clone(),
                },
            )
        }))
        .chain(upgrades.read().map(|e| match &e.input {
            UpgradeRequest::Apply { method, slots } => (
                e.player,
                Operation::Upgrade(*method),
                AlchemyAction::Combine {
                    method: *method,
                    slots: slots.clone(),
                },
            ),
            UpgradeRequest::Cancel { method } => (e.player, Operation::Upgrade(*method), AlchemyAction::Stop),
        }))
        .chain(sockets.read().map(|e| {
            let (number, action) = sockets::decode(&e.input);
            (e.player, Operation::Socket(number), action)
        }));
    for (entity, op, action) in requests {
        let Ok((client, player, mut bag, gold, health, buffs, returning, casting)) = players.get_mut(entity) else {
            continue;
        };
        let AlchemyAction::Combine { method, slots } = action else {
            // A stop ends the UI sequence. It cannot undo an already submitted roll.
            op.stop(client);
            continue;
        };
        if bag.busy() || health.is_dead() || returning || casting || player.timers.alchemy_until > time.elapsed() {
            op.reject(client, BUSY);
            continue;
        }
        let mut draft = checkout::Draft::new(&bag, *gold);
        let bonus = if op == Operation::Reinforce {
            reinforce::player_bonus(&bag, buffs)
        } else {
            0
        };
        match prepare(&mut draft, op, method, &slots, bonus) {
            Ok(result) => {
                let reveal_at = op.reveal_at(time.elapsed());
                let delay_ms = (reveal_at - time.elapsed()).as_millis() as u64;
                tracing::info!(?op, method, ?slots, delay_ms, "Alchemy transaction submitted");
                store.submit(
                    entity,
                    player,
                    &mut bag,
                    draft,
                    checkout::Receipt::Alchemy {
                        reply: Box::new(result),
                        reveal_at,
                    },
                    client,
                );
            },
            Err(code) => {
                tracing::info!(?op, method, ?slots, code, "Alchemy combination rejected");
                op.reject(client, code);
            },
        }
    }
}

type Input = (MainInventorySlot, Item);

#[test]
fn alchemy_progress_uses_the_active_manager_duration_from_submission() {
    let start = Duration::from_secs(42);
    for (op, ms) in [
        (Operation::Reinforce, 2600),
        (Operation::Stone, 2600),
        (Operation::Process, 600),
        (Operation::Dismantle, 600),
        (Operation::Upgrade(20), 3100),
        (Operation::Upgrade(23), 3100),
        (Operation::Socket(2), 0),
    ] {
        assert_eq!(op.reveal_at(start), start + Duration::from_millis(ms), "{op:?}");
    }
}

fn inputs(bag: &Inventory, slots: &[u8]) -> Result<Vec<Input>, u16> {
    if !(1..=10).contains(&slots.len()) {
        return Err(INVALID);
    }
    let mut items = Vec::with_capacity(slots.len());
    for (index, &raw) in slots.iter().enumerate() {
        let Ok(slot @ MainInventorySlot::Bag(_)) = bag.slot_from_raw(raw) else {
            return Err(INVALID);
        };
        let item = *bag.get_item_at(slot).ok_or(INVALID)?;
        if slots[..index].contains(&raw)
            || !item.reference.common.service
            || !(1..=item.reference.max_stack_size.max(1)).contains(&item.stack_size())
        {
            return Err(INVALID);
        }
        items.push((slot, item));
    }
    Ok(items)
}

fn prepare(draft: &mut checkout::Draft, op: Operation, method: u8, slots: &[u8], bonus: u8) -> Result<Reply, u16> {
    if let Operation::Socket(action) = op {
        return sockets::prepare(draft, action, method, slots);
    }
    // Only Disjoint and Dismantle may omit the reagent slot.
    if slots.len() < 2 && !matches!((op, method), (Operation::Process, 1) | (Operation::Dismantle, 0)) {
        return Err(INVALID);
    }
    let mut items = inputs(&draft.inventory, slots)?;
    let mut update = Vec::new();
    let reply = match op {
        Operation::Socket(_) => unreachable!(),
        Operation::Upgrade(kind) => return upgrade::prepare(draft, kind, &items),
        Operation::Reinforce | Operation::Stone => {
            let (target_slot, target) = items[0];
            if items.len() > 4
                || !matches!(target.type_data, ItemTypeData::Equipment { .. })
                || items[1..]
                    .iter()
                    .any(|(_, i)| !matches!(i.type_data, ItemTypeData::Consumable { .. }))
            {
                return Err(INVALID);
            }
            let cost = if op == Operation::Reinforce && method == 0x20 {
                if items.len() != 2 {
                    return Err(INVALID);
                }
                upgrade::relic_cost(&target, &items[1].1).ok_or(INVALID)?
            } else {
                1
            };
            let mut consume_proof = true;
            let (new, response) = if op == Operation::Reinforce {
                let result = if method == 0x20 {
                    reinforce::relic(target).ok_or(INVALID)?
                } else {
                    upgrade(target, method, &items[1..], bonus).ok_or(INVALID)?
                };
                consume_proof = result.consume_proof;
                let destroyed = (!result.success).then_some(u8::from(result.item.is_none()));
                tracing::debug!(mask = result.fail_mask, "Staged equipment roll");
                (
                    result.item,
                    Reply::Reinforce(ReinforceResult::Finished {
                        success: result.success.into(),
                        method,
                        slot: slots[0],
                        destroyed,
                        item: result.item.as_ref().map(wire).transpose()?,
                    }),
                )
            } else {
                let (new, success) = stone(target, method, &items[1..]).ok_or(INVALID)?;
                // The integrated wheel takes mode 1. The feather pen also
                // displays the original and resulting values of one option.
                let changed = (success && method == 25 && items[1].1.reference.params[2] == 3)
                    .then(|| {
                        target
                            .magic_options()
                            .iter()
                            .zip(new.magic_options())
                            .find_map(|(&old, &now)| {
                                (old != now && old as u32 == now as u32)
                                    .then_some([(old >> 32) as u32, (now >> 32) as u32])
                            })
                    })
                    .flatten();
                let effect = if changed.is_some() {
                    2
                } else {
                    u8::from(success && method == 25)
                };
                (
                    Some(new),
                    Reply::Stone(StoneResult::Finished {
                        success: success.into(),
                        effect,
                        changed,
                        slot: slots[0],
                        item: wire(&new)?,
                    }),
                )
            };
            if let Some(item) = new {
                draft.inventory.put_item_at(target_slot, item).map_err(|_| INVALID)?;
            } else {
                draft.inventory.remove_from_slot(target_slot).ok_or(INVALID)?;
                update.push(slots[0]);
            }
            for &(slot, item) in &items[1..] {
                if !consume_proof && matches!(item.reference.common.type_id, TypeId(3, 3, 10, 8 | 11)) {
                    continue;
                }
                draft.inventory.take_from_slot(slot, cost).map_err(|_| INVALID)?;
                update.push(slot.into());
            }
            response
        },
        Operation::Process | Operation::Dismantle => {
            // Don't let the material or tablet UI destroy a piece of equipment.
            let count = |t| {
                items
                    .iter()
                    .filter(|(_, i)| i.reference.common.type_id == TypeId(3, 3, 11, t))
                    .count()
            };
            let valid = match (op, method) {
                (Operation::Process, 1) => count(6) <= 1 && count(4) > 0 && count(4) + count(6) == items.len(),
                (Operation::Process, 2) => count(3) == 1 && count(5) == 4 && items.len() == 5,
                (Operation::Dismantle, 0) => {
                    count(6) <= 1
                        && items.len() == count(6) + 1
                        && items
                            .iter()
                            .any(|(_, i)| matches!(i.type_data, ItemTypeData::Equipment { .. }))
                },
                _ => false,
            };
            if !valid {
                return Err(INVALID);
            }
            let outputs = if method != 2 && count(6) == 0 {
                processing::automatic_rondo(&mut draft.inventory, &mut items, crate::world::WorldData::items())
            } else {
                processing::process(&mut draft.inventory, slots)
            }
            .map_err(|e| match e {
                processing::ProcessError::Full => FULL,
                processing::ProcessError::Invalid => INVALID,
            })?;
            update.extend(items.iter().map(|(slot, _)| u8::from(*slot)));
            for &raw in &outputs {
                if !update.contains(&raw) {
                    update.push(raw);
                }
            }
            if op == Operation::Dismantle {
                Reply::Dismantle
            } else {
                let first = draft
                    .inventory
                    .slot_from_raw(*outputs.first().ok_or(INVALID)?)
                    .map_err(|_| INVALID)?;
                let result_id = draft
                    .inventory
                    .get_item_at(first)
                    .ok_or(INVALID)?
                    .reference
                    .common
                    .ref_id;
                Reply::Process(ProcessResult::Finished { method, result_id })
            }
        },
    };
    // B034 updates for ingredients and outputs are delayed until COMMIT.
    // The equipment itself is already included in B150/B151.
    show_changes(draft, &items, update)?;
    Ok(reply)
}

/// Tells the client what is now in these slots. `items` is what was in them.
fn show_changes(draft: &mut checkout::Draft, items: &[Input], update: Vec<u8>) -> Result<(), u16> {
    for raw in update {
        let slot = draft.inventory.slot_from_raw(raw).map_err(|_| INVALID)?;
        let current = draft.inventory.get_item_at(slot);
        let smaller = current.zip(items.iter().find(|(before, _)| *before == slot)).is_some_and(|(now, (_, before))| {
            now.reference.common.ref_id == before.reference.common.ref_id && now.stack_size() < before.stack_size()
        });
        if smaller {
            draft.show_rest(slot);
        } else if let Some(item) = current {
            if items
                .iter()
                .any(|(s, i)| *s == slot && i.reference.common.ref_id != item.reference.common.ref_id)
            {
                draft.debits.push(InventoryOperationResult::success_remove_item(raw));
            }
            draft.debits.push(InventoryOperationResult::success_gain_item(
                raw,
                build_item_content_data(item),
            ));
        } else {
            draft.debits.push(InventoryOperationResult::success_remove_item(raw));
        }
    }
    Ok(())
}

#[test]
fn used_up_materials_are_never_announced_as_gained() {
    use crate::comp::{gold::GoldPouch, inventory::PlayerInventory};
    use crate::game::withdrawal::tests::{potion, put};
    let (powder, tablet) = (potion(1, 0), potion(2, 0));
    let mut bag = PlayerInventory::for_test(40);
    for (raw, reference, amount) in [(18, powder, 1), (19, powder, 3), (20, powder, 5), (21, powder, 5)] {
        put(&mut bag, raw, reference, amount);
    }
    let before = inputs(&bag, &[18, 19, 20, 21]).unwrap();
    let mut draft = checkout::Draft::new(&bag, GoldPouch::new(0));
    let [used, less, more, other] = [18, 19, 20, 21].map(|raw| bag.slot_from_raw(raw).unwrap());
    draft.inventory.take_from_slot(used, 1).unwrap();
    draft.inventory.take_from_slot(less, 1).unwrap();
    draft.inventory.remove_from_slot(more).unwrap();
    draft.inventory.remove_from_slot(other).unwrap();
    put(&mut draft.inventory, 20, powder, 6);
    put(&mut draft.inventory, 21, tablet, 1);
    show_changes(&mut draft, &before, vec![18, 19, 20, 21]).unwrap();
    assert_eq!(draft.amounts, [silkroad_protocol::companions::BagItemUpdate::amount(19, 2)]);
    // The empty slot, the bigger stack, and another item for the old one.
    assert_eq!(draft.debits.len(), 1 + 1 + 2);
}

fn wire(item: &Item) -> Result<AlchemyItem, u16> {
    let data = build_item_content_data(item);
    Ok(AlchemyItem {
        rent: super::devil::rent(item),
        res_id: data.res_id,
        equipment: data.equipment_data.ok_or(INVALID)?,
    })
}

fn upgrade(target: Item, method: u8, inputs: &[Input], bonus: u8) -> Option<reinforce::Outcome> {
    let elixir = inputs.first()?.1.reference;
    let extras: Vec<_> = inputs[1..].iter().map(|(_, i)| i.reference).collect();
    let TypeId(3, 3, 10, kind) = elixir.common.type_id else {
        return None;
    };
    match (method, kind) {
        (3, 1 | 9) | (8, 4) | (0x11, 5) if extras.len() <= 1 => {
            reinforce::apply(target, elixir, extras.first().copied(), bonus, &mut rand::rng())
        },
        (0x13 | 0x16, 6) | (0x18, 10) => reinforce::apply_high(target, elixir, &extras, bonus, &mut rand::rng()),
        _ => None,
    }
}

fn stone(mut target: Item, method: u8, inputs: &[Input]) -> Option<(Item, bool)> {
    let material = inputs.first()?.1;
    let TypeId(3, 3, 11, kind) = material.reference.common.type_id else {
        return None;
    };
    if inputs.len() > 2 || !matches!((method, kind), (4, 1 | 7) | (5, 2) | (0x12, 13) | (0x19, 18)) || target.broken() {
        return None;
    }
    let result = stones::apply_with_catalyst(
        target.reference,
        super::devil::wire_variance(&target),
        target.magic_options(),
        material.reference,
        u8::try_from(material.variance.unwrap_or(0)).ok()?,
        inputs.get(1).map(|(_, i)| i.reference),
        &mut rand::rng(),
    )?;
    if result.success {
        let old = target.durability();
        if !super::devil::is_spirit(&target) { target.variance = Some(result.variance); }
        target.set_magic(&result.magic);
        let max = target.max_durability();
        if let ItemTypeData::Equipment { durability, .. } = &mut target.type_data {
            if max > 1 {
                *durability = Some(old.min(max));
            }
        }
    }
    Some((target, result.success))
}
