//! The course of a war: its clock, the seal, the conquest, who is inside and
//! who has to leave. `campaign` stores what must survive a restart.
use super::campaign;
use super::catalog::{self, Fortress};
use super::ranks::Score;
use super::structures::{self, Kind, Seal, Structure, DEFENDERS};
use super::upgrades::Remains;
use super::{guards, Fortresses, Greeted, Holding, Snapshot};
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::chat::guild::Directory;
use crate::comp::damage::DamageReceiver;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::{FortressConfig, GameConfig};
use crate::ext::{DbPool, EntityIdPool, Navmesh};
use crate::game::contest::{ContestKind, Contests, Side};
use crate::game::events::schedule::{self, Opening};
use crate::game::jobs::side_of;
use crate::game::recovery::{start_teleport, Recovery, ReturnPointSave};
#[cfg(not(test))]
use crate::game::recovery::{gate_position, player_return_point};
use crate::game::revival::{Restore, RevivalEffect};
use crate::game::titles::{catalog::Deed, Achieved};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use bevy::prelude::*;
use chrono::{Duration as Span, NaiveDateTime};
use silkroad_game_base::SpawningState;
use silkroad_protocol::fortress::{codes, FortressNews, WarSide, APPLICATION_PERIOD, TAX_PERIOD, WAR_PERIOD};
use silkroad_protocol::spawn::STRUCTURE_DESTROYED;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// The countdown of the client (00DE8BD8).
const SEAL: Span = Span::seconds(180);
/// `UIIT_MSG_FORT_ETC_ERR_CANT_ENTER_5MINBEFORE`.
const LOCKED: Span = Span::minutes(5);
/// A clock that is set back by less does not end a war. The hour that repeats at
/// the end of summer time must not either. The war lasts that much longer.
pub(super) const SLIP: Span = Span::hours(1);
const RETRY: Span = Span::seconds(5);
/// Guilds arrive a moment after the player.
const STRAY: Span = Span::seconds(5);

type Answer<T> = Receiver<Option<T>>;

/// Something the database has to do, again until it answers.
struct Errand<T> {
    answer: Option<Answer<T>>,
    again: Option<NaiveDateTime>,
}

impl<T> Default for Errand<T> {
    fn default() -> Self {
        Self { answer: None, again: None }
    }
}

impl<T> Errand<T> {
    fn poll(&mut self, now: NaiveDateTime, send: impl FnOnce() -> Answer<T>) -> Option<T> {
        if let Some(answer) = &mut self.answer {
            match answer.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Some(value)) => return Some(value),
                _ => (self.answer, self.again) = (None, Some(now + RETRY)),
            }
        }
        // A clock that went back must not keep it waiting.
        if self.again.is_none_or(|again| now >= again || again - now > RETRY) {
            self.answer = Some(send());
        }
        None
    }

    /// Whether the database works on it at this moment.
    fn under_way(&mut self) -> bool {
        self.answer.as_mut().is_some_and(|answer| matches!(answer.try_recv(), Err(TryRecvError::Empty)))
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Peace,
    /// The war is due and must be stored before it begins.
    Opening(Opening, Errand<Snapshot>),
    Running(Opening),
    /// The fight is over. The owners must be stored.
    Closing(Opening, Errand<Snapshot>),
    /// The war did not take place. The applications must be free again. `true` if
    /// its time is over. Then a fortress that was taken before a restart counts.
    Abandoning(Opening, bool, Errand<Snapshot>),
}

/// Who has to leave at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sweep {
    /// Everybody but the guild that holds the fortress goes to the town.
    Begin,
    /// Everybody but the new holder and its allies goes to the field.
    Conquest,
    /// Everybody but the holder and its allies goes to the town.
    End,
}

struct Front {
    /// When the heart can be attacked.
    seal: Option<NaiveDateTime>,
    /// Until then only the defenders enter.
    locked: Option<NaiveDateTime>,
    tally: Tally,
    conquest: Option<(Vec<u32>, Errand<(Option<u32>, Snapshot)>)>,
    people: usize,
    /// Whoever came through a gate, or was inside at the beginning and may stay.
    admitted: HashSet<Entity>,
    /// Admitted since `people` was counted.
    arriving: Mutex<Vec<Entity>>,
    /// Counts how often the structures were put up.
    round: u32,
    /// The structures at the end of the war.
    remains: Vec<Remains>,
}

impl Front {
    fn new() -> Self {
        Self {
            seal: None,
            locked: None,
            tally: Tally::default(),
            conquest: None,
            people: 0,
            admitted: HashSet::new(),
            arriving: Mutex::default(),
            round: 0,
            remains: Vec::new(),
        }
    }

    /// The fight begins anew for the people who are inside.
    fn restart(&mut self) {
        let old = std::mem::replace(self, Self::new());
        let Self { people, admitted, arriving, round, .. } = old;
        (self.people, self.admitted, self.arriving, self.round) = (people, admitted, arriving, round + 1);
    }

    fn arriving(&self) -> std::sync::MutexGuard<'_, Vec<Entity>> {
        self.arriving.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Damage on the heart by guild.
#[derive(Default)]
struct Tally {
    /// What each attacker had done when it was counted last, and its guild.
    /// Object numbers are never used twice.
    attackers: HashMap<u32, (u64, Option<u32>)>,
    /// Guild to damage and the count at which it got there.
    guilds: BTreeMap<u32, (u64, u64)>,
    counts: u64,
}

impl Tally {
    fn count(&mut self, attacker: u32, total: u64, guild: Option<u32>) {
        let (before, last) = self.attackers.entry(attacker).or_default();
        *last = guild.or(*last);
        let gained = total.saturating_sub(*before);
        *before = total;
        if let Some(guild) = last.filter(|_| gained > 0) {
            self.counts += 1;
            let sum = self.guilds.entry(guild).or_default();
            *sum = (sum.0 + gained, self.counts);
        }
    }

    /// The most damage first. Of equal guilds the one that had it earlier.
    fn ranking(&self) -> Vec<u32> {
        let mut guilds: Vec<_> = self.guilds.iter().collect();
        guilds.sort_by_key(|(_, (damage, at))| (std::cmp::Reverse(*damage), *at));
        guilds.into_iter().map(|(guild, _)| *guild).collect()
    }
}

#[derive(Resource, Default)]
pub(crate) struct Wars {
    phase: Phase,
    fronts: BTreeMap<u32, Front>,
    sweeps: BTreeMap<u32, Sweep>,
    seen: Option<NaiveDateTime>,
    /// By character.
    pub(super) scores: HashMap<u32, Score>,
    /// When a character can use an item of the fortress again, by the item. All
    /// repair kits count as one.
    pub(super) reuse: HashMap<(u32, u32), Duration>,
    #[cfg(test)]
    pub(super) clock: Option<NaiveDateTime>,
}

impl Wars {
    pub(super) fn now(&self) -> NaiveDateTime {
        #[cfg(test)]
        if let Some(clock) = self.clock {
            return clock;
        }
        schedule::now()
    }

    /// Whether the fight for this fortress goes on.
    pub(super) fn rages(&self, fortress: u32) -> bool {
        matches!(self.phase, Phase::Running(_)) && self.fronts.contains_key(&fortress)
    }

    fn front(&self, fortress: u32) -> Option<&Front> {
        self.fronts.get(&fortress).filter(|_| self.rages(fortress))
    }

    /// Whether the heart fell and the structures go up again soon.
    pub(super) fn falling(&self, fortress: u32) -> bool {
        self.front(fortress).is_none_or(|front| front.conquest.is_some())
    }

    /// From the due time until the owners are stored.
    pub(super) fn busy(&self) -> bool {
        !matches!(self.phase, Phase::Peace)
    }

    /// From the due time until the owner is stored.
    pub(super) fn settling(&self, fortress: u32) -> bool {
        self.busy() && self.fronts.contains_key(&fortress)
    }

    /// The time in which guilds can apply for the next war.
    pub(super) fn applications(
        &self,
        settings: &FortressConfig,
        fortresses: &Fortresses,
        fortress: u32,
    ) -> Option<Opening> {
        let now = self.now();
        let next = fortresses.next_war(settings, fortress, now)?;
        let mut last = settings.schedule.previous(next.start);
        // The clock was set back, and this war is over already.
        if let Some(war) = last.filter(|war| now < war.end && fortresses.over.get(&fortress) == Some(&war.start)) {
            last = settings.schedule.previous(war.start);
        }
        let start = last.map_or(next.start - Span::days(7), |last| last.end);
        let end = next.start - Span::minutes(settings.application_ends_minutes.into());
        Some(Opening { start: start.min(end), end })
    }

    pub(super) fn takes_applications(
        &self,
        settings: &FortressConfig,
        fortresses: &Fortresses,
        fortress: u32,
    ) -> bool {
        let now = self.now();
        let time = self.applications(settings, fortresses, fortress);
        !self.busy() && time.is_some_and(|time| time.start <= now && now < time.end)
    }

    /// The bits of the list at login. Taxes can always be managed.
    pub(super) fn state(&self, settings: &FortressConfig, fortresses: &Fortresses) -> u8 {
        let war = if matches!(self.phase, Phase::Running(_)) { WAR_PERIOD } else { 0 };
        let mut names = settings.fortresses.iter();
        let time = if names.any(|name| self.takes_applications(settings, fortresses, *name as u32)) { APPLICATION_PERIOD } else { 0 };
        TAX_PERIOD | war | time
    }

    /// Seconds until an attacker may enter and until the heart may be attacked.
    pub(super) fn countdowns(&self, fortress: u32) -> (Option<u32>, Option<u32>) {
        let now = self.now();
        let left = |end: Option<NaiveDateTime>| {
            end.map(|end| (end - now).num_seconds()).filter(|left| *left > 0).map(|left| left as u32)
        };
        self.front(fortress).map_or((None, None), |front| (left(front.locked), left(front.seal)))
    }

    /// `None` while there is no war. `side` is the one of the traveller.
    pub(super) fn entry(&self, fortress: &Fortress, side: Option<u64>, player: Entity) -> Option<Result<(), u16>> {
        let front = self.front(fortress.id)?;
        Some(match side {
            None => Err(codes::GATE_NOT_IN_WAR),
            Some(side) if side != DEFENDERS && front.locked.is_some_and(|end| self.now() < end) => {
                Err(codes::GATE_FIVE_MINUTES)
            },
            // The client has no text for a full fortress.
            _ if front.people + front.arriving().len() >= fortress.people => {
                Err(codes::GATE_NOT_IN_WAR)
            },
            _ => {
                front.arriving().push(player);
                Ok(())
            },
        })
    }

    /// Whether whoever falls here falls in a war.
    pub(crate) fn rages_at(&self, position: &Position) -> bool {
        catalog::at(position.location().region()).is_some_and(|fortress| self.rages(fortress.id))
    }

    #[cfg(test)]
    pub(super) fn rage_for_test(&mut self, fortress: u32) {
        let now = self.now();
        self.phase = Phase::Running(Opening { start: now, end: now + Span::hours(2) });
        self.fronts.insert(fortress, Front::new());
    }

    #[cfg(test)]
    pub(super) fn admit_for_test(&mut self, fortress: u32, player: Entity) {
        self.fronts.get_mut(&fortress).unwrap().admitted.insert(player);
    }

    #[cfg(test)]
    pub(super) fn crowd_for_test(&mut self, fortress: u32, people: usize) {
        self.fronts.get_mut(&fortress).unwrap().people = people;
    }
}

#[cfg(not(test))]
pub(super) fn field(fortress: &Fortress, navmesh: &Navmesh) -> Option<Position> {
    gate_position(fortress.field_gate(), navmesh)
}

#[cfg(not(test))]
pub(super) fn inner(fortress: &Fortress, navmesh: &Navmesh) -> Option<Position> {
    gate_position(fortress.return_gate(), navmesh)
}

#[cfg(not(test))]
fn home(player: &Player, navmesh: &Navmesh) -> Option<Position> {
    player_return_point(player.character.race, player.return_teleport_id, navmesh)
}

/// The tests have no game data.
#[cfg(test)]
pub(super) use tests::{field, home, inner};

/// The next war for any fortress.
fn next_war(settings: &FortressConfig, fortresses: &Fortresses, now: NaiveDateTime) -> Option<Opening> {
    let wars = settings.fortresses.iter().filter_map(|name| fortresses.next_war(settings, *name as u32, now));
    wars.min_by_key(|war| war.start)
}

/// What the clock says between two ticks. Nothing is told late: neither what
/// passed before the server started nor what a clock that jumped went over.
fn notices(
    last: NaiveDateTime,
    now: NaiveDateTime,
    settings: &FortressConfig,
    fortresses: &Fortresses,
    war: Option<Opening>,
) -> Vec<FortressNews> {
    if now <= last || now - last > Span::minutes(1) || settings.fortresses.is_empty() {
        return Vec::new();
    }
    let passed = |at: NaiveDateTime| last < at && at <= now;
    let mut news = Vec::new();
    if let Some(next) = next_war(settings, fortresses, last) {
        if passed(next.start - Span::minutes(settings.application_ends_minutes.into())) {
            news.push(FortressNews::ApplicationEnds);
        }
        if passed(next.start - Span::minutes(30)) {
            news.push(FortressNews::WarSoon);
        }
    }
    if let Some(war) = war {
        for (minutes, text) in [
            (30, FortressNews::WarEndsIn30),
            (20, FortressNews::WarEndsIn20),
            (10, FortressNews::WarEndsIn10),
            (1, FortressNews::WarEndsIn1),
        ] {
            let at = war.end - Span::minutes(minutes);
            if passed(at) && at > war.start {
                news.push(text);
            }
        }
    }
    news
}

fn new_owner(fortress: u32, holding: &Holding) -> FortressNews {
    FortressNews::NewOwner {
        fortress,
        guild: holding.name.clone(),
        master: holding.master.clone(),
        introduction: holding.introduction.clone(),
        guild_id: holding.guild,
        crest: 0,
        alliance: holding.alliance,
        alliance_crest: 0,
    }
}

type Building = (Entity, &'static GameEntity, &'static mut Structure, &'static Health, &'static DamageReceiver);

/// Runs the clock and everything that the structures decide.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut wars: ResMut<Wars>,
    mut fortresses: ResMut<Fortresses>,
    settings: Res<GameConfig>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    directory: Res<Directory>,
    lookup: Option<Res<EntityLookup>>,
    players: Query<(&Client, &Player, &Position), With<Greeted>>,
    mut buildings: Query<Building>,
    mut ids: ResMut<EntityIdPool>,
    mut commands: Commands,
) {
    let wars = &mut *wars;
    let now = wars.now();
    let settings = &settings.fortress;
    let mut told: Vec<(Option<u32>, FortressNews)> = Vec::new();
    let running = match wars.phase {
        Phase::Running(opening) => Some(opening),
        _ => None,
    };
    if let Some(last) = wars.seen.replace(now) {
        if now < last {
            // The clients count seconds and know nothing of the clock.
            for front in wars.fronts.values_mut() {
                for end in [&mut front.seal, &mut front.locked].into_iter().flatten() {
                    *end -= last - now;
                }
            }
        }
        told.extend(notices(last, now, settings, &fortresses, running).into_iter().map(|news| (None, news)));
    }
    if fortresses.owned.is_none() {
        // Nobody can tell yet who owns what.
        return;
    }
    fight(wars, now, &directory, lookup.as_deref(), &mut buildings, &mut told);
    conquests(wars, now, &mut fortresses, (server.0, &tasks, &pool), &buildings, &mut ids, &mut commands, &mut told);

    let due: Vec<(u32, Opening)> = settings
        .fortresses
        .iter()
        .filter_map(|name| Some((*name as u32, fortresses.due_war(settings, *name as u32, now)?)))
        .collect();
    wars.phase = match std::mem::take(&mut wars.phase) {
        Phase::Peace => match due.first() {
            Some((_, opening)) => Phase::Opening(*opening, Errand::default()),
            None => Phase::Peace,
        },
        Phase::Opening(opening, mut errand) if now >= opening.end || now + SLIP < opening.start => {
            // The answer may have been lost, but not the war.
            if errand.under_way() {
                Phase::Opening(opening, errand)
            } else {
                tracing::error!(?opening, "The fortress war was not stored in time, so it does not go on");
                Phase::Abandoning(opening, now >= opening.end, Errand::default())
            }
        },
        Phase::Opening(opening, mut errand) => {
            let over = &fortresses.over;
            let names = settings.fortresses.iter().map(|name| *name as u32);
            let fortress: Vec<_> = names.filter(|id| over.get(id) != Some(&opening.start)).collect();
            let begun = errand.poll(now, || {
                let (pool, places) = ((**pool).clone(), fortress.clone());
                let begin = campaign::begin(pool, server.0, places, opening);
                tasks.create_task(async move { report(begin.await) })
            });
            match begun {
                Some(snapshot) => {
                    fortresses.adopt(snapshot);
                    wars.scores.clear();
                    wars.reuse.clear();
                    for id in fortress {
                        wars.fronts.insert(id, Front::new());
                        wars.sweeps.insert(id, Sweep::Begin);
                        structures::raise(id, &fortresses.works, false, &mut ids, &mut commands);
                        guards::muster(id, &fortresses.guards, fortresses.holder(id), &mut ids, &mut commands);
                    }
                    tracing::info!(?opening, "Fortress war begins");
                    told.push((None, FortressNews::WarBegins));
                    Phase::Running(opening)
                },
                None => Phase::Opening(opening, errand),
            }
        },
        Phase::Running(opening) if now >= opening.end || now + SLIP < opening.start => {
            for (building, entity, structure, health, _) in &buildings {
                commands.entity(building).despawn();
                if let Some(front) = wars.fronts.get_mut(&structure.fortress).filter(|_| !structure.kind.is_put_up()) {
                    let missing = health.max_health.saturating_sub(health.current_health);
                    front.remains.push(Remains { structure: structure.id, ref_id: entity.ref_id, missing });
                }
            }
            told.push((None, FortressNews::WarEnds));
            if now >= opening.end {
                tracing::info!(?opening, "Fortress war ends");
                Phase::Closing(opening, Errand::default())
            } else {
                tracing::warn!(?opening, %now, "The clock went back to before the fortress war");
                Phase::Abandoning(opening, false, Errand::default())
            }
        },
        Phase::Running(opening) => Phase::Running(opening),
        // A heart that fell in the last moment counts.
        Phase::Closing(opening, errand) if wars.fronts.values().any(|front| front.conquest.is_some()) => {
            Phase::Closing(opening, errand)
        },
        Phase::Closing(opening, mut errand) => {
            let stored = errand.poll(now, || {
                let left = wars.fronts.iter().map(|(id, front)| (*id, front.remains.clone())).collect();
                let finish = campaign::finish((**pool).clone(), server.0, left);
                tasks.create_task(async move { report(finish.await) })
            });
            match stored {
                Some(snapshot) => {
                    // The applications are still those of this war.
                    let contested = |id: &u32| {
                        fortresses.taken.contains_key(id)
                            || fortresses.applicants.iter().any(|a| a.fortress == *id && a.side == WarSide::Siege)
                    };
                    let winners: Vec<u32> = wars
                        .fronts
                        .keys()
                        .filter(|id| contested(id))
                        .filter_map(|id| snapshot.owned.get(id).map(|holding| holding.guild))
                        .collect();
                    for (&player, _) in directory.0.iter().filter(|(_, guild)| winners.contains(&guild.0)) {
                        commands.write_message(Achieved { player, deed: Deed::FortressWin });
                    }
                    fortresses.adopt(snapshot);
                    wars.sweeps = wars.fronts.keys().map(|id| (*id, Sweep::End)).collect();
                    wars.fronts.clear();
                    if next_war(settings, &fortresses, now).is_some() {
                        told.push((None, FortressNews::ApplicationBegins));
                    }
                    Phase::Peace
                },
                None => Phase::Closing(opening, errand),
            }
        },
        Phase::Abandoning(opening, ended, mut errand) => {
            let stored = errand.poll(now, || {
                let abandon = campaign::abandon((**pool).clone(), server.0, opening.start, ended);
                tasks.create_task(async move { report(abandon.await) })
            });
            match stored {
                Some(snapshot) => {
                    fortresses.adopt(snapshot);
                    wars.sweeps = wars.fronts.keys().map(|id| (*id, Sweep::End)).collect();
                    wars.fronts.clear();
                    if ended && next_war(settings, &fortresses, now).is_some() {
                        told.push((None, FortressNews::ApplicationBegins));
                    }
                    Phase::Peace
                },
                None => Phase::Abandoning(opening, ended, errand),
            }
        },
    };

    for (client, player, position) in &players {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let inside = catalog::at(position.location().region()).map(|fortress| fortress.id);
        for (_, news) in told.iter().filter(|(place, _)| place.is_none() || *place == inside) {
            client.send(news.clone());
        }
    }
}

fn report<T>(result: Result<T, sqlx::Error>) -> Option<T> {
    result.inspect_err(|error| tracing::error!(%error, "Fortress war not stored, trying again")).ok()
}

/// Damage, fallen structures and the seal.
fn fight(
    wars: &mut Wars,
    now: NaiveDateTime,
    directory: &Directory,
    lookup: Option<&EntityLookup>,
    buildings: &mut Query<Building>,
    told: &mut Vec<(Option<u32>, FortressNews)>,
) {
    if !matches!(wars.phase, Phase::Running(_)) {
        return;
    }
    for (&fortress, front) in wars.fronts.iter_mut().filter(|(_, front)| front.conquest.is_none()) {
        let mut towers = 0;
        for (_, entity, mut structure, health, damage) in buildings.iter_mut() {
            if structure.fortress != fortress {
                continue;
            }
            if structure.kind == Kind::Heart {
                let mut attackers: Vec<_> = damage.all_attackers().collect();
                attackers.sort_unstable();
                for attacker in attackers {
                    let player = lookup.and_then(|lookup| lookup.get_entity_for_id(attacker));
                    let guild = player.and_then(|player| directory.0.get(&player)).map(|guild| guild.0);
                    front.tally.count(attacker, damage.total_damage_of(attacker), guild);
                }
            }
            if health.is_dead() && structure.stands() {
                structure.state = STRUCTURE_DESTROYED;
                told.push((Some(fortress), structure.news(entity.unique_id)));
                if structure.kind == Kind::Heart {
                    front.conquest = Some((front.tally.ranking(), Errand::default()));
                }
            }
            towers += usize::from(structure.kind == Kind::Tower && structure.stands());
        }
        let seal = match front.seal {
            None if towers > 0 => Seal::Towers,
            None => {
                // The structures of a new war appear one tick later.
                if buildings.iter().any(|(_, _, structure, ..)| structure.fortress == fortress) {
                    front.seal = Some(now + SEAL);
                    told.push((Some(fortress), FortressNews::SealBroken { fortress }));
                }
                Seal::Breaking
            },
            Some(end) if now < end => Seal::Breaking,
            Some(_) => Seal::Broken,
        };
        for (_, _, mut structure, ..) in buildings.iter_mut() {
            if structure.fortress == fortress && structure.kind == Kind::Heart && structure.seal != seal {
                structure.seal = seal;
            }
        }
    }
}

/// Stores who took a fortress. Then the fight begins anew.
#[allow(clippy::too_many_arguments)]
fn conquests(
    wars: &mut Wars,
    now: NaiveDateTime,
    fortresses: &mut Fortresses,
    (server, tasks, pool): (u16, &TaskCreator, &DbPool),
    buildings: &Query<Building>,
    ids: &mut EntityIdPool,
    commands: &mut Commands,
    told: &mut Vec<(Option<u32>, FortressNews)>,
) {
    let running = matches!(wars.phase, Phase::Running(_));
    for (&fortress, front) in &mut wars.fronts {
        let Some((ranking, errand)) = &mut front.conquest else { continue };
        let stored = errand.poll(now, || {
            let conquer = campaign::conquer((**pool).clone(), server, fortress, ranking.clone());
            tasks.create_task(async move { report(conquer.await) })
        });
        let Some((winner, snapshot)) = stored else { continue };
        fortresses.adopt(snapshot);
        front.restart();
        if let Some(holding) = fortresses.holder(fortress).filter(|_| winner.is_some()) {
            tracing::info!(fortress, ?winner, "Fortress taken");
            told.push((None, new_owner(fortress, holding)));
            front.locked = Some(now + LOCKED);
            wars.sweeps.insert(fortress, Sweep::Conquest);
        }
        if running {
            for (building, _, structure, ..) in buildings {
                if structure.fortress == fortress {
                    commands.entity(building).despawn();
                }
            }
            structures::raise(fortress, &fortresses.works, true, ids, commands);
        }
    }
}

pub(super) fn told_inside(people: &Query<(&Client, &Visitor)>, fortress: u32, news: FortressNews) {
    for (client, _) in people.iter().filter(|(_, visitor)| visitor.fortress == fortress) {
        client.send(news.clone());
    }
}

/// On everybody inside a fortress.
#[derive(Component, Clone, PartialEq, Debug)]
pub(super) struct Visitor {
    pub(super) fortress: u32,
    /// The guilds that defend and the round, as this client knows them.
    known: Option<(Vec<u32>, u32)>,
    stray: Option<NaiveDateTime>,
}

/// Has to leave as soon as it is possible.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Evicted {
    Town,
    Field,
}

type Person = (
    Entity,
    &'static Client,
    &'static Player,
    &'static Position,
    Option<&'static PlayerInventory>,
    &'static mut Contests,
    Option<&'static Recovery>,
    Has<Greeted>,
    Option<&'static Visitor>,
    Has<Evicted>,
);

/// Sides, places and the people who have no business inside.
pub(super) fn people(
    mut wars: ResMut<Wars>,
    fortresses: Res<Fortresses>,
    directory: Res<Directory>,
    settings: Res<GameConfig>,
    mut players: Query<Person>,
    buildings: Query<(&Structure, &GameEntity, &Health)>,
    mut commands: Commands,
) {
    let now = wars.now();
    let mut crowds = HashMap::<u32, (usize, HashSet<Entity>)>::new();
    for (fortress, front) in &mut wars.fronts {
        let arriving = std::mem::take(&mut *front.arriving());
        // They are admitted even if their way begins a tick later.
        crowds.insert(*fortress, (0, arriving.iter().copied().collect()));
        front.admitted.extend(arriving);
    }
    let place_of = |position: &Position| {
        catalog::at(position.location().region()).map(|fortress| fortress.id).filter(|id| settings.fortress.takes_part(*id))
    };
    for (entity, client, player, position, bag, mut contests, recovery, greeted, visitor, evicted) in &mut players {
        // Whoever is on the way has a place already.
        let destination = recovery.and_then(Recovery::destination);
        let place = place_of(destination.as_ref().unwrap_or(position));
        let guild = directory.0.get(&entity).map(|guild| guild.0);
        let holds = |fortress: u32, allies: bool| {
            let holder = fortresses.holder(fortress);
            guild.zip(holder).is_some_and(|(guild, holder)| holder.guild == guild || allies && holder.admits(guild))
        };
        let mut admitted = false;
        if let Some(place) = place {
            admitted = wars.fronts.get(&place).is_some_and(|front| front.admitted.contains(&entity))
                || wars.sweeps.get(&place) == Some(&Sweep::Begin) && holds(place, false);
            let (people, stay) = crowds.entry(place).or_default();
            *people += 1;
            if admitted {
                stay.insert(entity);
            }
        }
        let here = place.filter(|_| recovery.is_none() && player.character.state == SpawningState::Finished);
        let Some(fortress) = here else {
            contests.leave_all(ContestKind::Fortress);
            if visitor.is_some() || evicted {
                commands.entity(entity).try_remove::<(Visitor, Evicted)>();
            }
            continue;
        };
        let rages = wars.rages(fortress);
        let plain = !bag.is_some_and(|bag| side_of(bag).is_some());
        let side = guild.filter(|_| rages && plain).and_then(|guild| fortresses.side(fortress, guild));
        match side {
            Some(side) => contests.join(Side { kind: ContestKind::Fortress, id: fortress.into(), side }),
            None => contests.leave_all(ContestKind::Fortress),
        }
        let locked = wars.front(fortress).and_then(|front| front.locked).is_some_and(|end| now < end);
        let mut next = Visitor {
            fortress,
            known: None,
            // A clock that went back must not keep anybody here.
            stray: visitor.filter(|visitor| visitor.fortress == fortress).and_then(|visitor| visitor.stray).filter(|since| *since <= now),
        };
        let mut way = match wars.sweeps.get(&fortress) {
            Some(Sweep::Begin) if !holds(fortress, false) => Some(Evicted::Town),
            Some(Sweep::Conquest) if side != Some(DEFENDERS) => Some(Evicted::Field),
            Some(Sweep::End) if !holds(fortress, true) => Some(Evicted::Town),
            _ => None,
        };
        if side.is_some_and(|side| side != DEFENDERS) && locked {
            way = way.or(Some(Evicted::Field));
        }
        // Somebody who logged in here, or was still loading at the beginning, came
        // past the gate and its count.
        if rages && !admitted {
            way = way.or(Some(Evicted::Field));
        }
        // An unknown owner is no reason to send anybody away.
        let stranger = if rages { side.is_none() } else { fortresses.owned.is_some() && !wars.busy() && !holds(fortress, true) };
        if stranger {
            let since = *next.stray.get_or_insert(now);
            if now >= since + STRAY {
                way = way.or(Some(Evicted::Town));
            }
        } else {
            next.stray = None;
        }
        if let Some(way) = way.filter(|_| !evicted && !player.character.gm) {
            commands.entity(entity).try_insert(way);
        }
        if greeted && rages {
            let round = wars.front(fortress).map_or(0, |front| front.round);
            let state = (fortresses.defenders(fortress), round);
            let known = visitor.filter(|visitor| visitor.fortress == fortress).and_then(|v| v.known.as_ref());
            if known != Some(&state) {
                client.send(FortressNews::Defenders { fortress, guilds: state.0.clone() });
                let mut rows: Vec<_> = buildings
                    .iter()
                    .filter(|(structure, ..)| structure.fortress == fortress)
                    .map(|(structure, entity, health)| structures::row(structure, entity, health))
                    .collect();
                rows.sort_by_key(|row| row.structure);
                client.send(FortressNews::Structures { fortress, structures: rows });
                if let Some(score) = wars.scores.get(&player.character.id) {
                    client.send(score.news());
                }
            }
            next.known = Some(state);
        }
        if visitor != Some(&next) {
            commands.entity(entity).try_insert(next);
        }
    }
    let wars = &mut *wars;
    wars.sweeps.clear();
    for (fortress, front) in &mut wars.fronts {
        (front.people, front.admitted) = crowds.remove(fortress).unwrap_or_default();
    }
}

type Leaver = (
    Entity,
    &'static Client,
    &'static mut Player,
    &'static Position,
    &'static Health,
    Option<&'static PlayerInventory>,
    &'static mut Visibility,
    &'static mut GoalTracker,
    &'static mut AgentStateQueue,
    &'static Evicted,
);

const ALIVE: RevivalEffect = RevivalEffect { vitals: Restore(0, 100, 0, 0), experience: 0, followup: None };

/// Everybody who has to leave goes, dead or alive.
pub(super) fn evict(
    mut players: Query<Leaver, (Without<Recovery>, Without<ReturnPointSave>)>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    for (entity, client, mut player, position, health, bag, mut visibility, mut goals, mut queue, way) in &mut players {
        // A payment ends within seconds. A trade between players ends with the teleport.
        if player.character.state != SpawningState::Finished || bag.is_some_and(|bag| bag.quest_pending) {
            continue;
        }
        let field = || {
            let fortress = catalog::at(position.location().region()).filter(|_| *way == Evicted::Field)?;
            field(fortress, &navmesh)
        };
        let town = || home(&player, &navmesh);
        let Some(destination) = field().or_else(town) else { continue };
        let deadline = time.elapsed() + Duration::from_secs(settings.client_timeout.into());
        commands.entity(entity).try_remove::<(PendingReturnScroll, Evicted, Visitor)>();
        start_teleport(
            entity,
            client,
            &mut player,
            &mut visibility,
            &mut goals,
            &mut queue,
            destination,
            health.is_dead().then_some(ALIVE),
            deadline,
            &mut commands,
        );
    }
}

#[cfg(test)]
#[path = "war_tests.rs"]
mod tests;
