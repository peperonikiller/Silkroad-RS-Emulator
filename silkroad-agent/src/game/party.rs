use crate::chat::guild::Directory;
use crate::comp::exp::Leveled;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health, Mana};
use crate::event::ClientDisconnectedEvent;
use crate::game::block_list::BlockList;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::ecs::query::QueryData;
use bevy::prelude::*;
use silkroad_game_base::{Item, ItemTypeData, SpawningState};
use silkroad_protocol::block_list::BlockKind;
use silkroad_protocol::dungeon::{BattlefieldNews, BattlefieldNotice, ShadowsNotice};
use silkroad_protocol::party::*;
use silkroad_protocol::union_party::GroupUpdate;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

// The engine measures ground distance in decimetres. The boundary is inclusive.
pub(crate) const PARTY_RANGE_SQUARED: f32 = 750.0 * 750.0;
const DISTRIBUTION: u8 = 4; // Individual XP and drops, members may invite.

pub(crate) fn world_layer(position: &Position) -> u32 {
    let world = super::fortress::catalog::world_at(position.location().region()).unwrap_or(1);
    0x0001_0000 | u32::from(world)
}

/// Equal parts. What cannot be divided goes to whoever picks it up.
pub(crate) fn gold_part(amount: u32, people: usize) -> u32 {
    amount / people.max(1) as u32
}

pub(crate) fn in_range(a: &Position, b: &Position) -> bool {
    a.distance_to(b) <= PARTY_RANGE_SQUARED && world_layer(a) == world_layer(b)
}

fn roster_position(position: &Position) -> PartyPosition {
    let p = position.as_protocol();
    let dungeon = p.region & 0x8000 != 0;
    // 1.696 DB5E50 and C2D850 use the first and third coordinates on the map.
    let xyz = [p.pos_x, p.pos_y, p.pos_z];
    PartyPosition {
        region: p.region,
        outdoor: (!dungeon).then(|| xyz.map(|n| n.round() as i16)),
        dungeon: dungeon.then(|| xyz.map(|n| n.round() as i32)),
        world_layer: world_layer(position),
    }
}

// The official party panel tests the complete login world ID before its own
// (wider) distance check. Preserve the real map point for distant members.
fn for_viewer(mut point: PartyPosition, member: &Position, viewer: &Position, settings: u8) -> PartyPosition {
    if settings & 1 != 0 && !in_range(member, viewer) {
        point.world_layer = 0;
    }
    point
}

const INVITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Lowest level that may form or list a party (client 00C0113A, SRO_MSGTIP_46).
const FOUNDER_LEVEL: u8 = 5;

/// Failure codes of the party packets. The client's table is at 00CDCE60.
mod refusal {
    /// "The object is too far."
    pub const TOO_FAR: u16 = 0x0004;
    /// "Wrong calculation." The client checks these forms before it sends them.
    pub const BAD_FORM: u16 = 0x0005;
    /// "Cannot use party matching system at this moment."
    pub const BUSY: u16 = 0x2c06;
    /// "Cannot create a party at your level."
    pub const FOUNDER_LEVEL: u16 = 0x2c0a;
    pub const CREATE_DECLINED: u16 = 0x2c0c;
    /// "Cannot find target."
    pub const NO_TARGET: u16 = 0x2c0f;
    pub const TIMEOUT: u16 = 0x2c10;
    /// Full with shared experience (8), and without (4).
    pub const FULL_SHARED: u16 = 0x2c13;
    pub const FULL: u16 = 0x2c14;
    pub const JOIN_DECLINED: u16 = 0x2c17;
    pub const OTHER_PARTY: u16 = 0x2c18;
    pub const ALREADY_FORMED: u16 = 0x2c1b;
    /// "Cannot find the corresponding party."
    pub const NO_PARTY: u16 = 0x2c1c;
    pub const LEADER_ONLY: u16 = 0x2c1d;
    /// "Not the required level for the party."
    pub const LEVEL: u16 = 0x2c1e;
    /// "In the process of joining a party."
    pub const JOINING: u16 = 0x2c1f;
    pub const JOB_SIDES: u16 = 0x2c23;
    /// "The user registered a party in the party matching system."
    pub const LISTED: u16 = 0x2c25;
    /// "You cannot submit a request to this party to join it."
    pub const BLOCKED: u16 = 0x2c2d;
}
const MATCHING_PAGE_SIZE: usize = 8;
const MATCHING_REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const MATCH_DECLINED: u16 = 0;
const MATCH_ACCEPTED: u16 = 1;
const MATCH_NO_REPLY: u16 = 2;

#[derive(Resource, Default)]
pub(crate) struct Parties {
    pub(super) reset_credit: HashSet<Entity>,
    next_id: u32,
    groups: HashMap<u32, Party>,
    memberships: HashMap<Entity, u32>,
    pending: HashMap<Entity, PendingInvite>,
    disband_after_load: HashSet<Entity>,
    listings: BTreeMap<u32, PartyMatchingSettings>,
    matching_requests: HashMap<Entity, MatchingRequest>,
    next_matching_request: u32,
    next_refresh: Duration,
    /// Questions of systems that share the answer packet with the party.
    pub(super) other_prompts: HashSet<Entity>,
    /// Who left a party, and why, until the union party has read it.
    pub(super) left: Vec<(Entity, u8)>,
    /// The union parties by their ID, kept by the union party.
    pub(super) unions: HashMap<u32, UnionShare>,
    union_turns: HashMap<u32, Entity>,
}

/// What the parties of a union share. The options are those of the setup window (00F75A87, 00F760BF).
#[derive(PartialEq)]
pub(super) struct UnionShare {
    pub options: u8,
    /// In a fixed order.
    pub parties: Vec<u32>,
}

impl UnionShare {
    /// "Exp Auto Share"
    pub const EXP: u8 = 1;
    /// "Item Auto Share"
    pub const ITEM: u8 = 2;
    /// "Distribute items randomly"
    pub const RANDOM_ITEM: u8 = 8;
}

struct Party {
    settings: u8,
    // The first connected member is the leader. Remaining entries are in join order.
    members: Vec<Entity>,
    displays: HashMap<(Entity, Entity), MemberDisplay>,
    last_item_recipient: Option<Entity>,
}

impl Party {
    // A solo matching listing reserves an ID, but no party is formed yet.
    fn formed(&self) -> bool {
        self.members.len() >= 2
    }
}

#[derive(Clone, Copy)]
struct PendingInvite {
    creates: bool,
    inviter: Entity,
    group: Option<u32>,
    settings: u8,
    expires_at: Duration,
}

#[derive(Clone, Copy)]
struct MatchingRequest {
    id: u32,
    listing: u32,
    applicant: Entity,
    applicant_uid: u32,
    expires_at: Duration,
}

impl Parties {
    /// Match the in-game member limits. Never export the leader, title or roster.
    pub(super) fn open_listings(&self) -> Vec<(u32, u8, u8, usize, usize)> {
        self.listings.iter().filter_map(|(&id, details)| {
            let party = self.groups.get(&id)?;
            let count = party.members.len();
            let limit = if party.settings & 1 != 0 { 8 } else { 4 };
            (count > 0 && count < limit).then_some((id, details.min_level, details.max_level, count, limit))
        }).collect()
    }

    /// Any open question of the party, union party or academy.
    pub(crate) fn has_prompt(&self, e: Entity) -> bool { self.owns_prompt(e) || self.other_prompts.contains(&e) }
    /// Opens or removes a question of the union party or academy.
    #[cfg(test)]
    pub(crate) fn ask_for_test(&mut self, e: Entity, open: bool) {
        if open { self.other_prompts.insert(e); } else { self.other_prompts.remove(&e); }
    }
    pub(super) fn owns_prompt(&self, e: Entity) -> bool { self.pending.contains_key(&e) }

    /// Also while only listed for matching or waiting for an answer.
    pub(super) fn engaged(&self, player: Entity) -> bool {
        self.memberships.contains_key(&player)
            || self.has_prompt(player)
            || self.matching_requests.values().any(|request| request.applicant == player)
    }

    /// ID, members with the leader first, and settings of a formed party.
    pub(super) fn formed(&self, member: Entity) -> Option<(u32, &[Entity], u8)> {
        let id = *self.memberships.get(&member)?;
        self.roster(id).map(|(members, settings)| (id, members, settings))
    }

    pub(super) fn roster(&self, id: u32) -> Option<(&[Entity], u8)> {
        self.groups.get(&id).filter(|party| party.formed()).map(|party| (party.members.as_slice(), party.settings))
    }

    fn create(&mut self, leader: Entity, settings: u8) -> u32 {
        self.next_id = self.next_id.checked_add(1).expect("party IDs exhausted");
        self.groups.insert(
            self.next_id,
            Party {
                settings,
                members: vec![leader],
                displays: HashMap::new(),
                last_item_recipient: None,
            },
        );
        self.memberships.insert(leader, self.next_id);
        self.next_id
    }

    #[cfg(test)]
    pub(crate) fn for_test(members: &[Entity], settings: u8) -> Self {
        let mut parties = Self::default();
        parties.form_for_test(members, settings);
        parties
    }

    /// These parties, joined in a union that shares experience or not at all.
    #[cfg(test)]
    pub(crate) fn for_test_union(groups: &[&[Entity]], settings: u8, joined: bool) -> Self {
        let mut own = Self::default();
        let parties = groups.iter().map(|members| own.form_for_test(members, settings)).collect();
        if joined {
            own.unions.insert(1, UnionShare { options: UnionShare::EXP, parties });
        }
        own
    }

    #[cfg(test)]
    pub(super) fn form_for_test(&mut self, members: &[Entity], settings: u8) -> u32 {
        let id = self.create(members[0], settings);
        for &member in &members[1..] {
            self.join_for_test(id, member);
        }
        id
    }

    #[cfg(test)]
    pub(super) fn join_for_test(&mut self, id: u32, member: Entity) {
        self.reset_credit.insert(member);
        if !self.groups[&id].formed() {
            self.reset_credit.insert(self.groups[&id].members[0]);
        }
        self.memberships.insert(member, id);
        self.groups.get_mut(&id).unwrap().members.push(member);
    }

    pub(crate) fn members(&self, member: Entity) -> Option<&[Entity]> {
        let id = self.memberships.get(&member)?;
        let party = self.groups.get(id)?;
        party.formed().then_some(party.members.as_slice())
    }

    pub(crate) fn exp_share_members(&self, member: Entity) -> Option<&[Entity]> {
        let id = self.memberships.get(&member)?;
        let party = self.groups.get(id)?;
        (party.formed() && party.settings & 1 != 0).then_some(party.members.as_slice())
    }

    /// Who shares the experience of a kill: the party, or the union if its option says so.
    pub(crate) fn exp_pool(&self, member: Entity) -> Option<Vec<Entity>> {
        let own = self.exp_share_members(member)?;
        let union = self.union_of(self.memberships[&member], UnionShare::EXP);
        Some(union.map_or_else(|| own.to_vec(), |(_, union)| self.union_members(union)))
    }

    fn union_of(&self, party: u32, options: u8) -> Option<(u32, &UnionShare)> {
        let (&id, union) = self.unions.iter().find(|(_, union)| union.parties.contains(&party))?;
        (union.options & options != 0).then_some((id, union))
    }

    fn union_members(&self, union: &UnionShare) -> Vec<Entity> {
        union.parties.iter().filter_map(|&party| self.roster(party)).flat_map(|(members, _)| members).copied().collect()
    }

    pub(crate) fn loot_party(&self, member: Entity) -> Option<u32> {
        let id = *self.memberships.get(&member)?;
        let party = self.groups.get(&id)?;
        (party.formed() && party.settings & 2 != 0).then_some(id)
    }

    pub(crate) fn active_loot_party(&self, id: u32) -> bool {
        self.groups.get(&id).is_some_and(|party| party.formed())
    }

    pub(crate) fn assign_shared_item(&mut self, id: u32, mut receive: impl FnMut(Entity) -> bool) -> Option<Entity> {
        if let Some((union, share)) = self.union_of(id, UnionShare::ITEM | UnionShare::RANDOM_ITEM) {
            let mut members = self.union_members(share);
            if share.options & UnionShare::RANDOM_ITEM != 0 {
                use rand::seq::SliceRandom;
                members.shuffle(&mut rand::rng());
            } else if let Some(last) = self.union_turns.get(&union).and_then(|last| members.iter().position(|e| e == last)) {
                members.rotate_left(last + 1);
            }
            let recipient = members.into_iter().find(|&member| receive(member))?;
            self.union_turns.insert(union, recipient);
            return Some(recipient);
        }
        let party = self.groups.get_mut(&id)?;
        let start = party.last_item_recipient.and_then(|last| party.members.iter().position(|&member| member == last))
            .map_or(0, |index| index + 1);
        for &member in party.members.iter().cycle().skip(start).take(party.members.len()) {
            if receive(member) {
                party.last_item_recipient = Some(member);
                return Some(member);
            }
        }
        None
    }

    /// The others who may get a part of this gold. Gold that a player put down
    /// has no owner and belongs to whoever takes it.
    pub(crate) fn gold_mates(&self, picker: Entity, drop: &crate::comp::drop::Drop) -> Vec<Entity> {
        let shared = drop.owner.is_some() && self.loot_party(picker).is_some();
        let members = self.members(picker).filter(|_| shared).unwrap_or_default();
        members.iter().copied().filter(|&member| member != picker).collect()
    }

    /// Tells the others who got a shared item. The recipient sees it in the bag.
    /// `person` gives the client and world number of a player who is loaded.
    pub(crate) fn tell_loot<'a>(
        &self,
        recipient: Entity,
        item: &Item,
        person: impl Fn(Entity) -> Option<(&'a Client, u32)>,
    ) {
        let Some((_, member)) = person(recipient) else { return };
        let kind = item.reference.common.type_id;
        let amount = match item.type_data {
            ItemTypeData::Gold { amount } => LootAmount::Gold(amount),
            _ if kind.1 == 3 => LootAmount::Stack(item.stack_size()),
            _ => LootAmount::Single,
        };
        let loot = PartyLoot { member, item: item.reference.common.ref_id, amount };
        for &other in self.members(recipient).unwrap_or_default().iter().filter(|&&other| other != recipient) {
            if let Some((client, _)) = person(other) {
                client.send(loot);
            }
        }
    }

    // A matching listing reserves an ID but does not put the solo publisher in a
    // party on the client. Its direct invitation is still a create request (7060).
    fn direct_invite_settings(&self, inviter: Entity, group: Option<u32>, create: Option<u8>) -> Result<u8, u16> {
        self.may_invite(inviter, group)?;
        let Some(id) = group else {
            // A bare invite (7062) can arrive before the player configures a party.
            let settings = create.unwrap_or(DISTRIBUTION);
            return if settings & !7 == 0 { Ok(settings) } else { Err(refusal::BAD_FORM) };
        };
        let party = &self.groups[&id];
        match create {
            Some(_) if party.formed() => Err(refusal::ALREADY_FORMED),
            Some(requested) if requested != party.settings => Err(refusal::LISTED),
            _ => Ok(party.settings),
        }
    }

    /// Why a player who already has a party or a listing cannot join another.
    fn membership_obstacle(&self, player: Entity) -> Result<(), u16> {
        let Some(id) = self.memberships.get(&player) else { return Ok(()) };
        Err(if self.groups[id].formed() { refusal::OTHER_PARTY } else { refusal::LISTED })
    }

    fn appoint_leader(&mut self, actor: Entity, target: Entity) -> Option<u32> {
        let id = *self.memberships.get(&actor)?;
        let party = self.groups.get_mut(&id)?;
        if actor == target || party.members.first() != Some(&actor) {
            return None;
        }
        let index = party.members.iter().position(|&member| member == target)?;
        // Preserve the relative join order for subsequent automatic succession.
        party.members.remove(index);
        party.members.insert(0, target);
        // As when the leader leaves, retire the old leader's listing. Matching
        // requests are invalidated by matching_joins before it accepts answers.
        self.listings.remove(&id);
        Some(id)
    }

    fn may_invite(&self, inviter: Entity, group: Option<u32>) -> Result<(), u16> {
        if self.memberships.get(&inviter).copied() != group {
            return Err(refusal::NO_PARTY);
        }
        let Some(id) = group else { return Ok(()) };
        let party = &self.groups[&id];
        if party.members[0] != inviter && party.settings & 4 == 0 {
            return Err(refusal::LEADER_ONLY);
        }
        match (party.settings & 1 != 0, party.members.len()) {
            (true, 8..) => Err(refusal::FULL_SHARED),
            (false, 4..) => Err(refusal::FULL),
            _ => Ok(()),
        }
    }
}

#[derive(QueryData)]
pub(crate) struct PartyPeer {
    career: Option<&'static super::jobs::Career>,
    pub(super) entity: Entity,
    pub(super) client: &'static Client,
    pub(super) player: &'static Player,
    pub(super) object: &'static GameEntity,
    pub(super) level: &'static Leveled,
    pub(super) health: &'static Health,
    pub(super) mana: &'static Mana,
    pub(super) position: &'static Position,
    pub(super) masteries: &'static MasteryKnowledge,
    pub(super) visibility: &'static Visibility,
    pub(super) blocks: Option<&'static BlockList>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MemberDisplay {
    guild_id: Option<u32>,
    masteries: [u32; 2],
    pub(super) level: u8,
    vitals: u8,
    pub(super) position: PartyPosition,
}

impl MemberDisplay {
    fn needs_snapshot(&self, prior: &Self) -> bool {
        // The 0x26 incremental update only contains level, HP/MP and position.
        self.guild_id != prior.guild_id || self.masteries != prior.masteries
    }
}

fn leading_masteries(knowledge: &MasteryKnowledge) -> [u32; 2] {
    let mut skills: Vec<_> = knowledge.entries().filter(|(_, level)| *level > 0).collect();
    skills.sort_unstable_by_key(|&(id, level)| (Reverse(level), id));
    [0, 1].map(|index| skills.get(index).map_or(0, |&(id, _)| id))
}

impl PartyPeerItem<'_, '_> {
    pub(super) fn ready(&self) -> bool {
        self.player.character.state == SpawningState::Finished && !self.health.is_dead()
    }

    pub(super) fn display(&self, guilds: &Directory) -> MemberDisplay {
        let tenths =
            |current: u32, maximum: u32| (u64::from(current.min(maximum)) * 10 / u64::from(maximum.max(1))) as u8;
        MemberDisplay {
            guild_id: guilds.0.get(&self.entity).map(|&(id, _)| id),
            masteries: leading_masteries(self.masteries),
            level: self.level.current_level(),
            vitals: tenths(self.health.current_health, self.health.max_health)
                | (tenths(self.mana.current_mana, self.mana.max_mana) << 4),
            position: roster_position(self.position),
        }
    }

    pub(super) fn member(&self, guilds: &Directory) -> PartyMember {
        let display = self.display(guilds);
        PartyMember {
            mask: 0xff,
            uid: self.object.unique_id,
            name: super::jobs::public_name(
                &self.player.character.name,
                self.career.filter(|career| career.worn().is_some()).and_then(|career| career.alias()),
            ),
            model: self.object.ref_id,
            level: display.level,
            vitals: display.vitals,
            position: display.position,
            guild: guilds.0.get(&self.entity).map(|(_, name)| name.clone()).unwrap_or_default(),
            status: Some(4),
            masteries: display.masteries,
        }
    }
}

fn reject(client: &Client, existing: bool, reason: u16) {
    if existing {
        client.send(PartyInviteResponse::Failure { reason });
    } else {
        client.send(PartyCreateResponse::Failure { reason });
    }
}

/// This code only closes the open invitation of the client (00DBCFA5).
fn close_question(players: &Query<PartyPeer>, recipient: Entity) {
    if let Ok(target) = players.get(recipient) {
        if target.player.character.state == SpawningState::Finished {
            target.client.send(PartyJoinResponse::Failure { reason: refusal::TIMEOUT });
        }
    }
}

fn declined(existing: bool) -> u16 {
    if existing { refusal::JOIN_DECLINED } else { refusal::CREATE_DECLINED }
}

pub(crate) fn invitations(
    guilds: Res<Directory>,
    exchanges: Res<super::exchange::Exchanges>,
    revivals: Res<super::revival::Offers>,
    clock: Res<Time>,
    mut parties: ResMut<Parties>,
    time: Res<Time<Real>>,
    players: Query<PartyPeer>,
    sides: super::jobs::Sides,
    mut creates: MessageReader<PlayerInputEvent<PartyCreateRequest>>,
    mut invites: MessageReader<PlayerInputEvent<PartyInviteRequest>>,
    mut answers: MessageReader<super::prompts::Reply>,
) {
    let now = time.elapsed();
    parties.pending.retain(|&recipient, pending| {
        if pending.expires_at > now
            && players.get(pending.inviter).is_ok_and(|peer| peer.ready())
            && players.get(recipient).is_ok_and(|peer| peer.ready())
        {
            return true;
        }
        let reason = if pending.expires_at <= now { refusal::TIMEOUT } else { refusal::NO_TARGET };
        if let Ok(inviter) = players.get(pending.inviter) {
            reject(inviter.client, !pending.creates, reason);
        }
        close_question(&players, recipient);
        false
    });

    for event in answers.read().filter(|event| event.owner == super::prompts::Owner::Party) {
        let Ok(joiner) = players.get(event.player) else {
            continue;
        };
        if joiner.health.is_dead() { continue; }
        let Some(pending) = parties.pending.remove(&event.player) else {
            if matches!(event.input, InvitationAnswer::Accept { answer: 1 }) {
                joiner.client.send(PartyJoinResponse::Failure { reason: refusal::NO_PARTY });
            }
            continue;
        };
        let Ok(inviter) = players.get(pending.inviter) else {
            joiner.client.send(PartyJoinResponse::Failure { reason: refusal::NO_PARTY });
            continue;
        };
        if !matches!(event.input, InvitationAnswer::Accept { answer: 1 }) {
            reject(inviter.client, !pending.creates, declined(!pending.creates));
            continue;
        }
        let requested = pending.creates.then_some(pending.settings);
        let obstacle = parties.direct_invite_settings(pending.inviter, pending.group, requested)
            .and_then(|settings| if settings == pending.settings { Ok(()) } else { Err(refusal::NO_PARTY) })
            .and_then(|()| parties.membership_obstacle(event.player))
            .and_then(|()| if inviter.ready() && joiner.ready() { Ok(()) } else { Err(refusal::NO_TARGET) })
            .and_then(|()| if sides.same(inviter.entity, joiner.entity) { Ok(()) } else { Err(refusal::JOB_SIDES) });
        if let Err(reason) = obstacle {
            reject(inviter.client, !pending.creates, reason);
            joiner.client.send(PartyJoinResponse::Failure { reason });
            continue;
        }
        let id = pending
            .group
            .unwrap_or_else(|| parties.create(pending.inviter, pending.settings));
        let own_uid = inviter.object.unique_id;
        if !pending.creates {
            inviter.client.send(PartyInviteResponse::Success);
        } else {
            inviter.client.send(PartyCreateResponse::Success { own_uid });
        }
        if parties.groups[&id].formed() {
            inviter.client.send(PartyJoinResponse::Success { own_uid });
        }
        attach_member(&mut parties, &players, &guilds, id, &joiner);
    }

    let requests = creates
        .read()
        .map(|event| (event.player, event.input.target, Some(event.input.settings)))
        .chain(invites.read().map(|event| (event.player, event.input.target, None)));
    for (sender, target_uid, requested_settings) in requests {
        let Ok(inviter) = players.get(sender) else { continue };
        let existing = requested_settings.is_none();
        let group = parties.memberships.get(&sender).copied();
        let refused = |code: u16, reason: &str| {
            info!(inviter = inviter.object.unique_id, target = target_uid, ?requested_settings, ?group, code, reason, "Party invitation refused");
            reject(inviter.client, existing, code);
        };
        // A bare invite founds a party too when there is none yet.
        if (!existing || group.is_none()) && inviter.level.current_level() < FOUNDER_LEVEL {
            refused(refusal::FOUNDER_LEVEL, "level of the founder");
            continue;
        }
        let settings = match parties.direct_invite_settings(sender, group, requested_settings) {
            Ok(settings) => settings,
            Err(code) => {
                refused(code, "settings, rights or size of the party");
                continue;
            },
        };
        let target = inviter
            .visibility
            .entities_in_radius
            .iter()
            .find(|entry| entry.1.unique_id == target_uid)
            .map(|entry| entry.0);
        let Some((recipient, target)) =
            target.and_then(|entity| players.get(entity).ok().map(|player| (entity, player)))
        else {
            // Unique IDs of other players stay valid on the whole server.
            let elsewhere = target_uid != inviter.object.unique_id
                && players.iter().any(|peer| peer.object.unique_id == target_uid);
            let code = if elsewhere { refusal::TOO_FAR } else { refusal::NO_TARGET };
            refused(code, "target is not in view");
            continue;
        };
        let membership = parties.membership_obstacle(recipient);
        let obstacle = [
            (!inviter.ready() || !target.ready(), refusal::NO_TARGET, "a player is dead or loading"),
            (recipient == sender, refusal::NO_TARGET, "invited themselves"),
            (!sides.same(sender, recipient), refusal::JOB_SIDES, "job sides differ"),
            (membership.is_err(), membership.err().unwrap_or_default(), "target has a party or a listing"),
            (
                guilds.has_prompt(recipient) || revivals.has_prompt(recipient, clock.elapsed()),
                refusal::BUSY,
                "target has another question open",
            ),
            (exchanges.busy(recipient) || exchanges.busy(sender), refusal::BUSY, "a player is trading"),
            (
                parties.has_prompt(recipient)
                    || parties.has_prompt(sender)
                    || parties.pending.values().any(|invite| invite.inviter == sender || invite.inviter == recipient),
                refusal::BUSY,
                "another party question is open",
            ),
        ];
        if let Some((_, code, reason)) = obstacle.into_iter().find(|(applies, ..)| *applies) {
            refused(code, reason);
            continue;
        }
        parties.pending.insert(
            recipient,
            PendingInvite {
                creates: !existing,
                inviter: sender,
                group,
                settings,
                expires_at: now + INVITE_TIMEOUT,
            },
        );
        let inviter = inviter.object.unique_id;
        info!(inviter, target = target_uid, settings, existing, "Party invitation sent");
        target.client.send(if existing {
            PartyInvitation::Join { inviter, settings }
        } else {
            PartyInvitation::Create { inviter, settings }
        });
    }
}

fn snapshot(
    id: u32, party: &Party, players: &Query<PartyPeer>, guilds: &Directory, viewer: &Position,
) -> Option<PartySnapshot> {
    let members = party.members.iter()
        .map(|&entity| {
            let peer = players.get(entity).ok()?;
            let mut member = peer.member(guilds);
            member.position = for_viewer(member.position, peer.position, viewer, party.settings);
            Some(member)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(PartySnapshot {
        mask: 3,
        id,
        leader_uid: members.first()?.uid,
        settings: party.settings,
        members,
    })
}

fn attach_member(
    parties: &mut Parties,
    players: &Query<PartyPeer>,
    guilds: &Directory,
    id: u32,
    joiner: &PartyPeerItem,
) {
    let entity = joiner.entity;
    parties.memberships.insert(entity, id);
    let party = parties.groups.get_mut(&id).unwrap();
    let leader = players.get(party.members[0]).unwrap();
    let becoming_formed = !party.formed();
    parties.reset_credit.insert(entity);
    if becoming_formed {
        parties.reset_credit.insert(party.members[0]);
    }
    if becoming_formed {
        leader.client.send(PartyJoinResponse::Success { own_uid: leader.object.unique_id });
    }
    joiner.client.send(PartyJoinResponse::Success { own_uid: joiner.object.unique_id });
    if !becoming_formed {
        for peer in party.members.iter().filter_map(|&member| players.get(member).ok()) {
            if peer.player.character.state == SpawningState::Finished {
                let mut member = joiner.member(guilds);
                member.position = for_viewer(member.position, joiner.position, peer.position, party.settings);
                peer.client.send(GroupUpdate::from(PartyUpdate::Add { member }));
            }
        }
    }
    party.members.push(entity);
    if becoming_formed {
        if let Some(roster) = snapshot(id, party, players, guilds, leader.position) {
            leader.client.send(roster);
        }
    }
    if let Some(roster) = snapshot(id, party, players, guilds, joiner.position) {
        joiner.client.send(roster);
    }
}

/// The leader of a listed party that this player may join, or the reason why not.
fn eligible_match(parties: &Parties, listing: u32, applicant: Entity, level: u8) -> Result<Entity, u16> {
    let details = parties.listings.get(&listing).ok_or(refusal::NO_PARTY)?;
    let group = parties.groups.get(&listing).ok_or(refusal::NO_PARTY)?;
    let leader = group.members[0];
    parties.membership_obstacle(applicant)?;
    if !(details.min_level..=details.max_level).contains(&level) {
        return Err(refusal::LEVEL);
    }
    parties.may_invite(leader, Some(listing)).map(|()| leader)
}

pub(crate) fn matching_joins(
    guilds: Res<Directory>,
    mut parties: ResMut<Parties>,
    time: Res<Time<Real>>,
    players: Query<PartyPeer>,
    sides: super::jobs::Sides,
    mut applications: MessageReader<PlayerInputEvent<PartyMatchingApply>>,
    mut answers: MessageReader<PlayerInputEvent<PartyMatchingAnswer>>,
) {
    let now = time.elapsed();
    let refused = |reason: u16| PartyMatchingResult::Failure { reason };
    let Parties { matching_requests, listings, groups, .. } = &mut *parties;
    matching_requests.retain(|&leader, pending| {
        let Ok(applicant) = players.get(pending.applicant) else { return false };
        if pending.expires_at <= now {
            applicant.client.send(PartyMatchingResult::Answered { result: MATCH_NO_REPLY });
            return false;
        }
        if !listings.contains_key(&pending.listing)
            || groups.get(&pending.listing).is_none_or(|group| group.members[0] != leader)
            || players.get(leader).is_err()
        {
            applicant.client.send(refused(refusal::NO_PARTY));
            return false;
        }
        true
    });

    for event in applications.read() {
        let Ok(applicant) = players.get(event.player) else { continue };
        let listing = event.input.listing;
        let leader = eligible_match(&parties, listing, event.player, applicant.level.current_level())
            .and_then(|entity| players.get(entity).map(|peer| (entity, peer)).map_err(|_| refusal::NO_PARTY));
        let (leader_entity, leader) = match leader {
            Ok(found) => found,
            Err(reason) => {
                applicant.client.send(refused(reason));
                continue;
            },
        };
        if leader.blocks.is_some_and(|lists| lists.blocks(BlockKind::PartyMatching, applicant.player.character.id)) {
            applicant.client.send(refused(refusal::BLOCKED));
            continue;
        }
        let obstacle = if !sides.same(applicant.entity, leader.entity) {
            Some(refusal::JOB_SIDES)
        } else if parties.matching_requests.values().any(|request| request.applicant == event.player) {
            Some(refusal::JOINING)
        } else if !applicant.ready() || !leader.ready() || parties.matching_requests.contains_key(&leader_entity) {
            Some(refusal::BUSY)
        } else {
            None
        };
        if let Some(reason) = obstacle {
            applicant.client.send(refused(reason));
            continue;
        }
        parties.next_matching_request = parties.next_matching_request.wrapping_add(1);
        let request = MatchingRequest {
            id: parties.next_matching_request,
            listing,
            applicant: event.player,
            applicant_uid: applicant.object.unique_id,
            expires_at: now + MATCHING_REQUEST_TIMEOUT,
        };
        parties.matching_requests.insert(leader_entity, request);
        let working = applicant.career.is_some_and(|career| career.worn().is_some());
        let mut applicant = applicant.member(&guilds);
        if working {
            applicant.guild.clear();
        }
        leader.client.send(PartyMatchingPrompt {
            request: request.id,
            applicant_uid: request.applicant_uid,
            listing,
            masteries: applicant.masteries,
            status: working.into(),
            applicant,
        });
    }

    for event in answers.read() {
        let Some(request) = parties.matching_requests.get(&event.player).copied() else { continue };
        if request.id != event.input.request || request.applicant_uid != event.input.applicant_uid {
            continue;
        }
        parties.matching_requests.remove(&event.player);
        let Ok(applicant) = players.get(request.applicant) else { continue };
        if event.input.answer != 1 {
            let result = if event.input.answer == 2 { MATCH_NO_REPLY } else { MATCH_DECLINED };
            applicant.client.send(PartyMatchingResult::Answered { result });
            continue;
        }
        let level = applicant.level.current_level();
        let obstacle = match eligible_match(&parties, request.listing, request.applicant, level) {
            Err(reason) => Some(reason),
            Ok(leader) if leader != event.player => Some(refusal::NO_PARTY),
            Ok(_) if !sides.same(event.player, applicant.entity) => Some(refusal::JOB_SIDES),
            Ok(_) if !applicant.ready() || !players.get(event.player).is_ok_and(|leader| leader.ready()) => {
                Some(refusal::BUSY)
            },
            Ok(_) => None,
        };
        if let Some(reason) = obstacle {
            applicant.client.send(refused(reason));
            continue;
        }
        let accepted = PartyMatchingResult::Answered { result: MATCH_ACCEPTED };
        applicant.client.send(accepted);
        if let Ok(leader) = players.get(event.player) {
            leader.client.send(accepted);
        }
        attach_member(&mut parties, &players, &guilds, request.listing, &applicant);
    }
}

fn valid_listing(details: &PartyMatchingSettings) -> bool {
    details.settings <= 7
        && details.purpose <= 3
        && details.min_level > 0
        && details.min_level <= details.max_level
        && (1..=50).contains(&details.title.len())
        && details
            .title
            .bytes()
            .all(|byte| byte.is_ascii_graphic() || byte == b' ')
        && !details.title.trim().is_empty()
}

/// Why this player cannot add a listing, or change or remove the one named.
fn listing_obstacle(
    parties: &Parties,
    player: Entity,
    level: u8,
    edit: Option<u32>,
    details: Option<&PartyMatchingSettings>,
) -> Result<(), u16> {
    let id = if let Some(listing) = edit {
        parties.listings.get(&listing).ok_or(refusal::NO_PARTY)?;
        Some(listing)
    } else {
        let own = parties.memberships.get(&player).copied();
        if own.is_none() && level < FOUNDER_LEVEL {
            return Err(refusal::LEVEL);
        }
        if own.is_some_and(|id| parties.listings.contains_key(&id)) {
            return Err(refusal::ALREADY_FORMED);
        }
        own
    };
    let group = id.map(|id| &parties.groups[&id]);
    if group.is_some_and(|group| group.members[0] != player) {
        return Err(refusal::LEADER_ONLY);
    }
    if details.is_some_and(|details| {
        !valid_listing(details) || group.is_some_and(|group| group.settings != details.settings)
    }) {
        return Err(refusal::BAD_FORM);
    }
    if edit.is_none() && parties.listings.len() >= 255 * MATCHING_PAGE_SIZE {
        return Err(refusal::BUSY);
    }
    Ok(())
}

/// Building a page walks every listing. Requests that pile up within one tick
/// only need the answer to the last one, which is what the window shows.
fn latest_pages<'a>(
    requests: impl Iterator<Item = &'a PlayerInputEvent<PartyMatchingListRequest>>,
) -> HashMap<Entity, u8> {
    requests.map(|event| (event.player, event.input.page)).collect()
}

pub(crate) fn matching(
    guilds: Res<Directory>,
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    mut publishes: MessageReader<PlayerInputEvent<PartyMatchingPublish>>,
    mut edits: MessageReader<PlayerInputEvent<PartyMatchingEdit>>,
    mut deletes: MessageReader<PlayerInputEvent<PartyMatchingDelete>>,
    mut lists: MessageReader<PlayerInputEvent<PartyMatchingListRequest>>,
    mut inspections: MessageReader<PlayerInputEvent<PartyMatchingInspect>>,
) {
    for event in publishes.read() {
        let Ok(player) = players.get(event.player) else {
            continue;
        };
        let details = &event.input.form.details;
        let existing = parties.memberships.get(&event.player).copied();
        let level = player.level.current_level();
        if let Err(reason) = listing_obstacle(&parties, event.player, level, None, Some(details)) {
            player.client.send(PartyMatchingPublished {
                result: PartyMatchingFormResult::Failure { reason },
            });
            continue;
        }
        let id = existing.unwrap_or_else(|| parties.create(event.player, details.settings));
        parties.listings.insert(id, details.clone());
        player.client.send(PartyMatchingPublished {
            result: PartyMatchingFormResult::Success {
                form: PartyMatchingForm {
                    listing: id,
                    party: 0,
                    details: details.clone(),
                },
            },
        });
    }

    for event in edits.read() {
        let Ok(player) = players.get(event.player) else {
            continue;
        };
        let form = &event.input.form;
        let level = player.level.current_level();
        let result = match listing_obstacle(&parties, event.player, level, Some(form.listing), Some(&form.details)) {
            Ok(()) => {
                parties.listings.insert(form.listing, form.details.clone());
                PartyMatchingFormResult::Success {
                    form: PartyMatchingForm {
                        listing: form.listing,
                        party: 0,
                        details: form.details.clone(),
                    },
                }
            },
            Err(reason) => PartyMatchingFormResult::Failure { reason },
        };
        player.client.send(PartyMatchingEdited { result });
    }

    for event in deletes.read() {
        let Ok(player) = players.get(event.player) else {
            continue;
        };
        let listing = event.input.listing;
        let level = player.level.current_level();
        if let Err(reason) = listing_obstacle(&parties, event.player, level, Some(listing), None) {
            player.client.send(PartyMatchingDeleted::Failure { reason });
            continue;
        }
        parties.listings.remove(&listing);
        player.client.send(PartyMatchingDeleted::Success { listing });
        if parties.groups[&listing].members.len() == 1 {
            remove(&mut parties, &players, event.player, 2);
        }
    }

    for (viewer, requested_page) in latest_pages(lists.read()) {
        let Ok(player) = players.get(viewer) else {
            continue;
        };
        let own_listing = parties
            .memberships
            .get(&viewer)
            .copied()
            .filter(|id| parties.listings.contains_key(id));
        let mut ordered: Vec<(u32, &PartyMatchingSettings)> = Vec::with_capacity(parties.listings.len());
        // Verified in sro_client.exe v1.696 (0x00DC5C7B..0x00DC5CB6):
        // The client only marks a listing as "my party" (green highlight + Change/Delete enabled)
        // when index == 0 matches the player's own/leader character name.
        if let Some(id) = own_listing {
            if let Some(details) = parties.listings.get(&id) {
                ordered.push((id, details));
            }
        }
        for (&id, details) in &parties.listings {
            if Some(id) != own_listing {
                ordered.push((id, details));
            }
        }
        let page_count = ordered.len().div_ceil(MATCHING_PAGE_SIZE).max(1) as u8;
        let page = requested_page.min(page_count - 1);
        let entries = ordered
            .into_iter()
            .skip(usize::from(page) * MATCHING_PAGE_SIZE)
            .take(MATCHING_PAGE_SIZE)
            .filter_map(|(listing, details)| {
                let group = parties.groups.get(&listing)?;
                let leader = players.get(group.members[0]).ok()?;
                let country = match leader.player.character.race {
                    silkroad_game_base::Race::Chinese => 0,
                    silkroad_game_base::Race::European => 1,
                };
                Some(PartyMatchingEntry {
                    listing,
                    leader_character: u64::from(leader.player.character.id),
                    leader_name: leader.player.character.name.clone(),
                    country,
                    member_count: group.members.len() as u8,
                    details: details.clone(),
                })
            })
            .collect();
        player.client.send(PartyMatchingList::Success {
            page,
            page_count,
            entries,
        });
    }

    for event in inspections.read() {
        let Ok(player) = players.get(event.player) else { continue };
        let listing = event.input.listing;
        let response = if parties.listings.contains_key(&listing) {
            let members = parties.groups[&listing].members.iter()
                .filter_map(|&entity| players.get(entity).ok())
                .map(|peer| peer.member(&guilds))
                .collect();
            PartyMatchingMembers::Success { members }
        } else {
            PartyMatchingMembers::Unavailable
        };
        player.client.send(response);
    }
}

fn notify_leader(party: &Party, players: &Query<PartyPeer>) {
    let Ok(leader) = players.get(party.members[0]) else { return };
    for member in party.members.iter().filter_map(|&entity| players.get(entity).ok()) {
        if member.player.character.state == SpawningState::Finished {
            member.client.send(GroupUpdate::from(PartyUpdate::SetLeader { uid: leader.object.unique_id }));
        }
    }
}

pub(crate) fn appoint(
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    lookup: Res<EntityLookup>,
    mut requests: MessageReader<PlayerInputEvent<PartyAppointRequest>>,
) {
    for event in requests.read() {
        let Ok(actor) = players.get(event.player) else { continue };
        let changed = lookup.get_entity_for_id(event.input.target)
            .filter(|&target| actor.ready() && players.get(target).is_ok_and(|peer| peer.ready()))
            .and_then(|target| parties.appoint_leader(event.player, target));
        if let Some(id) = changed {
            actor.client.send(PartyAppointResponse::Success { code: 0 });
            notify_leader(&parties.groups[&id], &players);
        } else {
            let reason = match parties.members(event.player) {
                None => refusal::NO_PARTY,
                Some(members) if members[0] != event.player => refusal::LEADER_ONLY,
                Some(_) => refusal::NO_TARGET,
            };
            actor.client.send(PartyAppointResponse::Failure { reason });
        }
    }
}

pub(super) fn remove(parties: &mut Parties, players: &Query<PartyPeer>, removed: Entity, reason: u8) {
    let Some(id) = parties.memberships.remove(&removed) else {
        return;
    };
    parties.left.push((removed, reason));
    let party = parties.groups.get_mut(&id).unwrap();
    let was_formed = party.formed();
    if was_formed {
        parties.reset_credit.insert(removed);
    }
    if was_formed {
        if let Ok(player) = players.get(removed) {
            let packet = GroupUpdate::from(PartyUpdate::Remove {
                uid: player.object.unique_id,
                reason,
            });
            for member in party.members.iter().filter_map(|&entity| players.get(entity).ok()) {
                if member.player.character.state == SpawningState::Finished {
                    member.client.send(packet.clone());
                }
            }
        }
    }
    let leader_left = party.members[0] == removed;
    if leader_left {
        parties.listings.remove(&id);
    }
    if party.last_item_recipient == Some(removed) {
        let index = party.members.iter().position(|&member| member == removed).unwrap();
        let previous = index.checked_sub(1).unwrap_or(party.members.len() - 1);
        party.last_item_recipient = (previous != index).then_some(party.members[previous]);
    }
    party.members.retain(|&member| member != removed);
    party.displays.retain(|&(viewer, member), _| viewer != removed && member != removed);
    if party.members.len() < 2 {
        for member in party.members.iter().copied().chain([removed]) {
            parties.memberships.remove(&member);
            if was_formed {
                parties.reset_credit.insert(member);
                if let Ok(player) = players.get(member) {
                    if player.player.character.state == SpawningState::Finished {
                        player.client.send(GroupUpdate::from(PartyUpdate::Disband { reason: 0 }));
                    } else {
                        parties.disband_after_load.insert(member);
                    }
                }
            }
        }
        parties.groups.remove(&id);
        parties.listings.remove(&id);
    } else if was_formed {
        if leader_left {
            notify_leader(party, players);
        }
        // A client that is loading missed its own removal.
        if players.get(removed).is_ok_and(|peer| peer.player.character.state != SpawningState::Finished) {
            parties.disband_after_load.insert(removed);
        }
    }
}

pub(crate) fn departures(
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    lookup: Res<EntityLookup>,
    mut leaves: MessageReader<PlayerInputEvent<PartyLeaveRequest>>,
    mut kicks: MessageReader<PlayerInputEvent<PartyKickRequest>>,
    mut disconnects: MessageReader<ClientDisconnectedEvent>,
) {
    // The client has a text for both in the Dungeon of Vicious Shadows and on a battlefield.
    let bound = |player: Entity| players.get(player).is_ok_and(|peer| super::instance::binds_party(peer.position));
    // `inside` is the member in the dungeon. Its leader may stand somewhere else.
    let refuse = |peer: &PartyPeerItem, inside: Entity, notice: ShadowsNotice| {
        if players.get(inside).is_ok_and(|member| super::instance::on_battlefield(member.position)) {
            peer.client.send(BattlefieldNotice::new(BattlefieldNews::PartyIsFixed));
        } else {
            peer.client.send(notice);
        }
    };
    for event in leaves.read() {
        if bound(event.player) && parties.members(event.player).is_some() {
            if let Ok(peer) = players.get(event.player) {
                refuse(&peer, event.player, ShadowsNotice::CannotLeaveParty);
            }
            continue;
        }
        remove(&mut parties, &players, event.player, 2);
    }
    for event in kicks.read() {
        let Some(members) = parties.members(event.player) else {
            continue;
        };
        if members[0] != event.player {
            continue;
        }
        if let Some(target) = lookup
            .get_entity_for_id(event.input.target)
            .filter(|target| *target != event.player && members.contains(target))
        {
            if let Some(inside) = [event.player, target].into_iter().find(|&member| bound(member)) {
                if let Ok(peer) = players.get(event.player) {
                    refuse(&peer, inside, ShadowsNotice::CannotDismiss);
                }
                continue;
            }
            remove(&mut parties, &players, target, 4);
        }
    }
    for event in disconnects.read() {
        let entity = event.0;
        parties.reset_credit.insert(entity);
        if let Some(invite) = parties.pending.remove(&entity) {
            if let Ok(inviter) = players.get(invite.inviter) {
                reject(inviter.client, !invite.creates, refusal::NO_TARGET);
            }
        }
        parties.pending.retain(|&recipient, invite| {
            if invite.inviter == entity {
                close_question(&players, recipient);
            }
            invite.inviter != entity
        });
        remove(&mut parties, &players, entity, 1);
        parties.disband_after_load.remove(&entity);
    }
}

pub(crate) fn refresh(
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    guilds: Res<Directory>,
    mut recovered: RemovedComponents<Recovery>,
    time: Res<Time<Real>>,
) {
    // During a teleport/respawn the client cannot receive party deltas. Rebuild
    // the roster after the world is loaded, including any joins and departures.
    for entity in recovered.read() {
        let disband = parties.disband_after_load.remove(&entity);
        let Ok(player) = players.get(entity) else { continue };
        if player.player.character.state != SpawningState::Finished {
            continue;
        }
        if let Some(id) = parties.memberships.get(&entity).copied().filter(|id| parties.groups[id].formed()) {
            if let Some(roster) = snapshot(id, &parties.groups[&id], &players, &guilds, player.position) {
                player.client.send(roster);
            }
        } else if disband {
            player.client.send(GroupUpdate::from(PartyUpdate::Disband { reason: 0 }));
        }
    }

    let now = time.elapsed();
    if now < parties.next_refresh {
        return;
    }
    parties.next_refresh = now + Duration::from_secs(1);
    for (&id, party) in &mut parties.groups {
        if !party.formed() {
            continue;
        }
        // Moving the viewer can also change the state of a stationary teammate.
        let ready: Vec<_> = party.members.iter().filter_map(|&entity| {
            let peer = players.get(entity).ok()?;
            (peer.player.character.state == SpawningState::Finished).then(|| {
                (entity, peer.client, peer.position, peer.display(&guilds), peer.object.unique_id)
            })
        }).collect();
        for &(viewer, client, origin, _, _) in &ready {
            let mut full_update = false;
            let mut changes = Vec::new();
            for &(entity, _, point, mut display, uid) in &ready {
                display.position = for_viewer(display.position, point, origin, party.settings);
                if let Some(prior) = party.displays.insert((viewer, entity), display) {
                    if prior == display { continue; }
                    full_update |= display.needs_snapshot(&prior);
                }
                changes.push(GroupUpdate::from(PartyUpdate::Refresh {
                    uid, mask: 0x26, level: display.level, vitals: display.vitals, position: display.position,
                }));
            }
            if let Some(roster) = full_update.then(|| snapshot(id, party, &players, &guilds, origin)).flatten() {
                client.send(roster);
            } else {
                for packet in changes {
                    client.send(packet);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "party_tests.rs"]
mod packet_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_panel_matches_login_layer_and_tracks_the_viewer_at_75_metres() {
        use silkroad_game_base::{Heading, LocalPosition};
        let at = |x| Position::new(
            LocalPosition(25255u16.into(), cgmath::Vector3::new(x, -24., 1290.)).to_global(), Heading(0.)
        );
        let point = at(850.);
        let packet = roster_position(&point);
        assert_eq!(packet.outdoor, Some([850, -24, 1290]));
        assert_eq!(packet.world_layer, 0x0001_0001);
        assert_eq!(for_viewer(packet, &point, &at(100.), 1), packet);
        assert_eq!(for_viewer(packet, &point, &at(99.), 1).world_layer, 0);
        assert_eq!(for_viewer(packet, &point, &at(99.), 4), packet);
        let copy = point.inside(crate::comp::pos::Copied::new(1.try_into().unwrap(), point.position()));
        assert!(!in_range(&point, &copy));
        assert_eq!(for_viewer(packet, &point, &copy, 3).world_layer, 0);
    }

    #[test]
    fn repeated_list_requests_are_answered_once_with_the_last_page() {
        let mut world = World::new();
        let [a, b] = std::array::from_fn(|_| world.spawn_empty().id());
        let requests = [(a, 0), (a, 1), (b, 4), (a, 2)]
            .map(|(player, page)| PlayerInputEvent::new(player, PartyMatchingListRequest { page }));
        assert_eq!(latest_pages(requests.iter()), HashMap::from([(a, 2), (b, 4)]));
    }

    #[test]
    fn solo_publisher_can_directly_invite_with_matching_settings() {
        let mut parties = Parties::default();
        let mut world = World::new();
        let leader = world.spawn_empty().id();
        let member = world.spawn_empty().id();
        assert_eq!(parties.direct_invite_settings(leader, None, None), Ok(4));
        for settings in 0..=7 {
            assert_eq!(parties.direct_invite_settings(leader, None, Some(settings)), Ok(settings));
        }
        assert_eq!(parties.direct_invite_settings(leader, None, Some(8)), Err(refusal::BAD_FORM));
        let id = parties.create(leader, 3);
        assert_eq!(parties.members(leader), None);
        assert_eq!(parties.direct_invite_settings(leader, Some(id), Some(3)), Ok(3));
        assert_eq!(parties.direct_invite_settings(leader, Some(id), Some(1)), Err(refusal::LISTED));
        assert_eq!(parties.direct_invite_settings(leader, None, Some(3)), Err(refusal::NO_PARTY));

        // A concurrent matching acceptance makes the original create request stale.
        let group = parties.groups.get_mut(&id).unwrap();
        group.members.push(member);
        parties.memberships.insert(member, id);
        assert_eq!(parties.direct_invite_settings(leader, Some(id), Some(3)), Err(refusal::ALREADY_FORMED));
        assert_eq!(parties.direct_invite_settings(leader, Some(id), None), Ok(3));
        assert_eq!(parties.direct_invite_settings(member, Some(id), None), Err(refusal::LEADER_ONLY));
        assert_eq!(parties.exp_share_members(member), Some([leader, member].as_slice()));
        assert_eq!(parties.loot_party(member), Some(id));
    }

    #[test]
    fn public_listings_exclude_full_and_retired_parties() {
        let mut parties = Parties::default();
        let mut world = World::new();
        for (settings, limit) in [(0, 4), (3, 8)] {
            let id = parties.create(world.spawn_empty().id(), settings);
            parties.listings.insert(id, PartyMatchingSettings {
                settings, purpose: 0, min_level: 5, max_level: 100, title: "Private title".into(),
            });
            assert_eq!(parties.open_listings(), [(id, 5, 100, 1, limit)]);
            for _ in 1..limit {
                parties.groups.get_mut(&id).unwrap().members.push(world.spawn_empty().id());
            }
            assert!(parties.open_listings().is_empty());
            parties.groups.remove(&id);
            assert!(parties.open_listings().is_empty());
        }
    }

    #[test]
    fn only_current_leader_can_appoint_a_different_member_and_retire_the_listing() {
        let mut parties = Parties::default();
        let mut world = World::new();
        let [leader, first, second, outsider] = std::array::from_fn(|_| world.spawn_empty().id());
        let id = parties.create(leader, 3);
        parties.listings.insert(id, PartyMatchingSettings {
            settings: 3, purpose: 0, min_level: 1, max_level: 110, title: "Recruiting".into(),
        });
        assert_eq!(parties.appoint_leader(leader, outsider), None);
        for member in [first, second] {
            parties.groups.get_mut(&id).unwrap().members.push(member);
            parties.memberships.insert(member, id);
        }
        for (actor, target) in [(first, second), (leader, leader), (outsider, leader), (leader, outsider)] {
            assert_eq!(parties.appoint_leader(actor, target), None);
        }
        assert_eq!(parties.members(first).unwrap(), &[leader, first, second]);
        assert_eq!(eligible_match(&parties, id, outsider, 20), Ok(leader));
        assert_eq!(parties.appoint_leader(leader, second), Some(id));
        assert_eq!(parties.members(first).unwrap(), &[second, leader, first]);
        assert_eq!(parties.exp_share_members(leader).unwrap(), &[second, leader, first]);
        assert_eq!(parties.loot_party(second), Some(id));
        assert_eq!(eligible_match(&parties, id, outsider, 20), Err(refusal::NO_PARTY));
        assert_eq!(parties.may_invite(leader, Some(id)), Err(refusal::LEADER_ONLY));
        assert_eq!(parties.may_invite(second, Some(id)), Ok(()));
        assert_eq!(parties.appoint_leader(leader, first), None);
        assert_eq!(parties.appoint_leader(second, first), Some(id));
    }

    #[test]
    fn guild_and_mastery_changes_require_full_rosters_but_vitals_do_not() {
        let mut knowledge = MasteryKnowledge::new(&[(1, 0), (5, 3), (4, 3), (9, 2)]);
        let initial = MemberDisplay {
            level: 3,
            vitals: 0xaa,
            guild_id: None,
            masteries: leading_masteries(&knowledge),
            position: PartyPosition { region: 24485, outdoor: Some([10, 12, 1]), dungeon: None, world_layer: 1 },
        };
        assert_eq!(initial.masteries, [4, 5]);
        let mut next = initial;
        next.vitals = 0xa6;
        next.level = 4;
        next.position.outdoor = Some([12, 10, 1]);
        assert!(!next.needs_snapshot(&initial));
        next.guild_id = Some(11);
        assert!(next.needs_snapshot(&initial));
        assert!(initial.needs_snapshot(&next));
        knowledge.level_mastery_by(9, 2);
        next.guild_id = None;
        next.masteries = leading_masteries(&knowledge);
        assert_eq!(next.masteries, [9, 4]);
        assert!(next.needs_snapshot(&initial));
    }
}
