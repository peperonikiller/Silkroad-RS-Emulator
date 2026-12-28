//! Persist the two sides of a friendship together. Group assignment is private to each side.
use crate::{
    comp::{net::Client, player::Player},
    ext::DbPool,
    input::PlayerInputEvent,
    server_plugin::ServerId,
    tasks::TaskCreator,
};
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::{character::FinishLoading, community::*};
use sqlx::PgPool;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const MAX_FRIENDS: usize = 50;
const MAX_GROUPS: i64 = 10;
const ANSWER_TIME: Duration = Duration::from_secs(30);
/// The client has no text for this one. It is for requests that its window
/// does not offer.
const INVALID: u16 = 0x641f;

/// Reasons why a friend request fails (00CDA1F2). The group functions have
/// their own codes from 6418 on.
mod refusal {
    pub const OWN_LIST_FULL: u16 = 0x6408;
    pub const ALREADY_FRIENDS: u16 = 0x6409;
    pub const NO_ANSWER: u16 = 0x640a;
    /// Carries a kind and a name.
    pub const REFUSED: u16 = 0x640b;
    pub const NOT_HERE: u16 = 0x640d;
    pub const ALREADY_ASKED: u16 = 0x640e;
    pub const THEIR_LIST_FULL: u16 = 0x640f;
}

#[derive(Clone, Debug)]
enum Op {
    Load,
    Link(u32),
    Remove(u32),
    Create(String),
    Delete(u16),
    Move(u32, u16),
}
impl Op {
    fn other(&self) -> Option<u32> {
        match self {
            Self::Link(id) | Self::Remove(id) => Some(*id),
            _ => None,
        }
    }
    fn fail(&self, client: &Client, reason: u16) {
        match self {
            Self::Load => client.send(FriendListInfo::new(vec![FriendListGroup::not_assigned()], vec![])),
            Self::Link(_) => client.send(AddFriendReply::Failure { reason, refusal: None }),
            Self::Remove(_) => client.send(DeleteFriendReply::Failure { reason }),
            Self::Create(_) => client.send(CreateGroupReply::Failure { reason }),
            Self::Delete(_) => client.send(DeleteGroupReply::Failure { reason }),
            Self::Move(..) => client.send(MoveFriendReply::Failure { reason }),
        }
    }
}

#[derive(Debug)]
enum Outcome {
    Roster(FriendListInfo),
    Added([FriendListEntry; 2]),
    Created(u16),
    Done,
    Failed(u16),
}

// Use short row locks in stable ID order to enforce caps even across concurrent requests.
async fn run(pool: &PgPool, server: u16, owner: u32, op: &Op) -> Result<Outcome, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let id = owner as i32;
    let other = op.other().unwrap_or(owner) as i32;
    let people = sqlx::query_as::<_, (i32, String, i32)>(
        "SELECT id,charname,character_type FROM characters WHERE id IN ($1,$2)
         AND deletion_end IS NULL AND server_id=$3 ORDER BY id FOR NO KEY UPDATE",
    )
    .bind(id)
    .bind(other)
    .bind(i32::from(server))
    .fetch_all(&mut *tx)
    .await?;
    if !people.iter().any(|p| p.0 == id) {
        return Ok(Outcome::Failed(INVALID));
    }
    let result = match op {
        Op::Load => {
            let mut groups = vec![FriendListGroup::not_assigned()];
            let rows=sqlx::query_as::<_,(i32,String)>(
                "SELECT id,name FROM friends_groups WHERE character_id=$1 AND id BETWEEN 1 AND 32767 ORDER BY id LIMIT 254")
                .bind(id).fetch_all(&mut *tx).await?;
            groups.extend(rows.into_iter().map(|(g, n)| FriendListGroup::new(g as u16, n)));
            let rows = sqlx::query_as::<_, (i32, String, i32, Option<i32>)>(
                "SELECT c.id,c.charname,c.character_type,g.id FROM friends f
                 JOIN characters c ON c.id=f.friend_id
                 LEFT JOIN friends_groups g ON g.character_id=f.character_id AND g.id=f.group_id
                 WHERE f.character_id=$1 AND f.status='ACCEPTED' AND c.server_id=$2 AND c.deletion_end IS NULL
                 ORDER BY lower(c.charname),c.id LIMIT $3",
            )
            .bind(id)
            .bind(i32::from(server))
            .bind(MAX_FRIENDS as i64)
            .fetch_all(&mut *tx)
            .await?;
            let friends = rows
                .into_iter()
                .map(|(who, name, model, g)| {
                    let group = g
                        .and_then(|n| u16::try_from(n).ok())
                        .filter(|n| groups.iter().any(|g| g.id == *n))
                        .unwrap_or(0);
                    FriendListEntry::new(who as u32, name, model as u32, group, true)
                })
                .collect();
            Outcome::Roster(FriendListInfo::new(groups, friends))
        },
        Op::Link(_) => {
            if people.len() != 2 {
                return Ok(Outcome::Failed(refusal::NOT_HERE));
            }
            for (a, b) in [(id, other), (other, id)] {
                let count: i64 =
                    sqlx::query_scalar("SELECT count(*) FROM friends WHERE character_id=$1 AND status='ACCEPTED'")
                        .bind(a)
                        .fetch_one(&mut *tx)
                        .await?;
                if count >= MAX_FRIENDS as i64 {
                    let full = if a == id { refusal::OWN_LIST_FULL } else { refusal::THEIR_LIST_FULL };
                    return Ok(Outcome::Failed(full));
                }
                if sqlx::query(
                    "INSERT INTO friends (character_id,friend_id,status) VALUES ($1,$2,'ACCEPTED')
                    ON CONFLICT(character_id,friend_id) DO UPDATE SET status='ACCEPTED',group_id=NULL
                    WHERE friends.status IS DISTINCT FROM 'ACCEPTED'",
                )
                .bind(a)
                .bind(b)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                    != 1
                {
                    return Ok(Outcome::Failed(refusal::ALREADY_FRIENDS));
                }
            }
            let entry = |i: usize| {
                let (who, name, model) = &people[i];
                FriendListEntry::new(*who as u32, name.clone(), *model as u32, 0, false)
            };
            Outcome::Added([entry(0), entry(1)])
        },
        Op::Remove(_) => {
            let count=sqlx::query("DELETE FROM friends WHERE (character_id=$1 AND friend_id=$2)
                OR (character_id=$2 AND friend_id=$1 AND EXISTS(SELECT 1 FROM friends WHERE character_id=$1 AND friend_id=$2))")
                .bind(id).bind(other).execute(&mut *tx).await?.rows_affected();
            if count == 0 {
                return Ok(Outcome::Failed(INVALID));
            }
            Outcome::Done
        },
        Op::Create(name) => {
            if name.is_empty() || name.encode_utf16().count() > 16 || name.chars().any(char::is_control) {
                return Ok(Outcome::Failed(0x641d));
            }
            let (count, duplicate): (i64, bool) = sqlx::query_as(
                "SELECT count(*),count(*) FILTER(WHERE lower(name)=lower($2))>0
                FROM friends_groups WHERE character_id=$1",
            )
            .bind(id)
            .bind(name)
            .fetch_one(&mut *tx)
            .await?;
            if duplicate {
                return Ok(Outcome::Failed(0x6419));
            }
            if count >= MAX_GROUPS {
                return Ok(Outcome::Failed(0x6418));
            }
            let number: i32 =
                sqlx::query_scalar("INSERT INTO friends_groups(character_id,name) VALUES ($1,$2) RETURNING id")
                    .bind(id)
                    .bind(name)
                    .fetch_one(&mut *tx)
                    .await?;
            if !(1..=32767).contains(&number) {
                return Ok(Outcome::Failed(0x6418));
            }
            Outcome::Created(number as u16)
        },
        Op::Delete(group) => {
            if *group == 0
                || sqlx::query("DELETE FROM friends_groups WHERE character_id=$1 AND id=$2")
                    .bind(id)
                    .bind(i32::from(*group))
                    .execute(&mut *tx)
                    .await?
                    .rows_affected()
                    == 0
            {
                return Ok(Outcome::Failed(INVALID));
            }
            sqlx::query("UPDATE friends SET group_id=NULL WHERE character_id=$1 AND group_id=$2")
                .bind(id)
                .bind(i32::from(*group))
                .execute(&mut *tx)
                .await?;
            Outcome::Done
        },
        Op::Move(who, group) => {
            let count = sqlx::query(
                "UPDATE friends SET group_id=NULLIF($3,0) WHERE character_id=$1 AND friend_id=$2 AND status='ACCEPTED'
                AND ($3=0 OR EXISTS(SELECT 1 FROM friends_groups WHERE character_id=$1 AND id=$3))",
            )
            .bind(id)
            .bind(*who as i32)
            .bind(i32::from(*group))
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if count != 1 {
                return Ok(Outcome::Failed(INVALID));
            }
            Outcome::Done
        },
    };
    tx.commit().await?;
    Ok(result)
}

struct Session {
    entity: Entity,
    name: String,
    /// With the names that this client shows.
    friends: HashMap<u32, String>,
    ready: bool,
}
struct Invitation {
    from: u32,
    to: u32,
    request: u32,
    expires: Duration,
}
impl Invitation {
    fn recipients(&self, kind: u8) -> impl Iterator<Item = (u32, u32)> {
        std::iter::once((self.from, self.to)).chain((kind == 2).then_some((self.to, self.from)))
    }
    fn matches(&self, who: u32, answer: &FriendAnswer) -> bool {
        self.to == who && self.from == answer.sender && self.request == answer.request && answer.accept <= 1
    }
}
struct Job {
    owner: u32,
    session: Entity,
    op: Op,
}
struct Pending {
    job: Job,
    result: Receiver<Result<Outcome, sqlx::Error>>,
}
#[derive(Default)]
pub(super) struct Directory {
    sessions: HashMap<u32, Session>,
    requests: Vec<Invitation>,
    next: u32,
    queue: VecDeque<Job>,
    pending: Vec<Pending>,
}

type Players<'w, 's> = Query<'w, 's, (Entity, &'static Client, &'static Player)>;

impl Directory {
    fn client<'a>(&self, players: &'a Players, id: u32) -> Option<&'a Client> {
        let entry = self.sessions.get(&id)?;
        let (_, client, player) = players.get(entry.entity).ok()?;
        (player.character.id == id).then_some(client)
    }
    fn presence(&self, players: &Players, who: u32, offline: bool) {
        for (&id, session) in &self.sessions {
            if session.friends.contains_key(&who) {
                if let Some(c) = self.client(players, id) {
                    c.send(FriendUpdate::Presence {
                        character: who,
                        offline,
                    });
                }
            }
        }
    }
    /// Who still shows an older name of this character.
    fn outdated(&self, who: u32, name: &str) -> Vec<u32> {
        let old = |session: &Session| session.ready && session.friends.get(&who).is_some_and(|known| known != name);
        self.sessions.iter().filter(|(_, session)| old(session)).map(|(id, _)| *id).collect()
    }
    fn refuse(&self, players: &Players, invite: &Invitation, kind: u8) {
        // DC5060 closes prompt 0x27 for a canceled invitation on the receiving side.
        for (recipient, other) in invite.recipients(kind) {
            if let Some(client) = self.client(players, recipient) {
                let name = self.sessions.get(&other).map(|s| s.name.clone()).unwrap_or_default();
                client.send(AddFriendReply::Failure {
                    reason: refusal::REFUSED,
                    refusal: Some(FriendRefusal { kind, name }),
                });
            }
        }
    }
    /// The time is over. Only kind 2 of a refusal closes the question (00DC52B8) of
    /// the invited player, so that side still gets one.
    fn unanswered(&self, players: &Players, invite: &Invitation) {
        if let Some(client) = self.client(players, invite.from) {
            client.send(AddFriendReply::Failure { reason: refusal::NO_ANSWER, refusal: None });
        }
        if let Some(client) = self.client(players, invite.to) {
            let name = self.sessions.get(&invite.from).map(|s| s.name.clone()).unwrap_or_default();
            client.send(AddFriendReply::Failure {
                reason: refusal::REFUSED,
                refusal: Some(FriendRefusal { kind: 2, name }),
            });
        }
    }
    /// The other player and its client, or the reason why it cannot be asked.
    fn askable<'a>(&self, players: &'a Players, id: u32, name: &str) -> Result<(u32, &'a Client), u16> {
        let me = &self.sessions[&id];
        let target = self.sessions.iter().find(|(_, s)| s.name.eq_ignore_ascii_case(name.trim()));
        let Some((&to, other)) = target.filter(|(to, _)| **to != id) else { return Err(refusal::NOT_HERE) };
        if me.friends.contains_key(&to) {
            return Err(refusal::ALREADY_FRIENDS);
        }
        if me.friends.len() >= MAX_FRIENDS {
            return Err(refusal::OWN_LIST_FULL);
        }
        if other.friends.len() >= MAX_FRIENDS {
            return Err(refusal::THEIR_LIST_FULL);
        }
        // One open question for each player, asked or asking.
        if self.requests.iter().any(|r| [r.from, r.to].iter().any(|x| *x == id || *x == to)) {
            return Err(refusal::ALREADY_ASKED);
        }
        let ready = me.ready && other.ready;
        self.client(players, to).filter(|_| ready).map(|peer| (to, peer)).ok_or(refusal::NOT_HERE)
    }
    fn expire(&mut self, players: &Players, now: Duration) {
        let mut index = 0;
        while index < self.requests.len() {
            let r = &self.requests[index];
            if r.expires <= now && self.sessions.contains_key(&r.from) && self.sessions.contains_key(&r.to) {
                let request = self.requests.swap_remove(index);
                self.unanswered(players, &request);
            } else if !self.sessions.contains_key(&r.from) || !self.sessions.contains_key(&r.to) {
                self.refuse(players, r, 2);
                self.requests.swap_remove(index);
            } else {
                index += 1;
            }
        }
    }
    fn queue(&mut self, players: &Players, owner: u32, op: Op) {
        let Some(s) = self.sessions.get(&owner) else { return };
        if self.queue.iter().filter(|j| j.owner == owner).count() >= 8 {
            if let Some(c) = self.client(players, owner) {
                op.fail(c, INVALID);
            }
            return;
        }
        self.queue.push_back(Job {
            owner,
            session: s.entity,
            op,
        });
    }
    fn request(&mut self, players: &Players, entity: Entity, cmd: &FriendCommand, now: Duration) {
        let Ok((_, client, p)) = players.get(entity) else {
            return;
        };
        let id = p.character.id;
        let Some(me) = self.sessions.get(&id).filter(|s| s.entity == entity) else {
            return;
        };
        if p.character.state != SpawningState::Finished {
            return;
        }
        let op = match cmd {
            FriendCommand::Add(AddFriend { name }) => {
                match self.askable(players, id, name) {
                    Ok((to, peer)) => {
                        self.next = self.next.wrapping_add(1).max(1);
                        let name = me.name.clone();
                        self.requests.push(Invitation {
                            from: id,
                            to,
                            request: self.next,
                            expires: now + ANSWER_TIME,
                        });
                        peer.send(FriendInvite { request: self.next, sender: id, name });
                    },
                    Err(reason) => client.send(AddFriendReply::Failure { reason, refusal: None }),
                }
                return;
            },
            FriendCommand::Answer(answer) => {
                let Some(i) = self.requests.iter().position(|r| r.matches(id, answer)) else {
                    return;
                };
                let invite = self.requests.swap_remove(i);
                if answer.accept == 1 {
                    self.queue(players, invite.from, Op::Link(id));
                } else {
                    self.refuse(players, &invite, 0);
                }
                return;
            },
            FriendCommand::Remove(r) => Op::Remove(r.friend_character_id),
            FriendCommand::CreateGroup(r) => Op::Create(r.name.trim().to_owned()),
            FriendCommand::RemoveGroup(r) => Op::Delete(r.group),
            FriendCommand::Move(r) => Op::Move(r.character, r.group),
        };
        self.queue(players, id, op);
    }
    fn complete(&mut self, players: &Players, job: Job, outcome: Outcome) {
        let owner = job.owner;
        let actor = self
            .client(players, owner)
            .filter(|_| self.sessions[&owner].entity == job.session);
        match (&job.op, outcome) {
            (Op::Load, Outcome::Roster(mut roster)) => {
                let Some(client) = actor else { return };
                for f in &mut roster.friends {
                    f.offline = !self.sessions.contains_key(&f.char_id);
                }
                let s = self.sessions.get_mut(&owner).unwrap();
                s.friends = roster.friends.iter().map(|f| (f.char_id, f.name.clone())).collect();
                if std::mem::replace(&mut s.ready, true) {
                    // Somebody has a new name. The client empties only its friends (0070E620) and
                    // adds the groups to those it has.
                    roster.groups.clear();
                }
                client.send(roster);
            },
            (Op::Link(to), Outcome::Added(entries)) => {
                if let Some(c) = actor {
                    c.send(AddFriendReply::Success);
                }
                for id in [owner, *to] {
                    let Some(c) = self.client(players, id) else { continue };
                    let Some(s) = self.sessions.get_mut(&id).filter(|s| s.ready) else {
                        continue;
                    };
                    let f = if entries[0].char_id == id {
                        &entries[1]
                    } else {
                        &entries[0]
                    };
                    if s.friends.insert(f.char_id, f.name.clone()).is_none() {
                        c.send(FriendUpdate::Added {
                            character: f.char_id,
                            name: f.name.clone(),
                            model: f.char_model,
                        });
                        if !self.sessions.contains_key(&f.char_id) {
                            c.send(FriendUpdate::Presence {
                                character: f.char_id,
                                offline: true,
                            });
                        }
                    }
                }
            },
            (Op::Remove(other), Outcome::Done) => {
                if let Some(c) = actor {
                    c.send(DeleteFriendReply::Success { character: *other });
                }
                for (id, character) in [(owner, *other), (*other, owner)] {
                    if self.sessions.get_mut(&id).is_some_and(|s| s.friends.remove(&character).is_some()) {
                        if let Some(c) = self.client(players, id) {
                            c.send(FriendUpdate::Removed { character });
                        }
                    }
                }
            },
            (Op::Create(name), Outcome::Created(group)) => {
                if let Some(c) = actor {
                    c.send(CreateGroupReply::Success {
                        group,
                        name: name.clone(),
                    });
                }
            },
            (Op::Delete(group), Outcome::Done) => {
                if let Some(c) = actor {
                    c.send(DeleteGroupReply::Success { group: *group });
                }
            },
            (Op::Move(character, group), Outcome::Done) => {
                if let Some(c) = actor {
                    c.send(MoveFriendReply::Success {
                        character: *character,
                        group: *group,
                    });
                }
            },
            (_, Outcome::Failed(reason)) => {
                if let Some(c) = actor {
                    job.op.fail(c, reason);
                }
            },
            _ => unreachable!("operation and result are paired by the database task"),
        }
    }
    fn poll(&mut self, players: &Players, tasks: &TaskCreator, pool: &PgPool, server: u16) {
        let mut i = 0;
        while i < self.pending.len() {
            let outcome = match self.pending[i].result.try_recv() {
                Err(TryRecvError::Empty) => {
                    i += 1;
                    continue;
                },
                Ok(Ok(outcome)) => outcome,
                failure => {
                    tracing::warn!(?failure, "friend operation failed");
                    Outcome::Failed(INVALID)
                },
            };
            let job = self.pending.swap_remove(i).job;
            self.complete(players, job, outcome);
        }
        if self.queue.is_empty() {
            return;
        }
        // Serialize overlapping characters (including a reconnecting roster),
        // while letting unrelated sessions use the database concurrently.
        let mut busy = HashSet::new();
        for p in &self.pending {
            busy.insert(p.job.owner);
            busy.extend(p.job.op.other());
        }
        for _ in 0..self.queue.len() {
            let job = self.queue.pop_front().unwrap();
            let owner = job.owner;
            let blocked = busy.contains(&owner) || job.op.other().is_some_and(|other| busy.contains(&other));
            busy.insert(owner);
            busy.extend(job.op.other());
            if blocked || self.pending.len() >= 8 {
                self.queue.push_back(job);
                continue;
            }
            if matches!(job.op, Op::Load) && !self.sessions.get(&owner).is_some_and(|s| s.entity == job.session) {
                continue;
            }
            let db = pool.clone();
            let op = job.op.clone();
            let result = tasks.create_task(async move { run(&db, server, owner, &op).await });
            self.pending.push(Pending { job, result });
        }
    }
}

pub(super) fn update(
    mut state: Local<Directory>,
    players: Players,
    mut commands: MessageReader<PlayerInputEvent<FriendCommand>>,
    mut joined: MessageReader<PlayerInputEvent<FinishLoading>>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    server: Res<ServerId>,
    time: Res<Time<Real>>,
) {
    let now = time.elapsed();
    let gone: Vec<_> = state
        .sessions
        .iter()
        .filter(|(id, s)| !players.get(s.entity).is_ok_and(|(_, _, p)| p.character.id == **id))
        .map(|(id, _)| *id)
        .collect();
    for id in gone {
        // Keep the departing character's name available for the cancellation.
        if let Some(index) = state.requests.iter().position(|r| r.from == id || r.to == id) {
            let request = state.requests.swap_remove(index);
            state.refuse(&players, &request, 2);
        }
        state.sessions.remove(&id);
        state.presence(&players, id, true);
    }
    state.expire(&players, now);
    for e in joined.read() {
        let Ok((entity, _, p)) = players.get(e.player) else {
            continue;
        };
        if p.character.state != SpawningState::Finished {
            continue;
        }
        let id = p.character.id;
        if state.sessions.get(&id).is_some_and(|s| s.entity == entity) {
            continue;
        }
        state.sessions.insert(
            id,
            Session {
                entity,
                name: p.character.name.clone(),
                friends: HashMap::new(),
                ready: false,
            },
        );
        state.presence(&players, id, false);
        for viewer in state.outdated(id, &p.character.name) {
            state.queue(&players, viewer, Op::Load);
        }
        state.queue(&players, id, Op::Load);
    }
    for e in commands.read() {
        state.request(&players, e.player, &e.input, now);
    }
    state.poll(&players, &tasks, &pool, server.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_requires_live_request_and_recipient() {
        let i = Invitation {
            request: 91,
            from: 1,
            to: 2,
            expires: Duration::from_secs(30),
        };
        let mut a = FriendAnswer {
            request: 91,
            sender: 1,
            accept: 1,
        };
        assert_eq!(i.recipients(0).collect::<Vec<_>>(), [(1, 2)]);
        assert_eq!(i.recipients(2).collect::<Vec<_>>(), [(1, 2), (2, 1)]);
        assert!(i.matches(2, &a));
        assert!(!i.matches(3, &a));
        a.accept = 0;
        assert!(i.matches(2, &a));
        a.sender = 3;
        assert!(!i.matches(2, &a));
        a.sender = 1;
        a.request = 90;
        assert!(!i.matches(2, &a));
        a.request = 91;
        a.accept = 2;
        assert!(!i.matches(2, &a));
    }

    #[test]
    fn friends_hear_a_new_name_when_its_owner_is_back() {
        use crate::chat::fixture::{join, received};
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        let (one, peer) = join(&mut app, 1, "P1");
        let mut state = Directory::default();
        let roster = |name: &str| {
            let friend = FriendListEntry::new(2, name.into(), 1907, 7, true);
            Outcome::Roster(FriendListInfo::new(vec![FriendListGroup::not_assigned()], vec![friend]))
        };
        let load = move || Job { owner: 1, session: one, op: Op::Load };
        let session = Session { entity: one, name: "P1".into(), friends: HashMap::new(), ready: false };
        state.sessions.insert(1, session);
        app.world_mut()
            .run_system_once(move |players: Players| {
                state.complete(&players, load(), roster("Old"));
                assert!(state.outdated(2, "Old").is_empty() && state.outdated(3, "New").is_empty());
                assert_eq!(state.outdated(2, "New"), [1]);
                state.complete(&players, load(), roster("New"));
                assert!(state.outdated(2, "New").is_empty());
            })
            .unwrap();
        let lists: Vec<_> = received::<FriendListInfo>(&peer)
            .into_iter()
            .map(|list| (list.groups.len(), list.friends[0].name.clone(), list.friends[0].group_id))
            .collect();
        assert_eq!(lists, [(1, "Old".into(), 7), (0, "New".into(), 7)]);
    }

    type Said = Vec<(u16, Option<u8>)>;

    /// The failures that this client was told, with the kind of a refusal.
    fn failures(peer: &skrillax_server::DetachedPeer) -> Said {
        crate::chat::fixture::received::<AddFriendReply>(peer)
            .into_iter()
            .map(|reply| match reply {
                AddFriendReply::Failure { reason, refusal } => (reason, refusal.map(|r| r.kind)),
                AddFriendReply::Success => (0, None),
            })
            .collect()
    }

    #[test]
    fn each_failed_request_names_its_reason() {
        use crate::chat::fixture::join;
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        let people: Vec<_> = (1..=4).map(|id| join(&mut app, id, &format!("P{id}"))).collect();
        let mut state = Directory::default();
        for (id, (entity, _)) in (1..).zip(&people) {
            let session = Session { entity: *entity, name: format!("P{id}"), friends: HashMap::new(), ready: true };
            state.sessions.insert(id, session);
        }
        let start = Duration::from_secs(1);
        let actors: Vec<_> = people.iter().map(|(entity, _)| *entity).collect();
        let ask = move |state: &mut Directory, players: &Players, from: usize, name: &str| {
            state.request(players, actors[from - 1], &FriendCommand::Add(AddFriend { name: name.into() }), start);
        };
        app.world_mut()
            .run_system_once(move |players: Players| {
                ask(&mut state, &players, 1, "Nobody");
                ask(&mut state, &players, 1, "p1");
                state.sessions.get_mut(&1).unwrap().friends.insert(2, "P2".into());
                ask(&mut state, &players, 1, "P2");
                state.sessions.get_mut(&3).unwrap().friends = (100..150).map(|id| (id, String::new())).collect();
                ask(&mut state, &players, 1, "P3");
                ask(&mut state, &players, 3, "P1");
                assert!(state.requests.is_empty());
                // One question at a time, and nobody answers it.
                ask(&mut state, &players, 1, " p4 ");
                ask(&mut state, &players, 2, "P4");
                state.expire(&players, start + ANSWER_TIME - Duration::from_millis(1));
                assert_eq!(state.requests.len(), 1);
                state.expire(&players, start + ANSWER_TIME);
                assert!(state.requests.is_empty());
                // Somebody says no.
                ask(&mut state, &players, 2, "P4");
                let answer = FriendAnswer { request: state.next, sender: 2, accept: 0 };
                state.request(&players, players.iter().find(|p| p.2.character.id == 4).unwrap().0, &FriendCommand::Answer(answer), start);
            })
            .unwrap();
        assert_eq!(
            failures(&people[0].1),
            [
                (refusal::NOT_HERE, None),
                (refusal::NOT_HERE, None),
                (refusal::ALREADY_FRIENDS, None),
                (refusal::THEIR_LIST_FULL, None),
                (refusal::NO_ANSWER, None),
            ]
        );
        assert_eq!(failures(&people[1].1), [(refusal::ALREADY_ASKED, None), (refusal::REFUSED, Some(0))]);
        assert_eq!(failures(&people[2].1), [(refusal::OWN_LIST_FULL, None)]);
        assert_eq!(failures(&people[3].1), [(refusal::REFUSED, Some(2))], "closes the question");
    }

    #[tokio::test]
    #[ignore = "local Postgres with temporary tables only"]
    async fn friends_round_trip() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::query("SET search_path = pg_temp,pg_catalog")
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        // Limit this test connection to its temporary tables.
        sqlx::raw_sql("SET search_path=pg_temp,pg_catalog;
            CREATE TEMP TABLE characters(id int PRIMARY KEY,charname text,character_type int,server_id int,deletion_end timestamp);
            CREATE TEMP TABLE friends(character_id int,friend_id int,group_id int,status public.\"FriendStatus\",unique(character_id,friend_id));
            CREATE TEMP TABLE friends_groups(id serial primary key,character_id int,name text,unique(character_id,name));
            INSERT INTO pg_temp.characters VALUES(1,'First',1907,1,NULL),(2,'Second',1908,1,NULL),(3,'Other',1909,2,NULL);")
            .execute(&pool).await?;
        let check = |owner, op| {
            let p = pool.clone();
            async move { run(&p, 1, owner, &op).await.unwrap() }
        };
        for id in [1, 3] {
            assert!(matches!(check(1, Op::Link(id)).await, Outcome::Failed(refusal::NOT_HERE)));
        }
        assert!(matches!(check(2, Op::Link(1)).await, Outcome::Added(_)));
        assert!(matches!(check(1, Op::Link(2)).await, Outcome::Failed(refusal::ALREADY_FRIENDS)));
        // The fourth has a full list.
        sqlx::raw_sql(
            "INSERT INTO pg_temp.characters VALUES(4,'Popular',1907,1,NULL);
             INSERT INTO pg_temp.friends(character_id,friend_id,status) SELECT 4,n,'ACCEPTED' FROM generate_series(100,149) n;",
        )
        .execute(&pool)
        .await?;
        assert!(matches!(check(1, Op::Link(4)).await, Outcome::Failed(refusal::THEIR_LIST_FULL)));
        assert!(matches!(check(4, Op::Link(1)).await, Outcome::Failed(refusal::OWN_LIST_FULL)));
        let Outcome::Created(g) = check(1, Op::Create("Team".into())).await else {
            panic!()
        };
        assert!(matches!(
            check(1, Op::Create("TEAM".into())).await,
            Outcome::Failed(0x6419)
        ));
        assert!(matches!(check(2, Op::Move(1, g)).await, Outcome::Failed(_)));
        assert!(matches!(check(2, Op::Delete(g)).await, Outcome::Failed(_)));
        assert!(matches!(check(1, Op::Move(2, g)).await, Outcome::Done));
        for (who, group) in [(1, g), (2, 0)] {
            let Outcome::Roster(r) = check(who, Op::Load).await else {
                panic!()
            };
            assert_eq!(r.friends.len(), 1);
            assert_eq!(r.friends[0].char_id, 3 - who);
            assert_eq!(r.friends[0].group_id, group);
        }
        assert!(matches!(check(1, Op::Delete(g)).await, Outcome::Done));
        let Outcome::Roster(r) = check(1, Op::Load).await else {
            panic!()
        };
        assert_eq!(r.friends[0].group_id, 0);
        assert!(matches!(check(2, Op::Remove(1)).await, Outcome::Done));
        for who in [1, 2] {
            let Outcome::Roster(r) = check(who, Op::Load).await else {
                panic!()
            };
            assert!(r.friends.is_empty());
        }
        Ok(())
    }
}
