//! Fortresses: who owns them (385F), returning to the own one (705D), the gates
//! and the taxes at the manager (705E). There is no war yet.
//! See docs/systems/fortress-war.md.
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::chat::guild::Directory;
use crate::chat::limits::Throttle;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, Navmesh};
use crate::game::arena::Contestant;
use crate::game::companions::PetKeeper;
use crate::game::jobs::side_of;
use crate::game::recovery::{gate_position, start_scroll_teleport, Recovery, ReturnPointSave};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::{BalanceWrite, ProgressionWrites, VitalWrites};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::fortress::*;
use silkroad_protocol::inventory::InventoryOperationError;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;
use store::{Order, Settled};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(crate) mod catalog;
mod store;
#[cfg(test)]
mod tests;

/// Local choice. The slider of the client goes from -20 to 20. A negative rate
/// would pay customers out of nothing.
const MAX_RATE: i16 = 20;
/// Local choice. The limit of the client is not known.
const MAX_INTRODUCTION: usize = 100;
/// Local choice. The client only says "cannot return yet".
const RETURN_COOLDOWN: Duration = Duration::from_secs(300);
/// Guilds and alliances change in other systems. This finds it out.
const REFRESH: Duration = Duration::from_secs(10);

pub(super) fn install(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| settings.systems.fortress_war;
    app.init_resource::<Fortresses>()
        .init_resource::<Work>()
        .add_message::<PlayerInputEvent<FortressReturn>>()
        .add_message::<PlayerInputEvent<ManageRequest>>()
        .add_systems(
            Update,
            (refresh, settle, requests, return_home)
                .chain()
                .after(super::inventory::handle_inventory_input)
                .after(super::recovery::begin_gate_travel)
                .run_if(enabled),
        )
        .add_systems(PostUpdate, greet.after(super::join::load_finished).run_if(enabled));
}

/// The client offers the menu through the fortress that the player is in, so
/// only the managers inside get it.
pub(crate) fn npc_options(code: &str) -> u64 {
    if code.contains("_FORTRESS_MANAGER") {
        1 << NPC_MENU_BIT_MANAGER
    } else {
        0
    }
}

/// The guild that owns a fortress.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Holding {
    guild: u32,
    name: String,
    master: String,
    rate: u8,
    introduction: String,
    alliance: u32,
    /// Every guild of the alliance.
    allies: HashSet<u32>,
}

impl Holding {
    fn admits(&self, guild: u32) -> bool {
        self.guild == guild || self.allies.contains(&guild)
    }
}

#[derive(Resource, Default)]
pub(crate) struct Fortresses {
    /// `None` until the first read. Fortresses without an owner are missing.
    owned: Option<BTreeMap<u32, Holding>>,
    reading: Option<Receiver<Option<BTreeMap<u32, Holding>>>>,
    next: Duration,
}

impl Fortresses {
    fn holding(&self, fortress: u32) -> Option<&Holding> {
        self.owned.as_ref()?.get(&fortress)
    }

    fn change(&mut self, fortress: u32, change: impl FnOnce(&mut Holding)) {
        // A read that is under way may still have the old values.
        self.reading = None;
        self.next = Duration::ZERO;
        if let Some(holding) = self.owned.as_mut().and_then(|owned| owned.get_mut(&fortress)) {
            change(holding);
        }
    }

    /// Percent that this shop adds to a purchase and takes from a sale.
    pub(crate) fn rate_at(&self, shop: u32) -> u8 {
        catalog::taxed_by(shop).and_then(|fortress| self.holding(fortress.id)).map_or(0, |holding| holding.rate)
    }

    fn list(&self) -> FortressNews {
        let row = |fortress: &catalog::Fortress| {
            let holding = self.holding(fortress.id).cloned().unwrap_or_default();
            FortressRow {
                fortress: fortress.id,
                guild: holding.name,
                guild_id: holding.guild,
                master: holding.master,
                introduction: holding.introduction,
                alliance: holding.alliance,
                ..Default::default()
            }
        };
        FortressNews::List { fortresses: catalog::FORTRESSES.iter().map(row).collect(), state: TAX_PERIOD, applied: 0 }
    }
}

/// What one trade pays to a fortress. Stored together with the trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tax {
    server: u16,
    fortress: u32,
    /// The owner when the trade began. Taxes for a guild that is gone are not kept.
    guild: u32,
    amount: u64,
}

/// Single precision like 00D1E3F0, so that both sides round alike.
fn tax_on(price: u64, rate: u8) -> u64 {
    ((price as f32 * (f32::from(rate) / 100.)) as u64).min(price)
}

#[derive(SystemParam)]
pub(crate) struct Taxes<'w> {
    fortresses: Option<Res<'w, Fortresses>>,
    directory: Option<Res<'w, Directory>>,
    server: Option<Res<'w, ServerId>>,
}

impl Taxes<'_> {
    /// Takes the tax for a trade that already changed `gold` from `before`.
    /// The client rounds the tax of one piece and multiplies it by the count.
    pub(crate) fn collect(
        &self,
        player: Entity,
        shop: u32,
        pieces: u16,
        before: u64,
        gold: &mut GoldPouch,
    ) -> Result<Option<Tax>, InventoryOperationError> {
        let (Some(fortresses), Some(server), Some(fortress)) =
            (&self.fortresses, &self.server, catalog::taxed_by(shop))
        else {
            return Ok(None);
        };
        let Some(holding) = fortresses.holding(fortress.id) else { return Ok(None) };
        let guild = self.directory.as_ref().and_then(|directory| directory.0.get(&player));
        if guild.is_some_and(|guild| holding.admits(guild.0)) {
            return Ok(None);
        }
        let amount = {
            let pieces = u64::from(pieces.max(1));
            tax_on(gold.amount().abs_diff(before) / pieces, holding.rate) * pieces
        };
        if amount == 0 {
            return Ok(None);
        }
        if gold.amount() < amount {
            return Err(InventoryOperationError::NotEnoughGold);
        }
        gold.spend(amount);
        Ok(Some(Tax { server: server.0, fortress: fortress.id, guild: holding.guild, amount }))
    }
}

/// Who may pass a gate into a fortress. The way out is open to everybody.
#[derive(SystemParam)]
pub(crate) struct Entrance<'w> {
    fortresses: Option<Res<'w, Fortresses>>,
    directory: Option<Res<'w, Directory>>,
}

impl Entrance<'_> {
    pub(crate) fn refusal(&self, player: Entity, bag: &PlayerInventory, gate: u32) -> Option<u16> {
        let fortress = catalog::entered_by(gate)?;
        if side_of(bag).is_some() {
            return Some(codes::GATE_JOB_UNIFORM);
        }
        let holding = self.fortresses.as_ref().and_then(|fortresses| fortresses.holding(fortress.id));
        let guild = self.directory.as_ref().and_then(|directory| directory.0.get(&player));
        match (holding, guild) {
            (Some(holding), Some(guild)) if holding.admits(guild.0) => None,
            _ => Some(codes::GATE_NOT_OWNER),
        }
    }
}

fn refresh(
    mut fortresses: ResMut<Fortresses>,
    mut claimed: Local<bool>,
    settings: Res<GameConfig>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time<Real>>,
) {
    if let Some(reading) = &mut fortresses.reading {
        match reading.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Some(owned)) => {
                *claimed = true;
                fortresses.owned = Some(owned);
            },
            _ => {},
        }
        fortresses.reading = None;
        fortresses.next = time.elapsed() + REFRESH;
    }
    if time.elapsed() < fortresses.next {
        return;
    }
    let (pool, server) = ((**pool).clone(), server.0);
    let owners = (!*claimed).then(|| settings.fortress.owners.clone());
    fortresses.reading = Some(tasks.create_task(async move {
        store::read(&pool, server, owners)
            .await
            .inspect_err(|error| tracing::warn!(%error, "Could not read the fortresses"))
            .ok()
    }));
}

/// The client was sent the list of this session.
#[derive(Component)]
struct Greeted;

fn greet(
    fortresses: Res<Fortresses>,
    players: Query<(Entity, &Client, &Player), Without<Greeted>>,
    mut cmd: Commands,
) {
    if fortresses.owned.is_none() {
        return;
    }
    for (entity, client, player) in &players {
        if player.character.state == SpawningState::Finished {
            client.send(fortresses.list());
            cmd.entity(entity).try_insert(Greeted);
        }
    }
}

enum Pending {
    Plain(Receiver<Settled>),
    /// Levied taxes change the wallet, so the bag and the wallet stay locked.
    Wallet(BalanceWrite<Settled, 1>),
}

struct Job {
    player: Entity,
    character: u32,
    fortress: u32,
    kind: u8,
    result: Pending,
    discarding: bool,
}

#[derive(Resource)]
struct Work {
    jobs: Vec<Job>,
    attempts: Throttle,
    returned: HashMap<u32, Duration>,
}

impl Default for Work {
    fn default() -> Self {
        Self { jobs: Vec::new(), attempts: Throttle::new(5, Duration::from_secs(1)), returned: HashMap::new() }
    }
}

fn settle(
    mut work: ResMut<Work>,
    mut fortresses: ResMut<Fortresses>,
    mut vitals: ResMut<VitalWrites>,
    mut players: Query<(&Client, &Player, &mut GoldPouch, &mut PlayerInventory)>,
    entities: Query<Entity>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    let mut news = Vec::new();
    for i in (0..work.jobs.len()).rev() {
        let job = &mut work.jobs[i];
        let present = entities.contains(job.player);
        if job.discarding {
            // The final save must still skip the fenced balance.
            if !present {
                if let Pending::Wallet(write) = work.jobs.swap_remove(i).result {
                    write.release(&mut vitals);
                }
            }
            continue;
        }
        let result = match &mut job.result {
            Pending::Plain(result) => result,
            Pending::Wallet(write) => &mut write.result,
        };
        let settled = match result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Settled::Unknown,
            Ok(settled) => settled,
        };
        let levy = matches!(job.result, Pending::Wallet(_));
        if levy && settled == Settled::Unknown && present {
            tracing::warn!("Wallet diverged or commit result was lost while levying taxes. Reload required.");
            job.discarding = true;
            disconnect.write(ClientDisconnectedEvent(job.player));
            continue;
        }
        let job = work.jobs.swap_remove(i);
        let fortress = job.fortress;
        let mut player = players.get_mut(job.player).ok().filter(|(_, player, ..)| player.character.id == job.character);
        if let (true, Some((_, _, gold, bag))) = (levy, &mut player) {
            bag.quest_pending = false;
            if let Settled::Levied(amount) = settled {
                gold.gain(amount);
            }
        }
        let reply = match settled {
            Settled::Taxes { rate, income } => ManageReply::Tax { fortress, rate: rate.into(), income },
            Settled::Rate(rate) => {
                fortresses.change(fortress, |holding| holding.rate = rate);
                news.push(FortressNews::TaxRate { fortress, rate: rate.into() });
                ManageReply::Rate { rate: rate.into() }
            },
            Settled::Introduction(text) => ManageReply::Introduction { fortress, text },
            Settled::IntroductionSaved(text) => {
                fortresses.change(fortress, |holding| holding.introduction.clone_from(&text));
                news.push(FortressNews::Introduction { fortress, text });
                ManageReply::IntroductionSaved
            },
            Settled::Levied(amount) => ManageReply::Levied { amount },
            Settled::Refused(error) => ManageReply::Refused { kind: job.kind, error },
            Settled::Unknown => {
                fortresses.change(fortress, |_| {});
                ManageReply::Refused { kind: job.kind, error: codes::WRONG_STATE }
            },
        };
        if let Some((client, ..)) = player {
            client.send(reply);
        }
        if let Pending::Wallet(write) = job.result {
            write.release(&mut vitals);
        }
    }
    for (client, player, ..) in &players {
        // Everybody else gets the list later.
        if player.character.state == SpawningState::Finished {
            for news in &news {
                client.send(news.clone());
            }
        }
    }
}

/// What the database has to do, or the refusal.
fn order(action: &Manage, gold: u64, account: i32) -> Result<Order, u16> {
    match action {
        Manage::Tax { .. } => Ok(Order::Look),
        Manage::SetRate { rate, .. } if (0..=MAX_RATE).contains(rate) => Ok(Order::Rate(*rate as u8)),
        Manage::SetRate { .. } => Err(codes::RATE_NOT_ALLOWED),
        Manage::Levy { amount, .. } if *amount > 0 => Ok(Order::Levy { amount: *amount, gold, account }),
        Manage::Introduction { .. } => Ok(Order::Introduction(None)),
        Manage::SetIntroduction { text, .. } if text.chars().count() > MAX_INTRODUCTION => {
            Err(codes::INTRODUCTION_TOO_LONG)
        },
        Manage::SetIntroduction { text, .. } if !text.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n')) => {
            Ok(Order::Introduction(Some(text.clone())))
        },
        Manage::Schedule { .. } => Err(codes::NO_APPLICATION),
        // Employment, blessings and the cave belong to steps that are not built.
        _ => Err(codes::WRONG_STATE),
    }
}

#[derive(SystemParam)]
struct Saves<'w> {
    progression: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
    server: Res<'w, ServerId>,
}

type Master = (
    &'static Client,
    &'static Player,
    &'static Health,
    &'static Position,
    Option<&'static Target>,
    &'static GoldPouch,
    &'static mut PlayerInventory,
);

fn requests(
    mut requests: MessageReader<PlayerInputEvent<ManageRequest>>,
    mut players: Query<Master, Without<Recovery>>,
    npcs: Query<(&GameEntity, &Position, &NPC), Without<Player>>,
    fortresses: Res<Fortresses>,
    directory: Res<Directory>,
    mut work: ResMut<Work>,
    mut saves: Saves,
    time: Res<Time<Real>>,
) {
    for event in requests.read() {
        let action = &event.input.action;
        let Ok((client, player, health, position, target, gold, mut bag)) = players.get_mut(event.player) else {
            continue;
        };
        let (account, character) = (player.user.id, player.character.id);
        let at_manager = target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(model, place, npc)| {
            model.unique_id == event.input.npc
                && npc.option_mask & (1 << NPC_MENU_BIT_MANAGER) != 0
                && place.gap_to(position) < MAX_TARGET_DISTANCE
        });
        let inside = catalog::at(position.location().region()).map(|fortress| fortress.id);
        let guild = directory.0.get(&event.player).map(|guild| guild.0);
        let allowed = if player.character.state != SpawningState::Finished
            || health.is_dead()
            || !at_manager
            || inside != Some(action.fortress())
            || bag.busy()
            || work.jobs.iter().any(|job| job.player == event.player)
            || !work.attempts.allow(account, time.elapsed())
        {
            Err(codes::WRONG_STATE)
        } else if guild.is_none() || guild != fortresses.holding(action.fortress()).map(|holding| holding.guild) {
            Err(codes::NOT_MASTER)
        } else {
            Ok(())
        };
        if allowed.is_ok() && matches!(action, Manage::Employed { .. }) {
            // Nobody can be employed yet.
            client.send(ManageReply::Employed { mask: 0 });
            continue;
        }
        let refuse = |error| client.send(ManageReply::Refused { kind: action.kind(), error });
        let order = match allowed.and_then(|()| order(action, gold.amount(), account)) {
            Ok(order) => order,
            Err(error) => {
                refuse(error);
                continue;
            },
        };
        let levy = matches!(order, Order::Levy { .. });
        // The transaction checks the rank and the owner again.
        let run = store::run((**saves.pool).clone(), saves.server.0, action.fortress(), character, order);
        let result = if levy {
            let write = saves.progression.enqueue_wallet(&mut saves.vitals, &saves.tasks, account, character, run);
            let Some(write) = write else {
                refuse(codes::WRONG_STATE);
                continue;
            };
            bag.quest_pending = true;
            Pending::Wallet(write)
        } else {
            Pending::Plain(saves.progression.enqueue(&saves.tasks, account, run))
        };
        work.jobs.push(Job {
            player: event.player,
            character,
            fortress: action.fortress(),
            kind: action.kind(),
            result,
            discarding: false,
        });
    }
}

type Traveller = (
    &'static Client,
    &'static mut Player,
    &'static Health,
    &'static PlayerInventory,
    &'static mut Visibility,
    &'static mut GoalTracker,
    &'static mut AgentStateQueue,
    Option<&'static PetKeeper>,
    &'static ActiveStatusEffects,
    Has<Contestant>,
);

/// A match brings its players back itself, and a stunned player cannot use a
/// return scroll either.
fn held(contestant: bool, status: &ActiveStatusEffects) -> bool {
    contestant || status.is_action_blocked()
}

fn return_home(
    mut requests: MessageReader<PlayerInputEvent<FortressReturn>>,
    mut players: Query<Traveller, (Without<Recovery>, Without<ReturnPointSave>)>,
    fortresses: Res<Fortresses>,
    directory: Res<Directory>,
    mut work: ResMut<Work>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    let now = time.elapsed();
    work.returned.retain(|_, at| now < *at + RETURN_COOLDOWN);
    for event in requests.read() {
        let Ok((client, mut player, health, bag, mut visibility, mut goals, mut queue, keeper, status, contestant)) =
            players.get_mut(event.player)
        else {
            continue;
        };
        let guild = directory.0.get(&event.player).map(|guild| guild.0);
        // The client looks for the own guild only, not for its allies.
        let fortress = catalog::get(event.input.fortress)
            .filter(|f| guild.is_some() && fortresses.holding(f.id).map(|holding| holding.guild) == guild);
        let checked = if player.character.state != SpawningState::Finished
            || health.is_dead()
            || bag.busy()
            || held(contestant, status)
            || keeper.is_some_and(PetKeeper::has_cargo)
        {
            Err(codes::RETURN_NOT_ALLOWED)
        } else if side_of(bag).is_some() {
            Err(codes::RETURN_JOB_UNIFORM)
        } else if work.returned.contains_key(&player.character.id) {
            Err(codes::RETURN_NOT_YET)
        } else {
            fortress
                .ok_or(codes::RETURN_NO_FORTRESS)
                .and_then(|f| gate_position(f.return_gate(), &navmesh).ok_or(codes::RETURN_NOT_ALLOWED))
        };
        match checked {
            Ok(destination) => {
                work.returned.insert(player.character.id, now);
                cmd.entity(event.player).try_remove::<PendingReturnScroll>();
                start_scroll_teleport(
                    event.player,
                    client,
                    &mut player,
                    &mut visibility,
                    &mut goals,
                    &mut queue,
                    destination,
                    settings.client_timeout.into(),
                    now,
                    &mut cmd,
                );
            },
            Err(error) => client.send(FortressReturnReply::Failure { error }),
        }
    }
}
