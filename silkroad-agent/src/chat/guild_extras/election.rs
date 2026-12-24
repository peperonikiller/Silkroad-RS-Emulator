//! The vote for a new guild master. It lives in memory, so a restart ends it
//! without a result. Only the time of the last vote is stored.
use super::rules::*;
use super::{guard, Visitors, Work};
use crate::chat::guild::{command, Queue};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_protocol::guild_events::*;
use silkroad_protocol::local_guild::{GuildAck, GuildRequest, TRANSFER};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// From the question that the client shows before a member votes.
pub(super) const DURATION: Duration = Duration::from_secs(10 * 60);
/// Local choice. The client only says that an election cannot be called now.
const PAUSE_DAYS: i32 = 7;
/// Local choice. The client shows whole minutes.
const REMINDER: Duration = Duration::from_secs(60);
/// The place of a candidate is one byte and `FF` means none.
const MAX_SEATS: usize = 200;

pub(in crate::chat) struct Election {
    key: u32,
    /// Everybody in the guild at the start, in the order the clients get.
    seats: Vec<u32>,
    votes: BTreeMap<u32, u8>,
    ends_at: Duration,
    reminder: Duration,
    /// Clients that were told the key. The others would crash on it.
    known: HashSet<Entity>,
    /// Clients that have the window with the candidates.
    joined: HashSet<Entity>,
    /// The new master is being stored.
    closing: Option<(u32, Receiver<bool>)>,
}

impl Election {
    pub(in crate::chat) fn new(key: u32, seats: Vec<u32>, now: Duration) -> Self {
        Self {
            key,
            seats,
            votes: BTreeMap::new(),
            ends_at: now + DURATION,
            reminder: now + REMINDER,
            known: HashSet::new(),
            joined: HashSet::new(),
            closing: None,
        }
    }

    fn count(&self, candidate: u8) -> u8 {
        self.votes.values().filter(|vote| **vote == candidate).count() as u8
    }

    fn candidates(&self) -> Vec<Candidate> {
        let seats = self.seats.iter().zip(0u8..);
        seats.map(|(&member, place)| Candidate { member, votes: self.count(place) }).collect()
    }

    /// `None` when the character may not vote or repeats the same vote.
    fn vote(&mut self, voter: u32, to: u8) -> Option<ElectionChange> {
        if !self.seats.contains(&voter) || usize::from(to) >= self.seats.len() {
            return None;
        }
        let from = self.votes.insert(voter, to).unwrap_or(NO_CANDIDATE);
        (from != to).then(|| ElectionChange::Voted { key: self.key, from, to, votes: self.count(to) })
    }

    /// Local choice: more than half of all members, not only of the voters.
    fn winner(&self) -> Option<u32> {
        self.candidates()
            .into_iter()
            .find(|candidate| usize::from(candidate.votes) * 2 > self.seats.len())
            .map(|candidate| candidate.member)
    }

    fn remaining_ms(&self, now: Duration) -> u32 {
        self.ends_at.saturating_sub(now).as_millis().max(1) as u32
    }

    /// The new roster of this client contains the vote.
    pub(in crate::chat) fn introduce(&mut self, client: Entity, now: Duration) -> OpenVote {
        self.known.insert(client);
        self.joined.remove(&client);
        OpenVote { key: self.key, kind: MASTER_VOTE, remaining_ms: self.remaining_ms(now) }
    }

    pub(in crate::chat) fn knows(&self, client: Entity) -> bool {
        self.known.contains(&client)
    }

    pub(in crate::chat) fn same_people<'a>(&self, people: impl ExactSizeIterator<Item = &'a u32>) -> bool {
        people.len() == self.seats.len() && people.into_iter().all(|id| self.seats.contains(id))
    }

    fn tell(&self, clients: &HashSet<Entity>, players: &Query<(&Client, &Player)>, change: ElectionChange) {
        for (client, _) in clients.iter().filter_map(|entity| players.get(*entity).ok()) {
            client.send(change);
        }
    }
}

/// The members changed although the guild commands wait for the vote, for
/// example because a character was deleted.
pub(in crate::chat) fn cancel(queue: &mut Queue, guild: u32, players: &Query<(&Client, &Player)>) {
    let Some(election) = queue.elections.get_mut(&guild) else { return };
    let ended = ElectionChange::Ended { key: election.key, verdict: Verdict::Cancelled };
    election.tell(&election.known, players, ended);
    election.known.clear();
    election.joined.clear();
    // A transfer that already runs still has to be read afterwards.
    if election.closing.is_none() {
        queue.elections.remove(&guild);
    }
}

type Opened = Result<Vec<u32>, u16>;

#[derive(Resource, Default)]
pub(super) struct Openings {
    key: u32,
    waiting: Vec<(Entity, u32, Receiver<Opened>)>,
}

/// Stores the start and returns the candidates.
pub(super) async fn open(db: &mut PgConnection, guild: i32, actor: i32) -> Result<Opened, sqlx::Error> {
    super::lock_guilds(db).await?;
    let seats: Vec<i32> = sqlx::query_scalar(
        "SELECT m.character_id FROM local_guild_member m JOIN characters c ON c.id = m.character_id
         WHERE m.guild_id = $1 ORDER BY m.grade DESC, c.charname",
    )
    .bind(guild)
    .fetch_all(&mut *db)
    .await?;
    if !seats.contains(&actor) {
        return Ok(Err(DENIED));
    }
    if !(2..=MAX_SEATS).contains(&seats.len()) {
        return Ok(Err(NOT_DONE));
    }
    let started = sqlx::query(
        "INSERT INTO local_guild_election (guild_id) VALUES ($1)
         ON CONFLICT (guild_id) DO UPDATE SET started_at = now()
         WHERE local_guild_election.started_at < now() - make_interval(days => $2)",
    )
    .bind(guild)
    .bind(PAUSE_DAYS)
    .execute(db)
    .await?;
    Ok(if started.rows_affected() == 1 {
        Ok(seats.into_iter().map(|id| id as u32).collect())
    } else {
        Err(NO_ELECTION)
    })
}

/// Makes the winner the master. The old one becomes a plain member, as after a
/// transfer at the guild manager.
pub(super) async fn crown(db: &mut PgConnection, guild: i32, winner: u32) -> Result<bool, sqlx::Error> {
    super::lock_guilds(db).await?;
    let master: Option<i32> =
        sqlx::query_scalar("SELECT character_id FROM local_guild_member WHERE guild_id = $1 AND grade = 3")
            .bind(guild)
            .fetch_optional(&mut *db)
            .await?;
    let Some(master) = master else { return Ok(false) };
    if master as u32 == winner {
        return Ok(true);
    }
    let request = GuildRequest { op: TRANSFER, guild: guild as u32, argument: winner.to_string() };
    if guard::refusal(db, master, &request, true).await?.is_some() {
        return Ok(false);
    }
    Ok(command(db, master, TRANSFER, request.guild, &request.argument).await? == "Leadership transferred")
}

#[derive(SystemParam)]
pub(super) struct Ballots<'w, 's> {
    starts: MessageReader<'w, 's, PlayerInputEvent<ElectionRequest>>,
    openings: MessageReader<'w, 's, PlayerInputEvent<BallotRequest>>,
    votes: MessageReader<'w, 's, PlayerInputEvent<VoteRequest>>,
}

pub(super) fn run(
    mut input: Ballots,
    mut openings: ResMut<Openings>,
    mut queue: ResMut<Queue>,
    mut work: ResMut<Work>,
    visitors: Visitors,
    players: Query<(&Client, &Player)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    let now = visitors.time.elapsed();
    let answer = |player: Entity, result: GuildAck| {
        if let Ok((client, _)) = players.get(player) {
            client.send(ElectionReply { result });
        }
    };
    for i in (0..openings.waiting.len()).rev() {
        let opened = match openings.waiting[i].2.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Err(NOT_DONE),
            Ok(opened) => opened,
        };
        let (player, guild, _) = openings.waiting.swap_remove(i);
        match opened {
            Ok(seats) => {
                openings.key += 1;
                let election = Election::new(openings.key, seats, now);
                answer(player, GuildAck::Success);
                begin(&mut queue, guild, election, &players, &visitors, now);
            },
            Err(error) => answer(player, GuildAck::Failure { error }),
        }
    }
    for event in input.starts.read() {
        let checked = visitors.check(event.player, Some(event.input.npc)).and_then(|(account, character, guild)| {
            let running = queue.elections.contains_key(&guild) || openings.waiting.iter().any(|open| open.1 == guild);
            if running {
                Err(NO_ELECTION)
            } else if !work.attempts.allow(account, now) {
                Err(BUSY)
            } else {
                Ok((character, guild))
            }
        });
        match checked {
            Ok((character, guild)) => {
                let pool = (**pool).clone();
                let result = tasks.create_task(async move {
                    start(pool, guild as i32, character as i32).await.inspect_err(log).unwrap_or(Err(NOT_DONE))
                });
                openings.waiting.push((event.player, guild, result));
            },
            Err(error) => answer(event.player, GuildAck::Failure { error }),
        }
    }
    // Both replies have a text for one error only.
    for event in input.openings.read() {
        let Ok((client, player)) = players.get(event.player) else { continue };
        let election = member_vote(&mut queue, &visitors, event.player, None, event.input.key)
            .filter(|election| election.seats.contains(&player.character.id));
        match election.filter(|_| work.attempts.allow(player.user.id, now)) {
            Some(election) => {
                election.joined.insert(event.player);
                client.send(BallotReply::Success {
                    key: election.key,
                    remaining_ms: election.remaining_ms(now),
                    candidates: election.candidates(),
                });
            },
            None => client.send(BallotReply::Failure { error: NO_VOTE }),
        }
    }
    for event in input.votes.read() {
        let Ok((client, player)) = players.get(event.player) else { continue };
        let (character, place) = (player.character.id, event.input.candidate);
        let election = member_vote(&mut queue, &visitors, event.player, Some(event.input.npc), event.input.key)
            .filter(|election| election.joined.contains(&event.player))
            .filter(|election| election.seats.contains(&character) && usize::from(place) < election.seats.len());
        let Some(election) = election.filter(|_| work.attempts.allow(player.user.id, now)) else {
            client.send(VoteReply { result: GuildAck::Failure { error: NO_VOTE } });
            continue;
        };
        client.send(VoteReply { result: GuildAck::Success });
        if let Some(change) = election.vote(character, place) {
            election.tell(&election.joined, &players, change);
        }
    }
    finish(&mut queue, &players, &tasks, &pool, now);
}

/// The open vote with this key in the guild of the player.
fn member_vote<'a>(
    queue: &'a mut Queue,
    visitors: &Visitors,
    player: Entity,
    npc: Option<u32>,
    key: u32,
) -> Option<&'a mut Election> {
    let (.., guild) = visitors.check(player, npc).ok()?;
    queue
        .elections
        .get_mut(&guild)
        .filter(|election| election.key == key && election.closing.is_none() && election.knows(player))
}

fn begin(
    queue: &mut Queue,
    guild: u32,
    mut election: Election,
    players: &Query<(&Client, &Player)>,
    visitors: &Visitors,
    now: Duration,
) {
    // A client whose roster differs could miss a candidate.
    for (&entity, _) in visitors.directory.0.iter().filter(|(_, member)| member.0 == guild) {
        let current = queue
            .sheet(entity)
            .is_some_and(|sheet| sheet.guild == guild && election.same_people(sheet.people.keys()));
        if current && !queue.is_local(entity) {
            election.known.insert(entity);
        }
    }
    let started = ElectionChange::Started { key: election.key, kind: MASTER_VOTE, remaining_ms: election.remaining_ms(now) };
    election.tell(&election.known, players, started);
    queue.elections.insert(guild, election);
}

fn finish(
    queue: &mut Queue,
    players: &Query<(&Client, &Player)>,
    tasks: &TaskCreator,
    pool: &DbPool,
    now: Duration,
) {
    let mut ended: HashMap<u32, Verdict> = HashMap::new();
    for (&guild, election) in &mut queue.elections {
        election.known.retain(|entity| players.contains(*entity));
        election.joined.retain(|entity| players.contains(*entity));
        if let Some((member, result)) = &mut election.closing {
            let verdict = match result.try_recv() {
                Err(TryRecvError::Empty) => continue,
                Ok(true) => Verdict::Elected { member: *member },
                Ok(false) | Err(TryRecvError::Closed) => Verdict::Cancelled,
            };
            ended.insert(guild, verdict);
        } else if now >= election.ends_at {
            let Some(member) = election.winner() else {
                ended.insert(guild, Verdict::Cancelled);
                continue;
            };
            let pool = (**pool).clone();
            let crowned = async move { transfer(pool, guild as i32, member).await.inspect_err(log).unwrap_or(false) };
            election.closing = Some((member, tasks.create_task(crowned)));
        } else if now >= election.reminder {
            election.reminder = now + REMINDER;
            let remaining = ElectionChange::Remaining { key: election.key, remaining_ms: election.remaining_ms(now) };
            election.tell(&election.joined, players, remaining);
        }
    }
    for (guild, verdict) in ended {
        let Some(election) = queue.elections.remove(&guild) else { continue };
        election.tell(&election.known, players, ElectionChange::Ended { key: election.key, verdict });
        queue.sync(vec![guild as i32]);
    }
}

async fn start(pool: sqlx::PgPool, guild: i32, actor: i32) -> Result<Opened, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
    let opened = open(&mut tx, guild, actor).await?;
    if opened.is_ok() {
        tx.commit().await?;
    }
    Ok(opened)
}

async fn transfer(pool: sqlx::PgPool, guild: i32, winner: u32) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
    let stored = crown(&mut tx, guild, winner).await?;
    if stored {
        tx.commit().await?;
    }
    Ok(stored)
}

/// A failure counts as refused. The roster that follows shows what is stored.
fn log(error: &sqlx::Error) {
    tracing::error!(%error, "Guild election was not stored");
}

#[cfg(test)]
#[path = "election_tests.rs"]
mod tests;
