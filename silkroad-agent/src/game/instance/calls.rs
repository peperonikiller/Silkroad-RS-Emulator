//! The party leader calls members into the copy. Nobody is moved without
//! their own yes.
use super::door::{Door, Origin, Refusal};
use super::MapCopy;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::dungeon::{
    codes, menu, CallAnswer, CallAnswerReply, CallListReply, CallListRequest, CallQuestion, CallReply, CallRequest,
    CallRow, CallState, LeaveDungeonReply, LeaveDungeonRequest,
};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// The box of the client closes after 20 seconds. The rest is for the network.
const ANSWER_TIME: Duration = Duration::from_secs(25);
/// "You must wait for 5 seconds before summoning again."
const BETWEEN_CALLS: Duration = Duration::from_secs(5);
/// Texts of 00CDE110, "invalid target".
const INVALID_TARGET: u16 = 3;

pub(super) struct Call {
    id: u32,
    member: Entity,
    copy: u32,
    pub(super) expires_at: Duration,
}

/// A window that waits for the entries of the members.
pub(super) struct List {
    leader: Entity,
    copy: u32,
    entries: Receiver<Result<HashMap<u32, u8>, sqlx::Error>>,
}

/// The copy that this player may call others into.
fn led_copy<'a>(door: &'a Door, player: Entity) -> Option<(u32, &'a MapCopy)> {
    let row = door.players.get(player).ok().filter(|row| !row.recovering && !row.health.is_dead())?;
    let number = row.position.copy_number();
    // Nobody in the tomb offers a call.
    let copy = door.instances.copies.get(&number).filter(|copy| copy.fight.is_some() || copy.arena.hole.is_some())?;
    let (party, members, _) = door.parties.formed(player)?;
    (copy.party == Some(party) && members.first() == Some(&player)).then_some((number, copy))
}

fn state(door: &Door, member: Entity, number: u32, copy: &MapCopy) -> CallState {
    if door.players.get(member).is_ok_and(|row| row.position.copy_number() == number) {
        CallState::Inside
    } else if door.admit(member, copy.arena) == Ok(Some(number)) {
        CallState::Possible
    } else {
        CallState::Impossible
    }
}

pub(super) fn list(mut requests: MessageReader<PlayerInputEvent<CallListRequest>>, mut door: Door) {
    for request in requests.read() {
        let Ok(row) = door.players.get(request.player) else { continue };
        let offered = door
            .npc_near(request.player, request.input.npc)
            .is_some_and(|npc| npc.option_mask & (1 << menu::CALL_PARTY) != 0);
        let waiting = door.instances.lists.iter().any(|list| list.leader == request.player);
        let Some((number, copy)) = led_copy(&door, request.player).filter(|_| offered && !waiting) else {
            row.client.send(CallListReply::Failure { code: codes::enter::BUSY });
            continue;
        };
        let arena = copy.arena;
        let members = door.parties.members(request.player).unwrap_or_default();
        let characters = members
            .iter()
            .filter_map(|&member| Some(door.players.get(member).ok()?.player.character.id as i32))
            .collect();
        let entries = door.read_entries(characters, arena);
        door.instances.lists.push(List { leader: request.player, copy: number, entries });
    }
    for mut list in std::mem::take(&mut door.instances.lists) {
        let entries = match list.entries.try_recv() {
            Err(TryRecvError::Empty) => {
                door.instances.lists.push(list);
                continue;
            },
            Ok(Ok(entries)) => Some(entries),
            failed => {
                tracing::warn!(?failed, "Could not read the dungeon entries of a party");
                None
            },
        };
        let Ok(row) = door.players.get(list.leader) else { continue };
        let led = led_copy(&door, list.leader).filter(|(number, _)| *number == list.copy);
        let (Some(entries), Some((number, copy))) = (entries, led) else {
            row.client.send(CallListReply::Failure { code: codes::enter::BUSY });
            continue;
        };
        let minutes_left = (copy.closes_at.saturating_sub(door.now()).as_secs() / 60).min(u16::MAX.into()) as u16;
        let members = door.parties.members(list.leader).unwrap_or_default();
        let rows = members.iter().filter(|&&member| member != list.leader).filter_map(|&member| {
            let row = door.players.get(member).ok()?;
            let entries_left = entries.get(&row.player.character.id).copied().unwrap_or(0);
            let state = match state(&door, member, number, copy) {
                CallState::Possible if entries_left == 0 => CallState::Impossible,
                state => state,
            };
            Some(CallRow { member: row.object.unique_id, state, level: row.level.current_level(), minutes_left })
        });
        row.client.send(CallListReply::Rows(rows.collect()));
    }
}

pub(super) fn call(mut requests: MessageReader<PlayerInputEvent<CallRequest>>, mut door: Door) {
    for request in requests.read() {
        let now = door.now();
        let Ok(row) = door.players.get(request.player) else { continue };
        let fail = |code| row.client.send(CallReply::Failure { code });
        let Some((number, copy)) = led_copy(&door, request.player) else {
            fail(codes::call::BUSY);
            continue;
        };
        let member = door.parties.members(request.player).unwrap_or_default().iter().copied().find(|&member| {
            member != request.player
                && door.players.get(member).is_ok_and(|row| row.object.unique_id == request.input.member)
        });
        let Some(member) = member else {
            fail(codes::call::BUSY);
            continue;
        };
        let early = door.instances.called_at.get(&request.player).is_some_and(|last| now < *last + BETWEEN_CALLS);
        let asked = door.instances.calls.iter().any(|call| call.member == member && now < call.expires_at);
        if early || asked {
            fail(codes::call::PENDING);
            continue;
        }
        match door.admit(member, copy.arena) {
            Ok(Some(target)) if target == number => {},
            Ok(_) => {
                fail(codes::call::BUSY);
                continue;
            },
            Err(refusal) => {
                fail(refusal.call_code());
                continue;
            },
        }
        let id = door.instances.last_call.wrapping_add(1).max(1);
        let question = CallQuestion {
            call: id,
            unknown: [row.object.unique_id, 0],
            leader: row.player.character.name.clone(),
        };
        if let Ok(target) = door.players.get(member) {
            target.client.send(question);
        }
        row.client.send(CallReply::Sent);
        let instances = &mut *door.instances;
        instances.last_call = id;
        instances.called_at.insert(request.player, now);
        instances.calls.push(Call { id, member, copy: number, expires_at: now + ANSWER_TIME });
    }
}

pub(super) fn answer(mut answers: MessageReader<PlayerInputEvent<CallAnswer>>, mut door: Door) {
    for answer in answers.read() {
        // One answer for each question, and only from the player who was asked.
        let Some(index) = door.instances.calls.iter().position(|call| {
            (call.id, call.member) == (answer.input.call, answer.player)
        }) else {
            continue;
        };
        let call = door.instances.calls.swap_remove(index);
        if answer.input.accepted != 1 {
            continue;
        }
        let arena = door.instances.copies.get(&call.copy).map(|copy| copy.arena);
        let checked = match arena.filter(|_| door.now() < call.expires_at) {
            Some(arena) => door.admit(answer.player, arena).and_then(|target| {
                if target == Some(call.copy) { Ok(arena) } else { Err(Refusal::Over) }
            }),
            None => Err(Refusal::Over),
        };
        match checked {
            Ok(arena) => door.count_entry(answer.player, arena, Origin::Call { copy: call.copy }),
            Err(refusal) => {
                if let Ok(row) = door.players.get(answer.player) {
                    row.client.send(CallAnswerReply::Failure { code: refusal.enter_code() });
                }
            },
        }
    }
}

/// 751D, "Exit Dungeon".
pub(super) fn leave(mut requests: MessageReader<PlayerInputEvent<LeaveDungeonRequest>>, mut door: Door) {
    let mut left = std::collections::HashSet::new();
    for request in requests.read() {
        let Ok(row) = door.players.get(request.player) else { continue };
        let offered = door
            .npc_near(request.player, request.input.npc)
            .is_some_and(|npc| npc.option_mask & (1 << menu::LEAVE) != 0);
        if row.recovering || left.contains(&request.player) {
            continue;
        }
        if !offered || row.health.is_dead() || row.position.copy_number() == 0 {
            row.client.send(LeaveDungeonReply::Failure { code: INVALID_TARGET });
            continue;
        }
        left.insert(request.player);
        door.send_home(request.player, |client| client.send(LeaveDungeonReply::Success));
    }
}

#[cfg(test)]
impl List {
    pub(super) fn answer_for_test(&mut self, entries: Receiver<Result<HashMap<u32, u8>, sqlx::Error>>) {
        self.entries = entries;
    }
}
