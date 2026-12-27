//! Compare every union with what its players were last told, once per frame
//! after all party changes. The client looks up members without a check in some
//! of these messages, so a message may only name members it already lists.
use super::{reason, Parties, PartyPeer, Unions};
use crate::chat::guild::Directory;
use crate::game::party::{PartyPeerItem, UnionShare};
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::party::PartyPosition;
use silkroad_protocol::union_party::*;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Local choice, the same as for the own party.
const REFRESH: Duration = Duration::from_secs(1);
/// How a member left if the party did not say so: by request.
const LEFT_PARTY: u8 = 2;

/// A party as the clients know it. The leader is first. A new party is empty.
#[derive(Clone, Default)]
struct Listed {
    party: u32,
    members: Vec<(Entity, u32)>,
}

impl Listed {
    fn has(&self, uid: u32) -> bool {
        self.members.iter().any(|member| member.1 == uid)
    }

    fn leader(&self) -> Option<u32> {
        self.members.first().map(|member| member.1)
    }
}

pub(super) struct Union {
    pub options: u8,
    /// The host is first.
    parties: Vec<Listed>,
    leaving: Vec<u32>,
}

impl Union {
    pub fn new(options: u8, host: u32, guest: u32) -> Self {
        let mut union = Union { options, parties: Vec::new(), leaving: Vec::new() };
        union.add(host);
        union.add(guest);
        union
    }

    pub fn add(&mut self, party: u32) {
        self.parties.push(Listed { party, members: Vec::new() });
    }

    pub fn leave(&mut self, party: u32) {
        self.leaving.push(party);
    }

    pub fn host(&self) -> u32 {
        self.parties[0].party
    }

    pub fn includes(&self, party: u32) -> bool {
        self.parties.iter().any(|listed| listed.party == party)
    }

    pub fn len(&self) -> usize {
        self.parties.len()
    }
}

/// What one client shows.
pub(super) struct Shown {
    union: u32,
    party: u32,
    /// Something changed while the client was loading.
    stale: bool,
}

#[derive(Default)]
pub(super) struct Watch {
    pub(super) shown: HashMap<Entity, Shown>,
    moves: HashMap<Entity, (u8, PartyPosition)>,
    pub(super) next_refresh: Duration,
}

struct View<'a, 'w, 's> {
    players: &'a Query<'w, 's, PartyPeer>,
    guilds: &'a Directory,
}

impl View<'_, '_, '_> {
    fn finished(&self, player: Entity) -> Option<PartyPeerItem<'_, '_>> {
        self.players
            .get(player)
            .ok()
            .filter(|peer| peer.player.character.state == SpawningState::Finished)
    }

    fn list(&self, parties: &Parties, party: u32) -> Option<Listed> {
        let (members, _) = parties.roster(party)?;
        let members = members
            .iter()
            .filter_map(|&entity| Some((entity, self.players.get(entity).ok()?.object.unique_id)))
            .collect();
        Some(Listed { party, members })
    }

    fn wire(&self, parties: &Parties, listed: &Listed) -> Option<UnionParty> {
        let members: Vec<_> = listed
            .members
            .iter()
            .filter_map(|&(entity, _)| Some(self.players.get(entity).ok()?.member(self.guilds)))
            .collect();
        Some(UnionParty {
            mask: 2,
            party: listed.party,
            leader_uid: listed.leader()?,
            settings: parties.roster(listed.party)?.1,
            members,
        })
    }
}

/// The changes between two rosters, in the order the client needs them.
struct Changes {
    /// For everybody.
    left: Vec<UnionUpdate>,
    /// For the other parties. The own party has its own messages for these.
    removed: Vec<(u32, UnionUpdate)>,
    added: Vec<(u32, UnionUpdate)>,
    /// These parties have new members, so theirs need the full list again.
    grown: HashSet<u32>,
    /// For everybody.
    leaders: Vec<UnionUpdate>,
}

impl Changes {
    fn between(
        union: u32,
        before: &[Listed],
        after: &[Listed],
        why: &HashMap<Entity, u8>,
        view: &View,
        parties: &Parties,
    ) -> Self {
        let mut changes = Changes {
            left: Vec::new(),
            removed: Vec::new(),
            added: Vec::new(),
            grown: HashSet::new(),
            leaders: Vec::new(),
        };
        for old in before.iter().filter(|old| !old.members.is_empty()) {
            let party = old.party;
            let Some(new) = after.iter().find(|new| new.party == party) else {
                changes.left.push(UnionUpdate::PartyLeft { union, party, reason: reason::LEFT });
                continue;
            };
            for &(entity, uid) in old.members.iter().filter(|member| !new.has(member.1)) {
                let reason = u16::from(why.get(&entity).copied().unwrap_or(LEFT_PARTY));
                changes.removed.push((party, UnionUpdate::MemberLeft { union, party, uid, reason }));
            }
            for &(entity, _) in new.members.iter().filter(|member| !old.has(member.1)) {
                let Ok(peer) = view.players.get(entity) else { continue };
                changes.grown.insert(party);
                changes
                    .added
                    .push((party, UnionUpdate::MemberJoined { union, party, member: peer.member(view.guilds) }));
            }
            if let Some(leader_uid) = new.leader().filter(|&uid| old.leader() != Some(uid)) {
                changes.leaders.push(UnionUpdate::LeaderChanged { union, party, leader_uid });
                if after[0].party == party {
                    changes.leaders.push(UnionUpdate::HostChanged { union, leader_uid });
                }
            }
        }
        for new in after {
            let known = before.iter().any(|old| old.party == new.party && !old.members.is_empty());
            if let Some(party) = (!known).then(|| view.wire(parties, new)).flatten() {
                changes.added.push((new.party, UnionUpdate::PartyJoined { party }));
            }
        }
        changes
    }

    fn is_empty(&self) -> bool {
        self.left.is_empty() && self.removed.is_empty() && self.added.is_empty() && self.leaders.is_empty()
    }

    fn send(&self, peer: &PartyPeerItem, own: u32, full: Option<&UnionSnapshot>) {
        let send = |update: &UnionUpdate| peer.client.send(GroupUpdate::from(update.clone()));
        let others = |updates: &[(u32, UnionUpdate)]| {
            updates.iter().filter(|(party, _)| *party != own).for_each(|(_, update)| send(update));
        };
        self.left.iter().for_each(send);
        others(&self.removed);
        others(&self.added);
        if let Some(full) = full.filter(|_| self.grown.contains(&own)) {
            peer.client.send(full.clone());
        }
        self.leaders.iter().for_each(send);
    }
}

fn why_closed(union: &Union, after: &[Listed]) -> Option<u16> {
    let host = union.host();
    if union.leaving.contains(&host) {
        Some(reason::CLOSED_BY_HOST)
    } else if after.first().is_none_or(|first| first.party != host) {
        Some(reason::HOST_DISSOLVED)
    } else if after.len() < 2 {
        Some(reason::TOO_FEW)
    } else {
        None
    }
}

pub(super) fn publish(
    mut unions: ResMut<Unions>,
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    guilds: Res<Directory>,
    time: Res<Time<Real>>,
) {
    let why: HashMap<Entity, u8> = std::mem::take(&mut parties.bypass_change_detection().left).into_iter().collect();
    if unions.groups.is_empty() && unions.watch.shown.is_empty() {
        return;
    }
    let (unions, shared) = (&mut *unions, parties.bypass_change_detection());
    let parties = &*shared;
    let view = View { players: &players, guilds: &guilds };
    let Unions { groups, watch, .. } = unions;
    let now = time.elapsed();
    let refresh = now >= watch.next_refresh;
    if refresh {
        watch.next_refresh = now + REFRESH;
    }
    groups.retain(|&id, union| {
        let after: Vec<_> = union
            .parties
            .iter()
            .filter(|listed| !union.leaving.contains(&listed.party))
            .filter_map(|listed| view.list(parties, listed.party))
            .collect();
        if after.iter().any(|listed| listed.members.is_empty()) {
            return true;
        }
        if let Some(reason) = why_closed(union, &after) {
            close(id, reason, parties, &view, watch);
            return false;
        }
        let changes = Changes::between(id, &union.parties, &after, &why, &view, parties);
        let full = UnionSnapshot {
            mask: 3,
            union: id,
            host_party: union.host(),
            options: union.options,
            parties: after.iter().filter_map(|listed| view.wire(parties, listed)).collect(),
        };
        for listed in &after {
            for &(entity, _) in &listed.members {
                show(id, listed.party, entity, &changes, &full, &view, watch);
            }
        }
        if refresh {
            send_moves(id, &after, &view, watch);
        }
        union.parties = after;
        union.leaving.clear();
        true
    });
    // Everybody who still shows a union that their party is no longer in.
    watch.shown.retain(|&entity, shown| {
        if groups.get(&shown.union).is_some_and(|union| union.includes(shown.party))
            && parties.formed(entity).is_some_and(|(party, ..)| party == shown.party)
        {
            return true;
        }
        if players.get(entity).is_err() {
            return false;
        }
        let Some(peer) = view.finished(entity) else {
            shown.stale = true;
            return true;
        };
        // Leaving the own party or its end has already closed the window.
        if parties.formed(entity).is_some_and(|(party, ..)| party == shown.party) {
            peer.client.send(GroupUpdate::from(own_party_left(shown)));
        }
        false
    });
    watch.moves.retain(|entity, _| watch.shown.contains_key(entity));
    shared.unions = groups
        .iter()
        .map(|(&id, union)| {
            let parties = union.parties.iter().map(|listed| listed.party).collect();
            (id, UnionShare { options: union.options, parties })
        })
        .collect();
}

/// For the own party this clears the whole list without looking anybody up.
fn own_party_left(shown: &Shown) -> UnionUpdate {
    UnionUpdate::PartyLeft { union: shown.union, party: shown.party, reason: reason::LEFT }
}

fn show(
    union: u32,
    party: u32,
    entity: Entity,
    changes: &Changes,
    full: &UnionSnapshot,
    view: &View,
    watch: &mut Watch,
) {
    let Some(peer) = view.finished(entity) else {
        if let Some(shown) = watch.shown.get_mut(&entity).filter(|_| !changes.is_empty()) {
            shown.stale = true;
        }
        return;
    };
    match watch.shown.get(&entity) {
        Some(shown) if shown.union == union && shown.party == party && !shown.stale => {
            changes.send(&peer, party, Some(full));
            return;
        },
        Some(shown) if shown.party == party => peer.client.send(GroupUpdate::from(own_party_left(shown))),
        _ => {},
    }
    peer.client.send(full.clone());
    watch.shown.insert(entity, Shown { union, party, stale: false });
}

fn close(union: u32, reason: u16, parties: &Parties, view: &View, watch: &mut Watch) {
    watch.shown.retain(|&entity, shown| {
        if shown.union != union {
            return true;
        }
        // A loading client is told when it is back.
        let Some(peer) = view.finished(entity).filter(|_| !shown.stale) else { return true };
        if parties.formed(entity).is_some_and(|(party, ..)| party == shown.party) {
            peer.client.send(GroupUpdate::from(UnionUpdate::Dissolve { union, reason }));
        }
        false
    });
}

fn send_moves(union: u32, after: &[Listed], view: &View, watch: &mut Watch) {
    let mut moved = Vec::new();
    for listed in after {
        for &(entity, uid) in &listed.members {
            let Some(peer) = view.finished(entity) else { continue };
            let display = peer.display(view.guilds);
            let (level, position) = (display.level, display.position);
            if watch.moves.insert(entity, (level, position)) != Some((level, position)) {
                let party = listed.party;
                moved.push((party, UnionUpdate::MemberMoved { union, party, uid, mask: 0x22, level, position }));
            }
        }
    }
    for listed in after {
        for &(entity, _) in &listed.members {
            let Some(peer) = view.finished(entity) else { continue };
            for (_, update) in moved.iter().filter(|(party, _)| *party != listed.party) {
                peer.client.send(GroupUpdate::from(update.clone()));
            }
        }
    }
}
