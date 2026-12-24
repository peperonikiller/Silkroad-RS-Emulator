//! Union party: up to four parties whose members see each other in one window.
//! [Parties] still owns every party. This module only links their IDs, and
//! `roster` tells the clients what changed.
use super::party::{Parties, PartyPeer};
use super::prompts::{Owner, Reply};
use super::spend_item::Spend;
use crate::chat::guild::Directory;
use crate::comp::inventory::PlayerInventory;
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_data::DataEntry;
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use silkroad_protocol::union_party::*;
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

mod roster;
#[cfg(test)]
mod tests;

use roster::Union;

/// The client has room for four parties of eight.
const MAX_PARTIES: usize = 4;
/// Local choice, the same as for a party invitation.
const INVITE_TIMEOUT: Duration = Duration::from_secs(30);
/// The option bits that the client can send.
const OPTIONS: u8 = 1 | 2 | 8;
/// Experience and item share. Both parties need both.
const SHARED: u8 = 1 | 2;
const TICKETS: [&str; 2] = ["ITEM_ETC_UNION_PARTY_TICKET_GUILD", "ITEM_ETC_UNION_PARTY_TICKET_GOLD"];

mod reason {
    pub const INVALID_USER: u16 = 0x2c0f;
    pub const IGNORED: u16 = 0x2c10;
    pub const NO_TICKET: u16 = 0x2c80;
    pub const NOT_IN_PARTY: u16 = 0x2c81;
    pub const IN_ANOTHER_UNION: u16 = 0x2c82;
    pub const NOT_SHARED: u16 = 0x2c83;
    pub const FULL: u16 = 0x2c84;
    pub const SAME_UNION: u16 = 0x2c86;
    pub const NO_UNION: u16 = 0x2c87;
    pub const NOT_HOST: u16 = 0x2c88;
    pub const INVALID_OPTION: u16 = 0x2c89;
    pub const LEADER_ONLY: u16 = 0x2c8a;
    pub const TOO_FEW: u16 = 0x2c8c;
    pub const CLOSED_BY_HOST: u16 = 0x2c8d;
    pub const HOST_DISSOLVED: u16 = 0x2c8e;
    pub const LEFT: u16 = 0x2c8f;
    pub const DECLINED: u16 = 0x2c91;
    pub const IN_PROGRESS: u16 = 0x2c93;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Invite {
    host: Entity,
    guest: Entity,
    /// The parties at the time of the request. Neither may be another one later.
    parties: [u32; 2],
    /// Set when the invitation creates the union.
    options: Option<u8>,
}

struct Payment {
    invite: Invite,
    character: u32,
    ticket: Spend,
    result: Receiver<WriteOutcome>,
}

/// Everything that can open or close a question. Guild invitations look later.
#[derive(SystemSet, Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Invitations;

#[derive(Resource, Default)]
pub(crate) struct Unions {
    next_id: u32,
    groups: HashMap<u32, Union>,
    /// By the invited leader.
    pending: HashMap<Entity, (Invite, Duration)>,
    paying: Vec<Payment>,
    watch: roster::Watch,
}

impl Unions {
    pub(super) fn has_prompt(&self, player: Entity) -> bool {
        self.pending.contains_key(&player)
    }

    fn of(&self, party: u32) -> Option<u32> {
        self.groups.iter().find(|(_, union)| union.includes(party)).map(|(&id, _)| id)
    }

    fn busy(&self, player: Entity) -> bool {
        self.pending
            .values()
            .map(|(invite, _)| invite)
            .chain(self.paying.iter().map(|payment| &payment.invite))
            .any(|invite| invite.host == player || invite.guest == player)
    }

    /// Everything about the two parties that must hold when the request is
    /// made, when it is accepted and when the ticket has been taken.
    fn check(&self, parties: &Parties, host: Entity, guest: Entity, options: Option<u8>) -> Result<Invite, u16> {
        let (own, members, settings) = parties.formed(host).ok_or(reason::NOT_IN_PARTY)?;
        if members[0] != host {
            return Err(reason::LEADER_ONLY);
        }
        if options.is_some_and(|options| options & !OPTIONS != 0) {
            return Err(reason::INVALID_OPTION);
        }
        let union = self.of(own);
        match (options, union) {
            (Some(_), Some(_)) => return Err(reason::IN_ANOTHER_UNION),
            (None, None) => return Err(reason::NO_UNION),
            _ => {},
        }
        let (other, others, their_settings) = parties.formed(guest).ok_or(reason::LEADER_ONLY)?;
        if other == own || others[0] != guest {
            return Err(reason::LEADER_ONLY);
        }
        if let Some(union) = union.map(|id| &self.groups[&id]) {
            if union.host() != own {
                return Err(reason::NOT_HOST);
            }
            if union.includes(other) {
                return Err(reason::SAME_UNION);
            }
            if union.len() >= MAX_PARTIES {
                return Err(reason::FULL);
            }
        }
        if self.of(other).is_some() {
            return Err(reason::IN_ANOTHER_UNION);
        }
        if settings & their_settings & SHARED != SHARED {
            return Err(reason::NOT_SHARED);
        }
        Ok(Invite { host, guest, parties: [own, other], options })
    }

    fn still_valid(&self, parties: &Parties, invite: Invite) -> Result<(), u16> {
        match self.check(parties, invite.host, invite.guest, invite.options)? {
            now if now == invite => Ok(()),
            _ => Err(reason::NOT_IN_PARTY),
        }
    }

    fn join(&mut self, invite: Invite) {
        let [host, guest] = invite.parties;
        if let Some(id) = self.of(host) {
            self.groups.get_mut(&id).unwrap().add(guest);
            return;
        }
        self.next_id = self.next_id.checked_add(1).expect("union IDs exhausted");
        self.groups
            .insert(self.next_id, Union::new(invite.options.unwrap_or_default(), host, guest));
    }
}

fn is_ticket(item: &silkroad_data::itemdata::RefItemData) -> bool {
    TICKETS.contains(&item.code())
}

fn refuse(players: &Query<PartyPeer>, invite: &Invite, reason: u16) {
    if let Ok(host) = players.get(invite.host) {
        answer(&host, invite.options.is_some(), UnionResult::Failure { reason });
    }
}

fn answer(host: &super::party::PartyPeerItem, creates: bool, result: UnionResult) {
    if creates {
        host.client.send(UnionCreateResponse(result));
    } else {
        host.client.send(UnionInviteResponse(result));
    }
}

/// Finish the ticket payments, then link the parties.
fn finish(
    mut unions: ResMut<Unions>,
    parties: Res<Parties>,
    players: Query<PartyPeer>,
    mut bags: Query<&mut PlayerInventory>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for mut payment in std::mem::take(&mut unions.paying) {
        let outcome = match payment.result.try_recv() {
            Err(TryRecvError::Empty) => {
                unions.paying.push(payment);
                continue;
            },
            result => result.unwrap_or(WriteOutcome::Uncertain),
        };
        let invite = payment.invite;
        let guest = |result| {
            if let Ok(guest) = players.get(invite.guest) {
                guest.client.send(UnionJoinResponse(result));
            }
        };
        let failed = UnionResult::Failure { reason: reason::NOT_IN_PARTY };
        let host = players.get(invite.host).ok().filter(|host| host.player.character.id == payment.character);
        let (Some(host), Ok(mut bag)) = (host, bags.get_mut(invite.host)) else {
            guest(failed);
            continue;
        };
        let shown = match outcome {
            WriteOutcome::Stored => payment.ticket.show(&mut bag),
            WriteOutcome::Rejected => {
                bag.quest_pending = false;
                refuse(&players, &invite, reason::NO_TICKET);
                guest(failed);
                continue;
            },
            WriteOutcome::Uncertain => None,
        };
        let Some(packet) = shown else {
            // Only a reload can tell what the bag holds. It stays locked.
            tracing::warn!(character = payment.character, "Union ticket was not acknowledged. Reload required.");
            disconnect.write(ClientDisconnectedEvent(invite.host));
            guest(failed);
            continue;
        };
        bag.quest_pending = false;
        host.client.send(packet);
        if let Err(reason) = unions.still_valid(&parties, invite) {
            refuse(&players, &invite, reason);
            guest(UnionResult::Failure { reason });
            continue;
        }
        answer(&host, invite.options.is_some(), UnionResult::Success);
        guest(UnionResult::Success);
        unions.join(invite);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Prompts<'w> {
    guilds: Res<'w, Directory>,
    exchanges: Res<'w, super::exchange::Exchanges>,
    revivals: Res<'w, super::revival::Offers>,
    clock: Res<'w, Time>,
}

impl Prompts<'_> {
    pub(super) fn free(&self, parties: &Parties, player: Entity) -> bool {
        !(self.guilds.has_prompt(player)
            || self.revivals.has_prompt(player, self.clock.elapsed())
            || self.exchanges.busy(player)
            || parties.has_prompt(player))
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Store<'w> {
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

fn answers(
    mut unions: ResMut<Unions>,
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    mut bags: Query<&mut PlayerInventory>,
    time: Res<Time<Real>>,
    mut store: Store,
    mut replies: MessageReader<Reply>,
) {
    let unions = &mut *unions;
    let now = time.elapsed();
    let open = std::mem::take(&mut unions.pending);
    for (guest, (invite, expires_at)) in open {
        let present = [invite.host, guest].iter().all(|&e| players.get(e).is_ok_and(|peer| peer.ready()));
        if present && expires_at > now {
            unions.pending.insert(guest, (invite, expires_at));
        } else {
            parties.other_prompts.remove(&guest);
            refuse(&players, &invite, reason::IGNORED);
        }
    }
    for reply in replies.read().filter(|reply| reply.owner == Owner::Union) {
        let Some((invite, _)) = unions.pending.remove(&reply.player) else { continue };
        parties.other_prompts.remove(&reply.player);
        if !matches!(reply.input, InvitationAnswer::Accept { answer: 1 }) {
            refuse(&players, &invite, reason::DECLINED);
            continue;
        }
        let checked = unions.still_valid(&parties, invite).and_then(|()| {
            let mut bag = bags.get_mut(invite.host).map_err(|_| reason::INVALID_USER)?;
            if bag.busy() {
                return Err(reason::IN_PROGRESS);
            }
            let ticket = Spend::find(&bag, is_ticket).ok_or(reason::NO_TICKET)?;
            let host = players.get(invite.host).map_err(|_| reason::INVALID_USER)?;
            flush_inventory(&mut store.writes, &store.tasks, &store.pool, host.player, &mut bag);
            bag.quest_pending = true;
            Ok((ticket, host.player.user.id, host.player.character.id))
        });
        let (ticket, account, character) = match checked {
            Ok(checked) => checked,
            Err(reason) => {
                refuse(&players, &invite, reason);
                if let Ok(guest) = players.get(invite.guest) {
                    guest.client.send(UnionJoinResponse(UnionResult::Failure { reason }));
                }
                continue;
            },
        };
        let pool = (**store.pool).clone();
        let result = store.writes.enqueue(&store.tasks, account, async move {
            let stored = async {
                let mut db = pool.acquire().await?;
                ticket.write(&mut db, character as i32).await
            };
            WriteOutcome::of(stored.await.map(u64::from), character, "union ticket")
        });
        unions.paying.push(Payment { invite, character, ticket, result });
    }
}

pub(super) fn requests(
    config: Res<GameConfig>,
    mut unions: ResMut<Unions>,
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    sides: super::jobs::Sides,
    bags: Query<&PlayerInventory>,
    prompts: Prompts,
    time: Res<Time<Real>>,
    mut creates: MessageReader<PlayerInputEvent<UnionCreateRequest>>,
    mut invites: MessageReader<PlayerInputEvent<UnionInviteRequest>>,
    mut leaves: MessageReader<PlayerInputEvent<UnionLeaveRequest>>,
) {
    if !config.systems.party_extras {
        creates.clear();
        invites.clear();
        leaves.clear();
        return;
    }
    for event in leaves.read() {
        // The client has no answer for this request. It waits for the change.
        let Some((party, members, _)) = parties.formed(event.player) else { continue };
        if members[0] != event.player || !players.get(event.player).is_ok_and(|peer| peer.ready()) {
            continue;
        }
        if let Some(id) = unions.of(party) {
            unions.groups.get_mut(&id).unwrap().leave(party);
        }
    }
    let wanted: Vec<_> = creates
        .read()
        .map(|event| (event.player, event.input.target, Some(event.input.options)))
        .chain(invites.read().map(|event| (event.player, event.input.target, None)))
        .collect();
    for (sender, target, options) in wanted {
        let Ok(host) = players.get(sender) else { continue };
        let checked = (|| {
            let guest = host
                .visibility
                .entities_in_radius
                .iter()
                .find(|near| near.1.unique_id == target)
                .and_then(|near| players.get(near.0).ok())
                .filter(|guest| guest.ready() && host.ready() && guest.entity != sender && sides.same(sender, guest.entity))
                .ok_or(reason::INVALID_USER)?;
            let invite = unions.check(&parties, sender, guest.entity, options)?;
            let bag = bags.get(sender).map_err(|_| reason::INVALID_USER)?;
            Spend::find(bag, is_ticket).ok_or(reason::NO_TICKET)?;
            let free = [sender, guest.entity]
                .iter()
                .all(|&player| !unions.busy(player) && prompts.free(&parties, player));
            if !free {
                return Err(reason::IN_PROGRESS);
            }
            Ok((guest, invite))
        })();
        let (guest, invite) = match checked {
            Ok(checked) => checked,
            Err(reason) => {
                answer(&host, options.is_some(), UnionResult::Failure { reason });
                continue;
            },
        };
        let inviter = host.object.unique_id;
        guest.client.send(match options {
            Some(options) => PartyInvitation::UnionCreate { inviter, options },
            None => {
                let options = unions.of(invite.parties[0]).map_or(0, |id| unions.groups[&id].options);
                PartyInvitation::UnionInvite { inviter, options }
            },
        });
        unions.pending.insert(guest.entity, (invite, time.elapsed() + INVITE_TIMEOUT));
        parties.other_prompts.insert(guest.entity);
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Unions>()
        .add_message::<PlayerInputEvent<UnionCreateRequest>>()
        .add_message::<PlayerInputEvent<UnionInviteRequest>>()
        .add_message::<PlayerInputEvent<UnionLeaveRequest>>()
        .add_systems(
            Update,
            (finish, answers, requests)
                .chain()
                .after(super::party::matching_joins)
                .in_set(Invitations),
        )
        .add_systems(
            Last,
            roster::publish
                .after(super::party::departures)
                .before(crate::net::despawn_disconnected),
        );
}
