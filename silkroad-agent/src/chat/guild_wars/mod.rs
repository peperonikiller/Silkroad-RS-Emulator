//! Guild wars, switch `guild-wars`. One master asks, the other one agrees, and
//! then the members of both guilds may fight each other until time, points or a
//! master ends the war. Nothing is at stake and nobody loses items or EXP.
mod stale;
mod store;

use super::guild::{Directory, Queue};
use super::guild_extras::{rules::*, Prompts, Visitors, PROMPT_TIMEOUT};
use super::limits::Throttle;
use crate::comp::exp::Leveled;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::event::EntityDeath;
use crate::ext::DbPool;
use crate::game::contest::{ContestKind, Contests, Side};
use crate::game::prompts::{Owner, Reply};
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use silkroad_protocol::guild_war::*;
use silkroad_protocol::local_guild::{GuildAck, GuildChange};
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};
use store::{Agreement, Begun, Members, Score, Stored};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const MASTER_AWAY: u16 = 0x4c3b;
const OWN_LIMIT: u16 = 0x4c3e;
const TARGET_LIMIT: u16 = 0x4c3f;
const ALLY: u16 = 0x4c41;

/// Local choice. The client has texts for a limit but no number.
const MAX_WARS: usize = 3;
/// Local choice: what a victim is worth for each of its levels.
const POINTS_PER_LEVEL: u32 = 10;
/// The client says "one minute" for kind 1Ah of 38F5.
const CLOSING: Duration = Duration::from_secs(60);
const MAX_POINTS: u32 = 1_000_000_000;
/// Before the database is asked again after an error.
const RETRY: Duration = Duration::from_secs(5);
/// How often the server looks whether both guilds still exist.
const INSPECTION: Duration = Duration::from_secs(60);
/// Rule of the owner. The client also offers a war without an end.
const LONGEST: u32 = 30 * 24 * 60 * 60;
const LONGEST_NOTICE: &str = "This guild war ends after 30 days at the latest.";
const NO_STAKE: &str = "Guild wars have no gold at stake here. Enter 0 as compensation.";

/// A question on the screen of a guild master.
pub(crate) struct Offer {
    asker: Entity,
    guilds: [u32; 2],
    name: String,
    terms: WarTerms,
    expires_at: Duration,
}

#[derive(Debug)]
struct War {
    id: u32,
    guilds: [u32; 2],
    names: [String; 2],
    victory: u8,
    points: [u32; 2],
    ends_at: Duration,
    /// The same end by the clock of this machine. The game time stands still
    /// while the machine sleeps and falls behind in long frames.
    deadline: SystemTime,
    /// Set during the last minute, with the winner if a master gave up.
    closing: Option<(Duration, Option<u32>)>,
    /// The winner, 0 for a draw. Stays here until it is stored.
    over: Option<u32>,
    unsaved: bool,
    members: Members,
}

impl War {
    fn new(stored: Stored, now: Duration) -> Self {
        let Stored { id, guilds, names, victory, points, left, members } = stored;
        let ends_at = now + Duration::from_secs(left);
        let deadline = SystemTime::now() + Duration::from_secs(left);
        let (closing, over, unsaved) = (None, None, false);
        War { id, guilds, names, victory, points, ends_at, deadline, closing, over, unsaved, members }
    }

    fn side(&self, guild: u32) -> Option<usize> {
        self.guilds.iter().position(|own| *own == guild)
    }

    fn leader(&self) -> u32 {
        match self.points[0].cmp(&self.points[1]) {
            std::cmp::Ordering::Greater => self.guilds[0],
            std::cmp::Ordering::Less => self.guilds[1],
            std::cmp::Ordering::Equal => 0,
        }
    }

    fn entry(&self, side: usize, now: Duration) -> WarEntry {
        // 0 seconds would look like a war that is over.
        let left = |end: Duration| (end.saturating_sub(now).as_secs() as u32).max(1);
        let ends_at = self.closing.map_or(self.ends_at, |closing| closing.0);
        let war = WarDefinition {
            id: self.id,
            remaining_secs: left(ends_at),
            victory: self.victory,
            gold: 0,
            guilds: self.guilds,
            points: self.points,
        };
        WarEntry { war, enemy: self.names[1 - side].clone() }
    }

    /// Brings the end forward if the game time fell behind by a second or more.
    fn catch_up(&mut self, now: Duration, clock: SystemTime) {
        let end = now + self.deadline.duration_since(clock).unwrap_or_default();
        if end + Duration::from_secs(1) <= self.ends_at {
            self.ends_at = end;
        }
    }

    fn end(&mut self, winner: u32) {
        (self.over, self.unsaved) = (Some(winner), true);
    }
}

type Pending<T> = Receiver<Result<T, sqlx::Error>>;

#[derive(Resource)]
pub(crate) struct Wars {
    open: Vec<War>,
    /// The stored wars are known. Nothing starts before.
    loaded: bool,
    /// Questions of this frame on their way into the directory.
    asked: Vec<(Entity, Offer)>,
    loading: Option<Pending<Vec<Stored>>>,
    beginning: Vec<(Entity, [String; 2], Agreement, Receiver<Begun>)>,
    saving: Option<(Vec<Score>, Pending<()>)>,
    /// The guilds that were asked for, and those that exist.
    inspection: Option<(Vec<i32>, Pending<Vec<i32>>)>,
    inspect_at: Duration,
    retry_at: Duration,
    /// The wars that each client was told about. Without an entry the client
    /// has no roster yet and would crash on any war message.
    known: HashMap<Entity, (u32, HashSet<u32>)>,
    /// War and guild of everybody who may fight.
    fighters: HashMap<Entity, Vec<(u32, u32)>>,
    attempts: Throttle,
}

impl Default for Wars {
    fn default() -> Self {
        Wars {
            open: Vec::new(),
            loaded: false,
            asked: Vec::new(),
            loading: None,
            beginning: Vec::new(),
            saving: None,
            inspection: None,
            inspect_at: Duration::ZERO,
            retry_at: Duration::ZERO,
            known: HashMap::new(),
            fighters: HashMap::new(),
            attempts: Throttle::new(3, Duration::from_secs(5)),
        }
    }
}

impl Wars {
    fn running(&self) -> impl Iterator<Item = &War> {
        self.open.iter().filter(|war| war.over.is_none())
    }

    /// Pairs at war or about to be.
    fn pairs(&self) -> HashSet<(u32, u32)> {
        let beginning = self.beginning.iter().map(|(_, _, agreement, _)| agreement.guilds);
        self.running().map(|war| war.guilds).chain(beginning).map(|[a, b]| (a, b)).collect()
    }

    /// Why these two guilds cannot start a war now.
    fn hindrance(&self, [own, other]: [u32; 2]) -> Option<u16> {
        let pairs = self.pairs();
        let count = |guild| pairs.iter().filter(|(a, b)| *a == guild || *b == guild).count();
        if !self.loaded {
            Some(BUSY)
        } else if pairs.contains(&(own, other)) || pairs.contains(&(other, own)) {
            Some(HOSTILE)
        } else if count(own) >= MAX_WARS {
            Some(OWN_LIMIT)
        } else if count(other) >= MAX_WARS {
            Some(TARGET_LIMIT)
        } else {
            None
        }
    }
}

/// Seconds of a war, and whether the limit made it shorter than the terms say.
fn lasting(period: u32) -> (u32, bool) {
    let asked = period_seconds(period).unwrap_or(u32::MAX);
    (asked.min(LONGEST), asked > LONGEST)
}

fn enabled(config: Res<GameConfig>) -> bool {
    config.systems.guild_wars
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Wars>()
        .init_resource::<stale::Unanswered>()
        .add_message::<EntityDeath>()
        .add_message::<PlayerInputEvent<WarRequest>>()
        .add_message::<PlayerInputEvent<WarEndRequest>>()
        .add_message::<PlayerInputEvent<WarRewardRequest>>()
        .add_message::<PlayerInputEvent<WarRewardQuestion>>()
        .add_systems(
            Update,
            (settle, stale::watch, answers, declare, open_questions, surrender, rewards, kills, clock, publish, contests)
                .chain()
                .after(super::guild::handle)
                .run_if(enabled),
        );
}

fn send(clients: &Query<&Client>, player: Entity, error: Option<u16>) {
    if let Ok(client) = clients.get(player) {
        let result = error.map_or(GuildAck::Success, |error| GuildAck::Failure { error });
        client.send(WarReply { result });
    }
}

/// The guild that this player leads.
fn leads(directory: &Directory, queue: &Queue, player: Entity) -> Option<u32> {
    directory.0.get(&player).map(|guild| guild.0).filter(|_| queue.is_master(player))
}

/// Takes the results of the database and starts the next piece of work.
fn settle(
    mut wars: ResMut<Wars>,
    mut queue: ResMut<Queue>,
    directory: Res<Directory>,
    clients: Query<&Client>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time>,
) {
    let (now, wars) = (time.elapsed(), &mut *wars);
    // A new roster has just removed the wars from these clients, and the others
    // left the guild or are loading. None of them may hear of a war until
    // `publish` sent the list.
    wars.known.retain(|entity, (guild, _)| {
        queue.sheet(*entity).is_some()
            && !queue.rosters.contains(entity)
            && directory.0.get(entity).is_some_and(|own| own.0 == *guild)
    });
    if let Some(mut loading) = wars.loading.take() {
        match loading.try_recv() {
            Err(TryRecvError::Empty) => wars.loading = Some(loading),
            Ok(Ok(stored)) => {
                wars.loaded = true;
                for war in stored {
                    if !wars.open.iter().any(|known| known.id == war.id) {
                        wars.open.push(War::new(war, now));
                    }
                }
            },
            error => {
                tracing::error!(?error, "Guild wars were not read");
                wars.retry_at = now + RETRY;
            },
        }
    }
    for i in (0..wars.beginning.len()).rev() {
        let begun = match wars.beginning[i].3.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Begun::Unknown,
            Ok(begun) => begun,
        };
        let (asker, names, agreement, _) = wars.beginning.swap_remove(i);
        match begun {
            Begun::Stored(id) => {
                tracing::info!(id, guilds = ?agreement.guilds, "Guild war started");
                let Agreement { guilds, victory, seconds, .. } = agreement;
                let left = seconds.into();
                if !wars.open.iter().any(|war| war.id == id) {
                    let (points, members) = default();
                    wars.open.push(War::new(Stored { id, guilds, names, victory, points, left, members }, now));
                }
                // A client without a roster gets one, and the war with it.
                queue.sync(guilds.map(|guild| guild as i32).into());
            },
            Begun::Refused(error) => send(&clients, asker, Some(error)),
            // The table can tell whether it was stored.
            Begun::Unknown => wars.loaded = false,
        }
    }
    if let Some((scores, mut saving)) = wars.saving.take() {
        match saving.try_recv() {
            Err(TryRecvError::Empty) => wars.saving = Some((scores, saving)),
            Ok(Ok(())) => {
                wars.open.retain(|war| !scores.iter().any(|score| score.id == war.id && score.over.is_some()));
            },
            error => {
                tracing::error!(?error, "Guild war scores were not stored");
                for war in &mut wars.open {
                    war.unsaved |= scores.iter().any(|score| score.id == war.id);
                }
                wars.retry_at = now + RETRY;
            },
        }
    }
    if let Some((asked, mut inspection)) = wars.inspection.take() {
        match inspection.try_recv() {
            Err(TryRecvError::Empty) => wars.inspection = Some((asked, inspection)),
            Ok(Ok(found)) => {
                for war in wars.open.iter_mut().filter(|war| war.over.is_none()) {
                    let stands = war.guilds.map(|guild| {
                        // A war that began meanwhile is judged next time.
                        let guild = guild as i32;
                        found.contains(&guild) || !asked.contains(&guild)
                    });
                    match stands {
                        [true, true] => {},
                        [true, false] => war.end(war.guilds[0]),
                        [false, true] => war.end(war.guilds[1]),
                        [false, false] => war.end(0),
                    }
                }
            },
            error => tracing::error!(?error, "The guilds at war were not checked"),
        }
    }
    if now < wars.retry_at {
        return;
    }
    // A war that ends while the table is read would come back.
    let ending = wars.saving.is_some() || wars.open.iter().any(|war| war.unsaved);
    if !wars.loaded && wars.loading.is_none() && !ending {
        wars.loading = Some(tasks.create_task(store::open((**pool).clone())));
    }
    if wars.saving.is_none() && wars.loading.is_none() && wars.open.iter().any(|war| war.unsaved) {
        let unsaved = wars.open.iter_mut().filter_map(|war| std::mem::take(&mut war.unsaved).then_some(war));
        let score =
            |war: &mut War| Score { id: war.id, points: war.points, over: war.over, members: war.members.clone() };
        let scores: Vec<_> = unsaved.map(score).collect();
        wars.saving = Some((scores.clone(), tasks.create_task(store::save((**pool).clone(), scores))));
    }
    if wars.inspection.is_none() && now >= wars.inspect_at && wars.running().next().is_some() {
        wars.inspect_at = now + INSPECTION;
        let guilds: Vec<_> = wars.running().flat_map(|war| war.guilds).map(|guild| guild as i32).collect();
        wars.inspection = Some((guilds.clone(), tasks.create_task(store::existing((**pool).clone(), guilds))));
    }
}

fn refused(clients: &Query<&Client>, player: Entity, answer: WarRefusal) {
    if let Ok(client) = clients.get(player) {
        client.send(GuildChange::WarRefused { answer });
    }
}

fn answers(
    mut replies: MessageReader<Reply>,
    mut wars: ResMut<Wars>,
    mut directory: ResMut<Directory>,
    queue: Res<Queue>,
    players: Query<&Player>,
    clients: Query<&Client>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time>,
) {
    for reply in replies.read().filter(|reply| reply.owner == Owner::Guild) {
        let Some(offer) = directory.4.remove(&reply.player) else { continue };
        if !matches!(reply.input, InvitationAnswer::Accept { answer: 1 }) {
            refused(&clients, offer.asker, WarRefusal::Refused { guild: offer.name });
            continue;
        }
        // Everything can have changed while the question was open.
        let leaders = [offer.asker, reply.player].map(|player| leads(&directory, &queue, player));
        let masters = [offer.asker, reply.player].map(|player| players.get(player).map(|player| player.character.id));
        let ([Ok(asker), Ok(other)], true) = (masters, leaders == offer.guilds.map(Some)) else {
            send(&clients, offer.asker, Some(NOT_DONE));
            continue;
        };
        if let Some(error) = wars.hindrance(offer.guilds) {
            send(&clients, offer.asker, Some(error));
            continue;
        }
        let seconds = lasting(offer.terms.period).0;
        let masters = [asker, other];
        let agreement = Agreement { guilds: offer.guilds, masters, victory: offer.terms.victory, seconds };
        let names = [offer.asker, reply.player].map(|player| directory.0[&player].1.clone());
        let result = tasks.create_task(store::begin((**pool).clone(), agreement));
        wars.beginning.push((offer.asker, names, agreement, result));
    }
    let now = time.elapsed();
    directory.4.retain(|player, offer| {
        let open = now < offer.expires_at && players.contains(*player);
        if !open {
            refused(&clients, offer.asker, WarRefusal::NoAnswer { guild: offer.name.clone() });
        }
        open
    });
}

/// 7110. The client closes its window by itself, so B110 only confirms that
/// the other master was asked.
fn declare(
    mut requests: MessageReader<PlayerInputEvent<WarRequest>>,
    mut wars: ResMut<Wars>,
    directory: Res<Directory>,
    queue: Res<Queue>,
    visitors: Visitors,
    prompts: Prompts,
    unanswered: Res<stale::Unanswered>,
    models: Query<&GameEntity>,
    clients: Query<&Client>,
) {
    let now = visitors.time.elapsed();
    for event in requests.read() {
        let WarRequest { guild: name, terms } = &event.input;
        let checked = (|| {
            let (account, _, guild) = visitors.check(event.player, None)?;
            leads(&directory, &queue, event.player).ok_or(DENIED)?;
            let valid = terms.period == UNLIMITED || period_seconds(terms.period).is_some_and(|seconds| seconds > 0);
            if terms.kind != 0 || !valid || usize::from(terms.victory) >= VICTORY_POINTS.len() || terms.gold != 0 {
                return Err(NOT_DONE);
            }
            let named = |(_, own): &(&Entity, &(u32, String))| own.1.eq_ignore_ascii_case(name);
            // Names are unique, so all of these are in one guild.
            let other = directory.0.iter().find(named).ok_or(NO_GUILD)?.1 .0;
            if other == guild {
                return Err(NO_GUILD);
            }
            let sheet = queue.sheet(event.player).and_then(|sheet| sheet.alliance.as_ref());
            if sheet.is_some_and(|alliance| alliance.guilds.iter().any(|ally| ally.id == other)) {
                return Err(ALLY);
            }
            wars.hindrance([guild, other]).map_or(Ok(()), Err)?;
            let members = directory.0.iter().filter(|(_, own)| own.0 == other).map(|(entity, _)| *entity);
            let master = members.into_iter().find(|entity| queue.is_master(*entity)).ok_or(MASTER_AWAY)?;
            let pending = |offer: &Offer| offer.asker == event.player || offer.guilds.contains(&guild);
            if visitors.check(master, None).is_err()
                || queue.is_local(master)
                || prompts.open(&directory, master)
                || unanswered.blocks(master, now)
                || directory.4.values().any(pending)
                || wars.asked.iter().any(|(asked, offer)| *asked == master || pending(offer))
                || !wars.attempts.allow(account, now)
            {
                return Err(BUSY);
            }
            Ok((master, [guild, other]))
        })();
        let (master, guilds) = match checked {
            Ok(found) => found,
            Err(error) => {
                send(&clients, event.player, Some(error));
                if let (Ok(client), true) = (clients.get(event.player), error == NOT_DONE && terms.gold != 0) {
                    client.send(ChatUpdate::new(ChatSource::Notice, NO_STAKE.into()));
                }
                continue;
            },
        };
        let (Ok(client), Ok(model)) = (clients.get(master), models.get(event.player)) else { continue };
        let own = directory.0[&event.player].1.clone();
        client.send(PartyInvitation::War { uid: model.unique_id, guild: own, terms: *terms });
        send(&clients, event.player, None);
        if lasting(terms.period).1 {
            for client in clients.iter_many([event.player, master]) {
                client.send(ChatUpdate::new(ChatSource::Notice, LONGEST_NOTICE.into()));
            }
        }
        let name = directory.0[&master].1.clone();
        let expires_at = now + PROMPT_TIMEOUT;
        wars.asked.push((master, Offer { asker: event.player, guilds, name, terms: *terms, expires_at }));
    }
}

fn open_questions(mut wars: ResMut<Wars>, mut directory: ResMut<Directory>) {
    directory.4.extend(wars.asked.drain(..));
}

/// 7112. Either master can give up. The other guild wins a minute later.
fn surrender(
    mut requests: MessageReader<PlayerInputEvent<WarEndRequest>>,
    mut wars: ResMut<Wars>,
    directory: Res<Directory>,
    queue: Res<Queue>,
    visitors: Visitors,
    clients: Query<&Client>,
) {
    let now = visitors.time.elapsed();
    for event in requests.read() {
        let wars = &mut *wars;
        let checked = (|| {
            let (_, _, guild) = visitors.check(event.player, None)?;
            leads(&directory, &queue, event.player).ok_or(DENIED)?;
            let war = wars.open.iter_mut().find(|war| war.id == event.input.war && war.over.is_none());
            let (war, side) = war.and_then(|war| war.side(guild).map(|side| (war, side))).ok_or(NOT_DONE)?;
            if war.closing.is_some() {
                return Err(BUSY);
            }
            let end = war.ends_at.min(now + CLOSING);
            war.closing = Some((end, Some(war.guilds[1 - side])));
            Ok(war.id)
        })();
        if let Ok(client) = clients.get(event.player) {
            let result = checked.map_or_else(|error| GuildAck::Failure { error }, |_| GuildAck::Success);
            client.send(WarEndReply { result });
        }
        if let Ok(id) = checked {
            tell(&wars.known, id, &clients, |_| Some(GuildChange::WarClosing { war: id }));
        }
    }
}

/// Sends to every client that knows this war. The closure gets its guild.
fn tell(
    known: &HashMap<Entity, (u32, HashSet<u32>)>,
    war: u32,
    clients: &Query<&Client>,
    change: impl Fn((Entity, u32)) -> Option<GuildChange>,
) {
    for (&entity, (guild, _)) in known.iter().filter(|(_, (_, wars))| wars.contains(&war)) {
        if let (Ok(client), Some(change)) = (clients.get(entity), change((entity, *guild))) {
            client.send(change);
        }
    }
}

/// 7113 and 7114. Nothing is at stake, so there is never a compensation.
fn rewards(
    mut questions: MessageReader<PlayerInputEvent<WarRewardQuestion>>,
    mut requests: MessageReader<PlayerInputEvent<WarRewardRequest>>,
    directory: Res<Directory>,
    queue: Res<Queue>,
    visitors: Visitors,
    clients: Query<&Client>,
) {
    let refusal = |player: Entity, npc: u32| match visitors.check(player, Some(npc)) {
        Err(error) => error,
        Ok(_) if leads(&directory, &queue, player).is_none() => DENIED,
        Ok(_) => NO_WAR_REWARD,
    };
    for event in questions.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(WarRewardAnswer::Failure { error: refusal(event.player, event.input.npc) });
        }
    }
    for event in requests.read() {
        if let Ok(client) = clients.get(event.player) {
            let error = refusal(event.player, event.input.npc);
            client.send(WarRewardReply { result: GuildAck::Failure { error } });
        }
    }
}

fn kills(
    mut deaths: MessageReader<EntityDeath>,
    mut wars: ResMut<Wars>,
    queue: Res<Queue>,
    fallen: Query<(&Player, &Leveled, Option<&Contests>)>,
    clients: Query<&Client>,
) {
    for death in deaths.read() {
        let Some(killer) = death.killer.as_ref().map(|killer| killer.0) else { continue };
        let victim = death.died.0;
        let (Ok((scorer, _, a)), Ok((loser, level, b))) = (fallen.get(killer), fallen.get(victim)) else { continue };
        // Somebody who falls in a fortress war falls for the fortress.
        if a.zip(b).is_some_and(|(a, b)| a.opposes_in(ContestKind::Fortress, b)) {
            continue;
        }
        let Wars { open, known, fighters, .. } = &mut *wars;
        let (Some(own), Some(other)) = (fighters.get(&killer), fighters.get(&victim)) else { continue };
        // Two guilds have one war at most.
        let shared = own.iter().find(|(war, guild)| other.iter().any(|(same, enemy)| same == war && enemy != guild));
        let Some(&(id, guild)) = shared else { continue };
        let Some(war) = open.iter_mut().find(|war| war.id == id && war.over.is_none()) else { continue };
        let Some(side) = war.side(guild) else { continue };
        let points = u32::from(level.current_level()) * POINTS_PER_LEVEL;
        war.points[side] = (war.points[side] + points).min(MAX_POINTS);
        // The client counts the same from the message below (00EACBF0).
        let killer = war.members.entry((guild, scorer.character.id)).or_default();
        (killer.points, killer.kills) = ((killer.points + points).min(MAX_POINTS), killer.kills + 1);
        war.members.entry((war.guilds[1 - side], loser.character.id)).or_default().deaths += 1;
        war.unsaved = true;
        tell(known, id, &clients, |(entity, viewer)| {
            let (scorer, member, name) = if viewer == guild {
                (WarScorer::Own, scorer.character.id, &loser.character.name)
            } else {
                (WarScorer::Enemy, loser.character.id, &scorer.character.name)
            };
            // The client looks the member up in its roster without a check.
            let change = GuildChange::WarKill { scorer, war: id, points, member, name: name.clone() };
            queue.lists(entity, member).then_some(change)
        });
        let goal = VICTORY_POINTS[usize::from(war.victory)];
        if goal > 0 && war.points[side] >= goal {
            war.end(guild);
        }
    }
}

fn clock(mut wars: ResMut<Wars>, clients: Query<&Client>, time: Res<Time>) {
    let now = time.elapsed();
    let Wars { open, known, .. } = &mut *wars;
    let clock = SystemTime::now();
    for war in open.iter_mut().filter(|war| war.over.is_none()) {
        war.catch_up(now, clock);
        match war.closing {
            Some((end, winner)) if now >= end => war.end(winner.unwrap_or_else(|| war.leader())),
            // The time ran out while the server was off.
            None if war.ends_at <= now => war.end(war.leader()),
            None if war.ends_at <= now + CLOSING => {
                war.closing = Some((war.ends_at, None));
                let id = war.id;
                tell(known, id, &clients, |_| Some(GuildChange::WarClosing { war: id }));
            },
            _ => {},
        }
    }
}

/// Brings every client to the present list of wars.
fn publish(
    mut wars: ResMut<Wars>,
    mut queue: ResMut<Queue>,
    directory: Res<Directory>,
    clients: Query<&Client>,
    time: Res<Time>,
) {
    let now = time.elapsed();
    let Wars { open, known, .. } = &mut *wars;
    for war in open.iter_mut().filter(|war| war.over.is_none()) {
        for side in [0, 1] {
            let guild = war.guilds[side];
            let Some((_, name)) = directory.0.values().find(|own| own.0 == guild && !own.1.is_empty()) else { continue };
            if *name != war.names[side] {
                war.names[side].clone_from(name);
                let change = GuildChange::WarRenamed { guild, name: name.clone() };
                tell(known, war.id, &clients, |(_, viewer)| (viewer != guild).then(|| change.clone()));
            }
        }
    }
    for entity in std::mem::take(&mut queue.rosters) {
        let (Some((guild, _)), Ok(client)) = (directory.0.get(&entity), clients.get(entity)) else { continue };
        let running = open.iter().filter(|war| war.over.is_none());
        let listed: Vec<_> = running.filter_map(|war| Some(war.entry(war.side(*guild)?, now))).collect();
        known.insert(entity, (*guild, listed.iter().map(|entry| entry.war.id).collect()));
        if !listed.is_empty() {
            client.send(WarList { wars: listed });
        }
    }
    for (entity, (guild, shown)) in known {
        let Ok(client) = clients.get(*entity) else { continue };
        for war in open.iter() {
            let Some(side) = war.side(*guild) else { continue };
            match war.over {
                Some(winner) if shown.remove(&war.id) => client.send(GuildChange::WarOver { war: war.id, winner }),
                None if shown.insert(war.id) => {
                    let mut entry = war.entry(side, now);
                    // 00EAD380 asserts this. The score of a war that was found
                    // after a restart follows with the next roster.
                    entry.war.points = [0; 2];
                    client.send(GuildChange::WarStarted { entry });
                },
                _ => {},
            }
        }
    }
    queue.hostile = wars.pairs();
}

/// Puts the members of guilds at war on their sides. A job outfit hides the
/// guild, so nobody fights for it in one.
fn contests(
    mut wars: ResMut<Wars>,
    directory: Res<Directory>,
    dress: crate::game::jobs::Sides,
    mut players: Query<(Entity, &Player, &mut Contests)>,
) {
    let mut fighters = HashMap::new();
    for (entity, player, _) in &players {
        let Some((guild, _)) = directory.0.get(&entity) else { continue };
        let sides: Vec<_> =
            wars.running().filter(|war| war.side(*guild).is_some()).map(|war| (war.id, *guild)).collect();
        if !sides.is_empty() && player.character.state == SpawningState::Finished && !dress.dressed(entity) {
            fighters.insert(entity, sides);
        }
    }
    let changed = wars.fighters.keys().chain(fighters.keys()).filter(|e| wars.fighters.get(*e) != fighters.get(*e));
    for entity in changed.copied().collect::<HashSet<_>>() {
        let Ok((_, _, mut contests)) = players.get_mut(entity) else { continue };
        contests.leave_all(ContestKind::GuildWar);
        for &(war, guild) in fighters.get(&entity).into_iter().flatten() {
            contests.join(Side { kind: ContestKind::GuildWar, id: war.into(), side: guild.into() });
        }
    }
    wars.fighters = fighters;
}

#[cfg(test)]
mod tests;
