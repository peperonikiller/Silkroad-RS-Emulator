//! The vote for a new guild master. It lives in memory, so a restart ends it
//! without a result. Stored are the time of the last vote and a winner who
//! could not become master yet.
use super::rules::*;
use super::{Visitors, Work};
use crate::chat::guild::Queue;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_protocol::guild_events::*;
use silkroad_protocol::local_guild::GuildAck;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// From the question that the client shows before a member votes.
pub(super) const DURATION: Duration = Duration::from_secs(10 * 60);
/// SRO_GGW_GD_MANAGEMENT: "If the guild president doesn't connect to the game server for 45 days,
/// the guild can elect a new president".
const MASTER_AWAY_DAYS: i32 = 45;
/// The same text: who "recently connected to the server within 15 days" is a candidate.
const CANDIDATE_DAYS: i32 = 15;
/// The text of `NO_VOTE` (00CDAA35): "Voting rights suspended because you have not connected to the
/// server for last three days."
const VOTER_DAYS: i32 = 3;
/// "The member who gains 60% of votes will be elected".
const NEEDED_PERCENT: usize = 60;
/// Local choice. The client shows whole minutes.
const REMINDER: Duration = Duration::from_secs(60);
/// Until the next attempt to store a decided result.
const RETRY: Duration = Duration::from_secs(5);
/// Local choice. An older result does not count any more, for example after
/// the switch was off for a long time.
const RESUME_DAYS: i32 = 1;
/// The place of a candidate is one byte and `FF` means none.
const MAX_SEATS: usize = 200;

pub(in crate::chat) struct Election {
    key: u32,
    roll: Roll,
    votes: BTreeMap<u32, u8>,
    ends_at: Duration,
    reminder: Duration,
    /// Clients that were told the key. The others would crash on it.
    known: HashSet<Entity>,
    /// Clients that have the window with the candidates.
    joined: HashSet<Entity>,
    /// The vote is decided. It stays here until the new master is stored.
    closing: Option<Closing>,
}

struct Closing {
    member: u32,
    state: Transfer,
}

/// Who took part in the guild at the start of a vote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::chat) struct Roll {
    /// All members. When they change, the vote ends.
    pub(in crate::chat) people: Vec<u32>,
    /// The candidates in the order the clients get.
    pub(super) seats: Vec<u32>,
    pub(super) voters: Vec<u32>,
    /// The absent master. Coming back ends the vote.
    pub(super) master: Option<u32>,
}

#[cfg(test)]
impl Roll {
    /// Everybody is a candidate and may vote.
    pub(in crate::chat) fn of(people: &[u32]) -> Self {
        let people = people.to_vec();
        Self { seats: people.clone(), voters: people.clone(), people, master: None }
    }
}

enum Transfer {
    Running(Receiver<Crowned>),
    At(Duration),
}

impl Election {
    pub(in crate::chat) fn new(key: u32, roll: Roll, now: Duration) -> Self {
        Self {
            key,
            roll,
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
        let seats = self.roll.seats.iter().zip(0u8..);
        seats.map(|(&member, place)| Candidate { member, votes: self.count(place) }).collect()
    }

    /// `None` when the character may not vote or repeats the same vote.
    fn vote(&mut self, voter: u32, to: u8) -> Option<ElectionChange> {
        if !self.roll.voters.contains(&voter) || usize::from(to) >= self.roll.seats.len() {
            return None;
        }
        let from = self.votes.insert(voter, to).unwrap_or(NO_CANDIDATE);
        (from != to).then(|| ElectionChange::Voted { key: self.key, from, to, votes: self.count(to) })
    }

    /// Of the votes that were cast, so a tie elects nobody.
    fn winner(&self) -> Option<u32> {
        self.candidates()
            .into_iter()
            .find(|candidate| candidate.votes > 0 && usize::from(candidate.votes) * 100 >= self.votes.len() * NEEDED_PERCENT)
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
        people.len() == self.roll.people.len() && people.into_iter().all(|id| self.roll.people.contains(id))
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

type Opened = Result<Roll, u16>;

#[derive(Resource, Default)]
pub(super) struct Openings {
    key: u32,
    waiting: Vec<(Entity, u32, Receiver<Opened>)>,
    resume: Resume,
}

/// Checks that the master is away, stores the start and returns who takes part. `online` are the
/// characters in the game, whose last logout says nothing.
pub(super) async fn open(db: &mut PgConnection, guild: i32, actor: i32, online: &[i32]) -> Result<Opened, sqlx::Error> {
    super::lock_guilds(db).await?;
    // Nothing is known about a member without a date. Such a master counts as present.
    let members: Vec<(i32, bool, Option<i32>)> = sqlx::query_as(
        "SELECT m.character_id, m.grade = 3, CASE WHEN m.character_id = ANY($2) THEN 0
           ELSE floor(extract(epoch FROM now() - c.last_logout) / 86400)::int END
         FROM local_guild_member m JOIN characters c ON c.id = m.character_id
         WHERE m.guild_id = $1 ORDER BY m.grade DESC, c.charname",
    )
    .bind(guild)
    .bind(online)
    .fetch_all(&mut *db)
    .await?;
    if !members.iter().any(|(id, ..)| *id == actor) {
        return Ok(Err(DENIED));
    }
    let master = members.iter().find(|(_, master, _)| *master);
    if master.is_some_and(|(.., days)| days.is_none_or(|days| days < MASTER_AWAY_DAYS)) {
        return Ok(Err(NO_ELECTION));
    }
    let within = |limit: i32| {
        let recent = members.iter().filter(|(.., days)| days.is_some_and(|days| days < limit));
        recent.map(|(id, ..)| *id as u32).collect::<Vec<_>>()
    };
    let roll = Roll {
        people: members.iter().map(|(id, ..)| *id as u32).collect(),
        seats: within(CANDIDATE_DAYS),
        voters: within(VOTER_DAYS),
        master: master.map(|(id, ..)| *id as u32),
    };
    if !(1..=MAX_SEATS).contains(&roll.seats.len()) {
        return Ok(Err(NOT_DONE));
    }
    let started = sqlx::query(
        "INSERT INTO local_guild_election (guild_id) VALUES ($1)
         ON CONFLICT (guild_id) DO UPDATE SET started_at = now(), winner = NULL
         WHERE local_guild_election.winner IS NULL",
    )
    .bind(guild)
    .execute(db)
    .await?;
    Ok(if started.rows_affected() == 1 {
        Ok(roll)
    } else {
        Err(NO_ELECTION)
    })
}

/// What became of a decided vote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Crowned {
    Done,
    /// The old or the new master still holds the guild storage open.
    Waiting,
    /// The winner has left or is being deleted.
    Refused,
}

/// Makes the winner the master, or stores who won until that is possible. The
/// old one becomes a plain member, as after a transfer at the guild manager.
/// Asking to delete the old master's character does not stop it, which is why
/// this does not use the guild command. Every result may be committed, and
/// repeating the call is safe.
pub(super) async fn crown(db: &mut PgConnection, guild: i32, winner: u32) -> Result<Crowned, sqlx::Error> {
    super::lock_guilds(db).await?;
    let winner = winner as i32;
    let grade: Option<i16> = sqlx::query_scalar(
        "SELECT m.grade FROM local_guild_member m JOIN characters c ON c.id = m.character_id
         WHERE m.guild_id = $1 AND m.character_id = $2 AND c.deletion_end IS NULL",
    )
    .bind(guild)
    .bind(winner)
    .fetch_optional(&mut *db)
    .await?;
    let in_use: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM local_guild_storage s
           JOIN local_guild_member m ON m.guild_id = s.guild_id AND m.character_id = s.holder
           WHERE s.guild_id = $1 AND s.held_until > now() AND (m.grade = 3 OR m.character_id = $2))",
    )
    .bind(guild)
    .bind(winner)
    .fetch_one(&mut *db)
    .await?;
    let crowned = match grade {
        None => Crowned::Refused,
        Some(3) => Crowned::Done,
        Some(_) if in_use => Crowned::Waiting,
        Some(_) => {
            for change in [
                "DELETE FROM local_guild_invite WHERE sender IN
                   (SELECT character_id FROM local_guild_member WHERE guild_id = $1 AND grade = 3 AND character_id <> $2)",
                "UPDATE local_guild_member SET grade = 1, rights = 0 WHERE guild_id = $1 AND grade = 3 AND character_id <> $2",
                "UPDATE local_guild_member SET grade = 3, rights = 31 WHERE guild_id = $1 AND character_id = $2",
            ] {
                sqlx::query(change).bind(guild).bind(winner).execute(&mut *db).await?;
            }
            Crowned::Done
        },
    };
    sqlx::query("UPDATE local_guild_election SET winner = $2 WHERE guild_id = $1")
        .bind(guild)
        .bind((crowned == Crowned::Waiting).then_some(winner))
        .execute(db)
        .await?;
    Ok(crowned)
}

/// A decided vote that a restart interrupted: guild, winner and members.
type Decided = (i32, i32, Vec<i32>);

pub(super) async fn decided(db: &mut PgConnection) -> Result<Vec<Decided>, sqlx::Error> {
    sqlx::query("UPDATE local_guild_election SET winner = NULL WHERE winner IS NOT NULL AND started_at < now() - make_interval(days => $1)")
        .bind(RESUME_DAYS)
        .execute(&mut *db)
        .await?;
    sqlx::query_as(
        "SELECT e.guild_id, e.winner, array_agg(m.character_id) FROM local_guild_election e
         JOIN local_guild_member m ON m.guild_id = e.guild_id
         WHERE e.winner IS NOT NULL GROUP BY e.guild_id, e.winner",
    )
    .fetch_all(db)
    .await
}

/// Reads the decided votes once after the start.
enum Resume {
    At(Duration),
    Reading(Receiver<Option<Vec<Decided>>>),
    Finished,
}

impl Default for Resume {
    fn default() -> Self {
        Self::At(Duration::ZERO)
    }
}

impl Openings {
    fn resume(&mut self, queue: &mut Queue, tasks: &TaskCreator, pool: &DbPool, now: Duration) {
        let read = match &mut self.resume {
            Resume::Finished => return,
            Resume::At(time) if now < *time => return,
            Resume::At(_) => {
                let pool = (**pool).clone();
                let read = async move { decided(&mut *pool.acquire().await?).await };
                let result = tasks.create_task(async move { read.await.inspect_err(log).ok() });
                self.resume = Resume::Reading(result);
                return;
            },
            Resume::Reading(result) => match result.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Closed) => None,
                Ok(read) => read,
            },
        };
        let Some(votes) = read else {
            self.resume = Resume::At(now + RETRY);
            return;
        };
        self.resume = Resume::Finished;
        for (guild, winner, members) in votes {
            self.key += 1;
            let roll = Roll { people: members.into_iter().map(|id| id as u32).collect(), ..default() };
            let mut election = Election::new(self.key, roll, now);
            election.ends_at = now;
            election.closing = Some(Closing { member: winner as u32, state: Transfer::At(now) });
            queue.elections.entry(guild as u32).or_insert(election);
        }
    }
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
            Ok(roll) => {
                openings.key += 1;
                let election = Election::new(openings.key, roll, now);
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
                let online: Vec<_> = players.iter().map(|(_, player)| player.character.id as i32).collect();
                let result = tasks.create_task(async move {
                    start(pool, guild as i32, character as i32, &online).await.inspect_err(log).unwrap_or(Err(NOT_DONE))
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
            .filter(|election| election.roll.voters.contains(&player.character.id));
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
            .filter(|election| election.roll.voters.contains(&character) && usize::from(place) < election.roll.seats.len());
        let Some(election) = election.filter(|_| work.attempts.allow(player.user.id, now)) else {
            client.send(VoteReply { result: GuildAck::Failure { error: NO_VOTE } });
            continue;
        };
        client.send(VoteReply { result: GuildAck::Success });
        if let Some(change) = election.vote(character, place) {
            election.tell(&election.joined, &players, change);
        }
    }
    openings.resume(&mut queue, &tasks, &pool, now);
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
        if let Some(Closing { member, state }) = &mut election.closing {
            match state {
                Transfer::At(time) if now < *time => {},
                Transfer::At(_) => {
                    let task = transfer((**pool).clone(), guild as i32, *member);
                    *state = Transfer::Running(tasks.create_task(task));
                },
                Transfer::Running(result) => match result.try_recv() {
                    Err(TryRecvError::Empty) => {},
                    Ok(Crowned::Done) => {
                        ended.insert(guild, Verdict::Elected { member: *member });
                    },
                    Ok(Crowned::Refused) => {
                        ended.insert(guild, Verdict::Cancelled);
                    },
                    Ok(Crowned::Waiting) | Err(TryRecvError::Closed) => *state = Transfer::At(now + RETRY),
                },
            }
        } else if election.roll.master.is_some_and(|id| players.iter().any(|(_, player)| player.character.id == id)) {
            ended.insert(guild, Verdict::Cancelled);
        } else if now >= election.ends_at {
            let Some(member) = election.winner() else {
                ended.insert(guild, Verdict::Cancelled);
                continue;
            };
            let task = transfer((**pool).clone(), guild as i32, member);
            election.closing = Some(Closing { member, state: Transfer::Running(tasks.create_task(task)) });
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

async fn start(pool: sqlx::PgPool, guild: i32, actor: i32, online: &[i32]) -> Result<Opened, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
    let opened = open(&mut tx, guild, actor, online).await?;
    if opened.is_ok() {
        tx.commit().await?;
    }
    Ok(opened)
}

/// An error leaves open what is stored, so the caller has to try again.
async fn transfer(pool: sqlx::PgPool, guild: i32, winner: u32) -> Crowned {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let crowned = crown(&mut tx, guild, winner).await?;
        tx.commit().await?;
        Ok(crowned)
    };
    attempt.await.inspect_err(log).unwrap_or(Crowned::Waiting)
}

fn log(error: &sqlx::Error) {
    tracing::error!(%error, "Guild election was not stored");
}

#[cfg(test)]
#[path = "election_tests.rs"]
mod tests;
