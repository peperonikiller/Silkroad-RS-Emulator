//! Guild notice, points, level, member titles, alliances, names above
//! characters, history, the vote for a new master and the recall scroll. The switch is
//! `guild-extras`. While it is off the requests are ignored without a reply.
//!
//! A request becomes one transaction in the save queue of its account. Clients
//! learn the result from `guild::handle`, which reads the guild again.
mod alliances;
pub(super) mod election;
pub(super) mod guard;
mod history;
mod hunting;
mod names;
mod recall;
pub(super) mod rules;
pub(super) mod sheet;
mod store;

pub(crate) use history::{read as read_spending, record as record_spending, spend, Bill, Spent, Treasury};
pub(super) use alliances::Prompts;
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
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_progress, Progress, BalanceWrite, ProgressHold, ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use rules::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::guild_events::*;
use silkroad_protocol::guild_extras::*;
use silkroad_protocol::guild_war::{RoleReply, RoleRequest};
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::local_guild::{GuildAck, CREATE_MASK};
use std::time::Duration;
use store::{Change, Raised, Settled};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Same as guild and party invitations.
pub(super) const PROMPT_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn enabled(config: Res<GameConfig>) -> bool {
    config.systems.guild_extras
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Work>()
        .init_resource::<crate::game::exp::HuntingSp>()
        .add_systems(
            Update,
            hunting::credit
                .after(crate::game::exp::receive_experience)
                .before(super::guild::handle)
                .run_if(enabled),
        )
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
        .add_message::<PlayerInputEvent<MercenaryAbilityRequest>>()
        .add_systems(Update, refuse_mercenary_abilities.run_if(enabled))
        .add_message::<PlayerInputEvent<LevelUpRequest>>()
        .add_message::<PlayerInputEvent<AllianceInvite>>()
        .add_message::<PlayerInputEvent<AllianceLeave>>()
        .add_message::<PlayerInputEvent<AllianceExpel>>()
        .add_message::<PlayerInputEvent<RoleRequest>>()
        .add_systems(
            Update,
            (settle, requests, alliances::alliances, history::announce_spent, history::show, election::run)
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
    Role { member: u32, role: u8 },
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
            Self::Role { .. } => client.send(RoleReply::Failure { error }),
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
            Self::Role { member, role } => client.send(RoleReply::Success { guild, member, role }),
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
    directory: Res<Directory>,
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
        if let Settled::Saved(store::Saved { guilds, departure: Some((alliance, change)) }) = &settled {
            for (&entity, (guild, _)) in &directory.0 {
                if guilds.contains(&(*guild as i32)) {
                    // Settlement runs before guild::handle invalidates the old
                    // sheet. Character data can already have cleared the client map.
                    if let Ok((client, player, ..)) = players.get(entity) {
                        if player.character.state == SpawningState::Finished {
                            alliances::notify(&mut queue, entity, client, *guild, *alliance, *change);
                        }
                    }
                }
            }
        }
        let present = players.get_mut(job.player).ok().filter(|(_, player, ..)| player.character.id == job.character);
        match settled {
            Settled::Saved(saved) => {
                queue.sync(saved.guilds);
                if let Some((client, _, points, ..)) = present {
                    if let (Request::Contribute { amount }, Some(mut points)) = (job.request, points) {
                        points.spend(amount);
                    }
                    if let Request::Role { member, role } = job.request {
                        // This client changes the row itself when it reads the reply.
                        queue.knows_role(job.player, member, role);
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
    roles: MessageReader<'w, 's, PlayerInputEvent<RoleRequest>>,
    config: Res<'w, GameConfig>,
}

type Npc = (&'static GameEntity, &'static Position, &'static NPC);

/// The player selected this guild manager and stands near.
fn at_manager(target: Option<&Target>, position: &Position, npcs: &Query<Npc, Without<Player>>, uid: u32) -> bool {
    target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(npc, place, manager)| {
        npc.unique_id == uid
            && manager.option_mask & CREATE_MASK != 0
            && place.gap_to(position) < MAX_TARGET_DISTANCE
    })
}

type Visitor = (&'static Player, &'static Health, &'static Position, Option<&'static Target>);

/// The den menu also enables six unrelated actions. Keep it hidden and refuse
/// purchases and resets without scheduling a wallet or guild-point write.
fn refuse_mercenary_abilities(
    mut incoming: MessageReader<PlayerInputEvent<MercenaryAbilityRequest>>,
    players: Query<(&Client, Visitor)>,
    directory: Res<Directory>,
    npcs: Query<Npc, Without<Player>>,
) {
    // Guild error table 00CD8A19, case 00CD9443.
    const MERCENARY_DENIED: u16 = 0x4c52;
    for event in incoming.read() {
        let Ok((client, (player, health, position, target))) = players.get(event.player) else { continue };
        let error = if player.character.state != SpawningState::Finished {
            BUSY
        } else if health.is_dead() {
            DEAD
        } else if !directory.0.contains_key(&event.player) {
            NO_GUILD
        } else if !target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(npc, place, _)| {
            npc.unique_id == event.input.npc && place.gap_to(position) < MAX_TARGET_DISTANCE
        }) {
            TOO_FAR
        } else {
            // No ability is authorized, even for a guild master.
            MERCENARY_DENIED
        };
        client.send(MercenaryAbilityReply::Failure { error });
    }
}

/// The checks of requests that neither take gold nor items.
#[derive(SystemParam)]
pub(super) struct Visitors<'w, 's> {
    players: Query<'w, 's, Visitor>,
    npcs: Query<'w, 's, Npc, Without<Player>>,
    directory: Res<'w, Directory>,
    pub(super) time: Res<'w, Time>,
}

impl Visitors<'_, '_> {
    /// The account, the character and the guild.
    pub(super) fn check(&self, entity: Entity, npc: Option<u32>) -> Result<(i32, u32, u32), u16> {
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
    for event in input.roles.read().filter(|_| input.config.systems.guild_roles) {
        let RoleRequest { member, role } = event.input;
        let change = i32::try_from(member).map(|member| Change::Role { member, role }).map_err(|_| NO_MEMBER);
        asked.push((event.player, Request::Role { member, role }, change, None));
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

#[cfg(test)]
pub(super) mod tests;
