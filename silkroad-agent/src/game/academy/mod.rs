//! Academy: a guardian teaches up to two assistants and five apprentices.
//! `store` holds the rules that must survive a restart, `requests` and
//! `matching` ask for changes, `publish` tells the clients what is different.
use super::party::PartyPeer;
use super::union::Prompts;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::npc::NPC;
use crate::comp::{EntityReference, GameEntity};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::{BalanceWrite, ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::academy::*;
use silkroad_protocol::community::MentorPageRequest;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::oneshot::Receiver;

mod graduation;
pub(crate) mod honor;
mod panel;
mod matching;
mod publish;
mod ranking;
mod requests;
mod rules;
mod shop;
mod store;
pub(crate) mod training;
#[cfg(test)]
mod tests;

use rules::reason;
pub(crate) use shop::HonorSpent;
pub(crate) use store::spend_honor;
use store::{Command, Exit, Founded, Group, Report};

/// Local choice, the same as for a party invitation.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

/// Who waits for the answer to a stored command.
#[derive(Clone, Debug)]
enum Ask {
    Look,
    Invite { candidate: Entity, character: u32 },
    Apply { candidate: Entity, character: u32 },
    Leave,
    Ban,
    Graduate,
    ForceGraduate,
    Notice,
    Publish(AcademyForm),
    Edit(AcademyForm),
    Unpublish(u32),
    Disband,
}

struct Job {
    player: Entity,
    character: u32,
    ask: Ask,
    result: Receiver<Result<Report, sqlx::Error>>,
}

/// The bag is locked and the wallet fenced until this settles.
struct Founding {
    player: Entity,
    character: u32,
    write: BalanceWrite<Founded, 1>,
    discarding: bool,
}

#[derive(Clone, Copy, Debug)]
struct Invite {
    guardian: Entity,
    academy: u32,
    expires_at: Duration,
}

#[derive(Clone, Copy, Debug)]
struct Application {
    request: u32,
    candidate: Entity,
    academy: u32,
    kind: u8,
    expires_at: Duration,
}

#[derive(Resource, Default)]
pub(crate) struct Academies {
    /// Every academy with a member who is online.
    groups: HashMap<u32, Group>,
    /// IDs are never used again, so an older answer cannot bring one back. Kept
    /// while such an answer or a client that was not told yet is left.
    closed: HashSet<u32>,
    /// Sessions whose own academy has been looked up.
    known: HashMap<Entity, u32>,
    /// Why a character is no longer listed. Kept while a client still lists it.
    exits: HashMap<u32, Exit>,
    jobs: Vec<Job>,
    foundings: Vec<Founding>,
    /// By the invited player.
    invites: HashMap<Entity, Invite>,
    /// By the guardian.
    applications: HashMap<Entity, Application>,
    next_request: u32,
    watch: publish::Watch,
}

impl Academies {
    pub(super) fn has_prompt(&self, player: Entity) -> bool {
        self.invites.contains_key(&player)
    }

    fn of(&self, character: u32) -> Option<&Group> {
        self.groups.values().find(|group| group.seat(character).is_some())
    }

    /// Everybody in the academy of this character, also who is offline.
    pub(crate) fn classmates(&self, character: u32) -> Option<Vec<u32>> {
        Some(self.of(character)?.seats.iter().map(|seat| seat.character).collect())
    }

    #[cfg(test)]
    pub(crate) fn admit_for_test(&mut self, characters: &[u32]) {
        let seats: Vec<_> = characters.iter().map(|&id| (id, silkroad_protocol::academy::AcademyRole::Assistant)).collect();
        let group = tests::group(1, &seats);
        self.groups.insert(group.id, group);
    }

    #[cfg(test)]
    pub(crate) fn found_for_test(&mut self, character: u32) {
        let group = tests::group(1, &[(character, silkroad_protocol::academy::AcademyRole::Guardian)]);
        self.groups.insert(group.id, group);
    }

    pub(crate) fn leads(&self, character: u32) -> bool {
        self.led_by(character).is_ok()
    }

    /// The academy that this character leads.
    fn led_by(&self, character: u32) -> Result<&Group, u16> {
        let group = self.of(character).ok_or(reason::NOT_A_MEMBER)?;
        match group.guardian() {
            Some(guardian) if guardian.character == character => Ok(group),
            _ => Err(reason::FAILED),
        }
    }

    /// One change at a time. The place must be known first.
    fn busy(&self, player: Entity) -> bool {
        !self.known.contains_key(&player)
            || self.jobs.iter().any(|job| {
                job.player == player
                    || matches!(job.ask, Ask::Invite { candidate, .. } | Ask::Apply { candidate, .. } if candidate == player)
            })
            || self.foundings.iter().any(|job| job.player == player)
    }

    /// Without this both lists would grow for as long as the server runs.
    fn forget(&mut self) {
        let shown = &self.watch.shown;
        self.exits.retain(|id, _| shown.values().any(|academy| academy.members.iter().any(|member| member.id == *id)));
        // A discarded founding never brings a report.
        if self.jobs.is_empty() && self.foundings.iter().all(|job| job.discarding) {
            self.closed.retain(|id| shown.values().any(|academy| academy.academy == *id));
        }
    }

    fn learn(&mut self, report: Report) {
        for id in report.closed {
            self.closed.insert(id);
            self.groups.remove(&id);
        }
        self.exits.extend(report.exits);
        for group in report.groups {
            let older = self.groups.get(&group.id).is_some_and(|known| known.revision > group.revision);
            if !older && !self.closed.contains(&group.id) {
                self.groups.insert(group.id, group);
            }
        }
    }
}

/// The queue of the account keeps a command behind the saves before it.
#[derive(SystemParam)]
struct Store<'w> {
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

impl Store<'_> {
    fn ask(&mut self, academies: &mut Academies, player: Entity, by: &crate::comp::player::Player, ask: Ask, command: Command) {
        let (pool, character) = ((**self.pool).clone(), by.character.id);
        let result = self.writes.enqueue(&self.tasks, by.user.id, store::run(pool, character, command));
        academies.jobs.push(Job { player, character, ask, result });
    }
}

/// Look up the place of everybody who has entered the world.
fn look_up(
    config: Res<GameConfig>,
    mut academies: ResMut<Academies>,
    players: Query<(Entity, &crate::comp::player::Player), With<crate::comp::net::Client>>,
    mut store: Store,
) {
    let academies = &mut *academies;
    academies.known.retain(|player, _| players.contains(*player));
    if !config.systems.academy {
        return;
    }
    let online: HashSet<u32> = players.iter().map(|(_, player)| player.character.id).collect();
    academies.groups.retain(|_, group| group.seats.iter().any(|seat| online.contains(&seat.character)));
    for (entity, player) in &players {
        if player.character.state == SpawningState::Finished
            && !academies.known.contains_key(&entity)
            && !academies.jobs.iter().any(|job| job.player == entity)
        {
            store.ask(academies, entity, player, Ask::Look, Command::Look);
        }
    }
}

pub(super) fn install(app: &mut App) {
    let local = std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() == Ok("1");
    let fixture = local && std::env::var("SILKROAD_LOCAL_HONOR_TEST").as_deref() == Ok("1");
    app.insert_resource(honor::Fixture(fixture))
        .init_resource::<ranking::Ranking>()
        .init_resource::<training::Training>()
        .init_resource::<HonorSpent>()
        .add_message::<PlayerInputEvent<AcademyRankingRequest>>()
        .add_message::<PlayerInputEvent<AcademyPassBuff>>()
        .add_systems(PreUpdate, shop::advertise)
        .add_systems(Update, honor::sync.after(requests::settle))
        .add_systems(Update, (ranking::refresh, ranking::serve).chain());
    app.add_message::<PlayerInputEvent<PanelQuery>>()
        .add_message::<graduation::GraduationXp>()
        .add_systems(Update, graduation::grant_xp.after(requests::settle))
        .add_systems(Last, panel::serve.before(crate::net::despawn_disconnected))
        .init_resource::<Academies>()
        .add_message::<PlayerInputEvent<MentorPageRequest>>()
        .add_message::<PlayerInputEvent<AcademyFound>>()
        .add_message::<PlayerInputEvent<AcademyDisband>>()
        .add_message::<PlayerInputEvent<AcademyInvite>>()
        .add_message::<PlayerInputEvent<AcademyBan>>()
        .add_message::<PlayerInputEvent<AcademyLeave>>()
        .add_message::<PlayerInputEvent<AcademyGraduate>>()
        .add_message::<PlayerInputEvent<AcademyForceGraduate>>()
        .add_message::<PlayerInputEvent<AcademyNotice>>()
        .add_message::<PlayerInputEvent<AcademyPublish>>()
        .add_message::<PlayerInputEvent<AcademyEdit>>()
        .add_message::<PlayerInputEvent<AcademyUnpublish>>()
        .add_message::<PlayerInputEvent<AcademyApply>>()
        .add_message::<PlayerInputEvent<AcademyApplicantAnswer>>()
        .add_systems(
            Update,
            (
                requests::settle,
                requests::settle_foundings,
                shop::settle_spent,
                look_up,
                training::serve,
                (requests::commands, requests::found, requests::answers, requests::invite).chain(),
                (matching::answers, matching::apply, matching::list).chain(),
            )
                .chain()
                .after(super::union::requests)
                .in_set(super::union::Invitations),
        )
        .add_systems(Last, publish::publish.before(crate::net::despawn_disconnected));
}
