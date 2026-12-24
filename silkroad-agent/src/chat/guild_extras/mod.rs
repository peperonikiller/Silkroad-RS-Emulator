//! Guild notice, points, level, member titles, alliances, names above
//! characters, history, the vote for a new master and the recall scroll. The switch is
//! `guild-extras`. While it is off the requests are ignored without a reply.
//!
//! A request becomes one transaction in the save queue of its account. Clients
//! learn the result from `guild::handle`, which reads the guild again.
pub(super) mod election;
pub(super) mod guard;
mod history;
mod names;
mod recall;
mod rules;
pub(super) mod sheet;
mod store;

pub(crate) use history::{spend, Bill, Spent, Treasury};
pub(crate) use names::Plates;
pub(crate) use recall::claims_item_use;
pub(crate) use store::lock_guilds;

use super::guild::{Directory, Queue};
use super::limits::Throttle;
use crate::comp::exp::SP;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::prompts::{Owner, Reply};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_progress, Progress, BalanceWrite, ProgressHold, ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cgmath::MetricSpace;
use rules::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::guild_events::*;
use silkroad_protocol::guild_extras::*;
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::local_guild::{GuildAck, CREATE_MASK};
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use std::time::Duration;
use store::{Change, Raised, Settled};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Same as guild and party invitations.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn enabled(config: Res<GameConfig>) -> bool {
    config.systems.guild_extras
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Work>()
        .init_resource::<Plates>()
        .init_resource::<Spent>()
        .init_resource::<election::Openings>()
        .init_resource::<recall::Calls>()
        .add_message::<PlayerInputEvent<HistoryRequest>>()
        .add_message::<PlayerInputEvent<ElectionRequest>>()
        .add_message::<PlayerInputEvent<BallotRequest>>()
        .add_message::<PlayerInputEvent<VoteRequest>>()
        .add_message::<PlayerInputEvent<RecallAnswer>>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<PlayerInputEvent<NoticeRequest>>()
        .add_message::<PlayerInputEvent<TitleRequest>>()
        .add_message::<PlayerInputEvent<ContributeRequest>>()
        .add_message::<PlayerInputEvent<LevelUpRequest>>()
        .add_message::<PlayerInputEvent<AllianceInvite>>()
        .add_message::<PlayerInputEvent<AllianceLeave>>()
        .add_message::<PlayerInputEvent<AllianceExpel>>()
        .add_systems(
            Update,
            (settle, requests, alliances, history::announce_spent, history::show, election::run)
                .chain()
                // Learning may spend points in the same frame, before the hold is there.
                .after(crate::game::mastery::learn_skill)
                .after(crate::game::mastery::handle_mastery_levelup)
                .before(super::guild::handle)
                .run_if(enabled),
        )
        .add_systems(
            Update,
            names::refresh
                .after(super::guild::handle)
                .after(crate::game::visibility::visibility_update)
                .run_if(enabled),
        )
        .add_systems(
            Update,
            (recall::use_scroll, recall::offer, recall::answers).chain().after(super::guild::handle).run_if(enabled),
        );
}

/// An alliance prompt on the screen of a guild master.
pub(crate) struct Offer {
    inviter: Entity,
    inviter_guild: u32,
    guild: u32,
    expires_at: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Notice,
    Title { member: u32 },
    Contribute { amount: u32 },
    LevelUp,
    Ally,
    LeaveAlliance,
    ExpelAlly,
}

impl Request {
    fn refuse(self, client: &Client, error: u16) {
        let result = GuildAck::Failure { error };
        match self {
            Self::Notice => client.send(NoticeReply { result }),
            Self::Title { .. } => client.send(TitleReply::Failure { error }),
            Self::Contribute { .. } => client.send(ContributeReply::Failure { error }),
            Self::LevelUp => client.send(LevelUpReply { result }),
            Self::Ally => client.send(AllianceInviteReply { result }),
            Self::LeaveAlliance => client.send(AllianceLeaveReply { result }),
            Self::ExpelAlly => client.send(AllianceExpelReply { result }),
        }
    }

    fn accept(self, client: &Client, guild: u32, title: &str) {
        let result = GuildAck::Success;
        match self {
            Self::Notice => client.send(NoticeReply { result }),
            Self::Title { member } => client.send(TitleReply::Success { guild, member, title: title.into() }),
            Self::Contribute { amount } => client.send(ContributeReply::Success { amount }),
            Self::LevelUp => client.send(LevelUpReply { result }),
            Self::Ally => client.send(AllianceInviteReply { result }),
            Self::LeaveAlliance => client.send(AllianceLeaveReply { result }),
            Self::ExpelAlly => client.send(AllianceExpelReply { result }),
        }
    }
}

struct Job {
    player: Entity,
    character: u32,
    guild: u32,
    request: Request,
    title: String,
    result: Receiver<Settled>,
}

/// Raising the level takes gold, so the bag and the wallet stay locked.
struct Raise {
    player: Entity,
    character: u32,
    guild: u32,
    write: BalanceWrite<Raised, 1>,
    discarding: bool,
}

#[derive(Resource)]
pub(crate) struct Work {
    jobs: Vec<Job>,
    raises: Vec<Raise>,
    attempts: Throttle,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            raises: Vec::new(),
            attempts: Throttle::new(5, Duration::from_secs(1)),
        }
    }
}

impl Work {
    pub(crate) fn busy(&self, player: Entity) -> bool {
        self.jobs.iter().any(|job| job.player == player) || self.raises.iter().any(|job| job.player == player)
    }
}

#[derive(SystemParam)]
struct Saves<'w> {
    progression: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

fn settle(
    mut work: ResMut<Work>,
    mut queue: ResMut<Queue>,
    mut saves: Saves,
    mut players: Query<(&Client, &Player, Option<&mut SP>, Option<&mut GoldPouch>, Option<&mut PlayerInventory>)>,
    entities: Query<Entity>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut cmd: Commands,
) {
    for i in (0..work.jobs.len()).rev() {
        let settled = match work.jobs[i].result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Settled::Unknown,
            Ok(settled) => settled,
        };
        let job = work.jobs.swap_remove(i);
        if matches!(job.request, Request::Contribute { .. }) && settled != Settled::Unknown {
            cmd.entity(job.player).try_remove::<ProgressHold>();
        }
        let present = players.get_mut(job.player).ok().filter(|(_, player, ..)| player.character.id == job.character);
        match settled {
            Settled::Saved(guilds) => {
                queue.sync(guilds);
                if let Some((client, _, points, ..)) = present {
                    if let (Request::Contribute { amount }, Some(mut points)) = (job.request, points) {
                        points.spend(amount);
                    }
                    job.request.accept(client, job.guild, &job.title);
                }
            },
            Settled::Refused(error) => {
                if let Some((client, ..)) = present {
                    job.request.refuse(client, error);
                }
            },
            Settled::Unknown => {
                queue.sync(vec![job.guild as i32]);
                if matches!(job.request, Request::Contribute { .. }) {
                    // Only a reload can tell. The hold stays, so the last save
                    // only adds the points gained since and cannot undo the result.
                    tracing::warn!(character = job.character, "Guild contribution was not acknowledged. Reload required.");
                    disconnect.write(ClientDisconnectedEvent(job.player));
                } else if let Some((client, ..)) = present {
                    job.request.refuse(client, NOT_DONE);
                }
            },
        }
    }
    for i in (0..work.raises.len()).rev() {
        let job = &mut work.raises[i];
        if job.discarding {
            // The final save must still skip the fenced balance.
            if !entities.contains(job.player) {
                work.raises.swap_remove(i).write.release(&mut saves.vitals);
            }
            continue;
        }
        let outcome = match job.write.result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Raised::Reload,
            Ok(outcome) => outcome,
        };
        if outcome == Raised::Reload && entities.contains(job.player) {
            tracing::warn!("Wallet diverged or commit result was lost while raising a guild. Reload required.");
            job.discarding = true;
            disconnect.write(ClientDisconnectedEvent(job.player));
            continue;
        }
        let job = work.raises.swap_remove(i);
        if outcome != Raised::Refused(NOT_DONE) {
            queue.sync(vec![job.guild as i32]);
        }
        if let Ok((client, player, _, Some(mut gold), Some(mut inventory))) = players.get_mut(job.player) {
            if player.character.id == job.character {
                inventory.quest_pending = false;
                match outcome {
                    Raised::Saved { cost } => {
                        gold.spend(cost);
                        Request::LevelUp.accept(client, job.guild, "");
                    },
                    Raised::Refused(error) => Request::LevelUp.refuse(client, error),
                    Raised::Reload => {},
                }
            }
        }
        job.write.release(&mut saves.vitals);
    }
}

#[derive(SystemParam)]
struct Inputs<'w, 's> {
    notices: MessageReader<'w, 's, PlayerInputEvent<NoticeRequest>>,
    titles: MessageReader<'w, 's, PlayerInputEvent<TitleRequest>>,
    contributions: MessageReader<'w, 's, PlayerInputEvent<ContributeRequest>>,
    levels: MessageReader<'w, 's, PlayerInputEvent<LevelUpRequest>>,
    leaves: MessageReader<'w, 's, PlayerInputEvent<AllianceLeave>>,
    expulsions: MessageReader<'w, 's, PlayerInputEvent<AllianceExpel>>,
}

type Npc = (&'static GameEntity, &'static Position, &'static NPC);

/// The player selected this guild manager and stands near.
fn at_manager(target: Option<&Target>, position: &Position, npcs: &Query<Npc, Without<Player>>, uid: u32) -> bool {
    target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(npc, place, manager)| {
        npc.unique_id == uid
            && manager.option_mask & CREATE_MASK != 0
            && place.position().distance2(position.position().0) < MAX_TARGET_DISTANCE
    })
}

type Visitor = (&'static Player, &'static Health, &'static Position, Option<&'static Target>);

/// The checks of requests that neither take gold nor items.
#[derive(SystemParam)]
struct Visitors<'w, 's> {
    players: Query<'w, 's, Visitor>,
    npcs: Query<'w, 's, Npc, Without<Player>>,
    directory: Res<'w, Directory>,
    time: Res<'w, Time>,
}

impl Visitors<'_, '_> {
    /// The account, the character and the guild.
    fn check(&self, entity: Entity, npc: Option<u32>) -> Result<(i32, u32, u32), u16> {
        let (player, health, position, target) = self.players.get(entity).map_err(|_| BUSY)?;
        if player.character.state != SpawningState::Finished {
            return Err(BUSY);
        }
        if health.is_dead() {
            return Err(DEAD);
        }
        if npc.is_some_and(|uid| !at_manager(target, position, &self.npcs, uid)) {
            return Err(TOO_FAR);
        }
        let guild = self.directory.0.get(&entity).ok_or(DENIED)?.0;
        Ok((player.user.id, player.character.id, guild))
    }
}

type Applicant = (
    &'static Client,
    &'static Player,
    &'static Health,
    &'static Position,
    Option<&'static Target>,
    &'static SP,
    &'static GoldPouch,
    &'static mut PlayerInventory,
    (Has<ProgressHold>, Option<&'static MasteryKnowledge>, Option<Progress>),
);

fn requests(
    mut input: Inputs,
    mut work: ResMut<Work>,
    mut saves: Saves,
    directory: Res<Directory>,
    mut players: Query<Applicant>,
    npcs: Query<Npc, Without<Player>>,
    time: Res<Time>,
    mut cmd: Commands,
) {
    let mut asked: Vec<(Entity, Request, Result<Change, u16>, Option<u32>)> = Vec::new();
    for event in input.notices.read() {
        let notice = Notice { title: event.input.title.clone(), text: event.input.text.clone() };
        let change = check_notice(&notice).map(|()| Change::Notice(notice));
        asked.push((event.player, Request::Notice, change, None));
    }
    for event in input.titles.read() {
        let (member, title) = (event.input.member, event.input.title.clone());
        let change = check_title(&title)
            .and_then(|()| i32::try_from(member).map_err(|_| NO_MEMBER))
            .map(|member| Change::Title { member, title });
        asked.push((event.player, Request::Title { member }, change, None));
    }
    for event in input.contributions.read() {
        let amount = event.input.amount;
        // The amount that is left is known below.
        let change = i32::try_from(amount)
            .ok()
            .filter(|amount| *amount > 0)
            .map(|amount| Change::Contribute { amount, left: 0 })
            .ok_or(NOT_DONE);
        asked.push((event.player, Request::Contribute { amount }, change, None));
    }
    for event in input.leaves.read() {
        asked.push((event.player, Request::LeaveAlliance, Ok(Change::LeaveAlliance), None));
    }
    for event in input.expulsions.read() {
        let change = i32::try_from(event.input.guild).map(|guild| Change::ExpelAlly { guild }).map_err(|_| NO_GUILD);
        asked.push((event.player, Request::ExpelAlly, change, None));
    }
    for event in input.levels.read() {
        // Never run as a plain change. The wallet needs its own path.
        asked.push((event.player, Request::LevelUp, Err(NOT_DONE), Some(event.input.npc)));
    }
    for (entity, request, change, npc) in asked {
        let Ok((client, player, health, position, target, sp, gold, mut inventory, (held, masteries, progress))) = players.get_mut(entity) else {
            continue;
        };
        // A change of skill points waits until the previous one is known.
        let held = held && matches!(request, Request::Contribute { .. });
        let refusal = if held || player.character.state != SpawningState::Finished || work.busy(entity) || inventory.busy() {
            Some(BUSY)
        } else if health.is_dead() {
            Some(DEAD)
        } else if npc.is_some_and(|uid| !at_manager(target, position, &npcs, uid)) {
            Some(TOO_FAR)
        } else if !directory.0.contains_key(&entity) {
            Some(DENIED)
        } else if !work.attempts.allow(player.user.id, time.elapsed()) {
            Some(BUSY)
        } else {
            None
        };
        if let Some(error) = refusal {
            request.refuse(client, error);
            continue;
        }
        let guild = directory.0[&entity].0;
        let (account, character) = (player.user.id, player.character.id);
        if request == Request::LevelUp {
            let write = store::raise((**saves.pool).clone(), account, character as i32, guild as i32, gold.amount());
            match saves.progression.enqueue_wallet(&mut saves.vitals, &saves.tasks, account, character, write) {
                Some(write) => {
                    inventory.quest_pending = true;
                    work.raises.push(Raise { player: entity, character, guild, write, discarding: false });
                },
                None => request.refuse(client, BUSY),
            }
            continue;
        }
        let mut change = match change {
            Ok(change) => change,
            Err(error) => {
                request.refuse(client, error);
                continue;
            },
        };
        let mut title = String::new();
        match &mut change {
            Change::Contribute { amount, left } => {
                let Some(rest) = sp.current().checked_sub(*amount as u32).and_then(|rest| i32::try_from(rest).ok())
                else {
                    request.refuse(client, NOT_DONE);
                    continue;
                };
                *left = rest;
                // The points leave the live balance only after the commit. Until
                // then saves only add what is gained, and nothing else may spend them.
                flush_progress(&mut saves.progression, &saves.tasks, &saves.pool, player, progress, masteries);
                cmd.entity(entity).try_insert(ProgressHold::new(sp));
            },
            Change::Title { title: wanted, .. } => title.clone_from(wanted),
            _ => {},
        }
        let run = store::run((**saves.pool).clone(), character as i32, guild as i32, change);
        let result = saves.progression.enqueue(&saves.tasks, account, run);
        work.jobs.push(Job { player: entity, character, guild, request, title, result });
    }
}

#[derive(SystemParam)]
struct Prompts<'w> {
    parties: Res<'w, crate::game::party::Parties>,
    exchanges: Res<'w, crate::game::exchange::Exchanges>,
    revivals: Res<'w, crate::game::revival::Offers>,
    time: Res<'w, Time>,
}

impl Prompts<'_> {
    fn open(&self, directory: &Directory, player: Entity) -> bool {
        directory.has_prompt(player)
            || self.parties.has_prompt(player)
            || self.exchanges.busy(player)
            || self.revivals.has_prompt(player, self.time.elapsed())
    }
}

type Master = (
    &'static Client,
    &'static Player,
    &'static GameEntity,
    &'static Position,
    &'static Health,
);

/// The asking guild leads the alliance. Both masters stand near each other,
/// because the client shows the prompt only for a visible player.
fn alliances(
    mut invites: MessageReader<PlayerInputEvent<AllianceInvite>>,
    mut answers: MessageReader<Reply>,
    mut directory: ResMut<Directory>,
    queue: Res<Queue>,
    mut work: ResMut<Work>,
    mut saves: Saves,
    players: Query<Master>,
    lookup: Res<EntityLookup>,
    prompts: Prompts,
) {
    let now = prompts.time.elapsed();
    let refuse = |player: Entity, error: u16| {
        if let Ok((client, ..)) = players.get(player) {
            Request::Ally.refuse(client, error);
        }
    };
    let leads = |directory: &Directory, player: Entity| {
        directory.0.get(&player).map(|guild| guild.0).filter(|_| queue.is_master(player))
    };
    let near = |a: Entity, b: Entity| {
        matches!((players.get(a), players.get(b)), (Ok(a), Ok(b))
            if [&a, &b].iter().all(|p| p.1.character.state == SpawningState::Finished && !p.4.is_dead())
                && a.3.position().distance2(b.3.position().0) < MAX_TARGET_DISTANCE)
    };
    for reply in answers.read().filter(|reply| reply.owner == Owner::Guild) {
        let Some(offer) = directory.2.remove(&reply.player) else { continue };
        if !matches!(reply.input, InvitationAnswer::Accept { answer: 1 }) {
            refuse(offer.inviter, REFUSED);
            continue;
        }
        // Everything can have changed while the prompt was open.
        if leads(&directory, offer.inviter) != Some(offer.inviter_guild)
            || leads(&directory, reply.player) != Some(offer.guild)
            || !near(offer.inviter, reply.player)
            || work.busy(offer.inviter)
        {
            refuse(offer.inviter, NOT_DONE);
            continue;
        }
        let (Ok((_, inviter, ..)), Ok((_, master, ..))) = (players.get(offer.inviter), players.get(reply.player)) else {
            continue;
        };
        let (account, character) = (inviter.user.id, inviter.character.id);
        let change = Change::Ally { master: master.character.id as i32, guild: offer.guild as i32 };
        let run = store::run((**saves.pool).clone(), character as i32, offer.inviter_guild as i32, change);
        let result = saves.progression.enqueue(&saves.tasks, account, run);
        work.jobs.push(Job {
            player: offer.inviter,
            character,
            guild: offer.inviter_guild,
            request: Request::Ally,
            title: String::new(),
            result,
        });
    }
    directory.2.retain(|player, offer| {
        let open = now < offer.expires_at && players.contains(*player) && players.contains(offer.inviter);
        if !open {
            refuse(offer.inviter, REFUSED);
        }
        open
    });
    for event in invites.read() {
        let Ok((_, player, model, ..)) = players.get(event.player) else { continue };
        let target = lookup.get_entity_for_id(event.input.target).filter(|target| players.contains(*target));
        let checked = (|| {
            let target = target.ok_or(NO_MEMBER)?;
            let guild = leads(&directory, event.player).ok_or(DENIED)?;
            let other = directory.0.get(&target).ok_or(NO_GUILD)?.0;
            if other == guild {
                return Err(OWN_GUILD);
            }
            leads(&directory, target).ok_or(TARGET_DENIED)?;
            if !near(event.player, target) {
                return Err(TOO_FAR);
            }
            if work.busy(event.player)
                || prompts.open(&directory, target)
                || directory.2.values().any(|offer| offer.inviter == event.player)
                || !work.attempts.allow(player.user.id, now)
            {
                return Err(BUSY);
            }
            Ok((target, guild, other))
        })();
        match checked {
            Ok((target, inviter_guild, guild)) => {
                if let Ok((client, ..)) = players.get(target) {
                    client.send(PartyInvitation::Alliance { uid: model.unique_id });
                }
                let expires_at = now + PROMPT_TIMEOUT;
                directory.2.insert(target, Offer { inviter: event.player, inviter_guild, guild, expires_at });
            },
            Err(error) => refuse(event.player, error),
        }
    }
}

#[cfg(test)]
mod tests;
