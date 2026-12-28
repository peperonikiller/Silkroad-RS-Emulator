//! Fortresses: who owns them (385F), returning to the own one (705D), the gates,
//! the taxes at the manager, the application at the official and the pulley of a
//! gate (705E). `war` runs the war itself.
//! See docs/systems/fortress-war.md.
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::chat::guild::{Directory, Queue};
use crate::chat::guild_extras::Spent;
use crate::chat::limits::Throttle;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::{FortressConfig, GameConfig};
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, Navmesh};
use crate::game::arena::Contestant;
use crate::game::companions::PetKeeper;
use crate::game::events::schedule::Opening;
use crate::game::instance::{CaveCall, CaveFee, Caves};
use crate::game::jobs::side_of;
use crate::game::recovery::{gate_position, start_scroll_teleport, Recovery, ReturnPointSave};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, BalanceWrite, ProgressionWrites, VitalWrites};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use chrono::{Datelike, NaiveDateTime, Timelike};
use silkroad_game_base::SpawningState;
use silkroad_protocol::fortress::*;
use silkroad_protocol::inventory::{InventoryOperationError, ItemUseRequest};
use silkroad_protocol::spawn::STRUCTURE_OPEN;
use silkroad_protocol::world::{RebirthRequest, NPC_MENU_BIT_SHOP};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;
use production::{Claim, Make, Room, MAKERS, SMITH};
use store::{Order, Purse, Settled, Start};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};
use upgrades::{Care, Works, AIDE, BUILDERS};

mod blessing;
mod campaign;
mod cave;
pub(crate) mod catalog;
pub(crate) mod fallen;
pub(crate) mod field;
pub(crate) mod guards;
mod production;
pub(crate) mod ranks;
#[cfg(feature = "riding-horses")]
pub(crate) mod siege;
pub(crate) mod sites;
mod store;
pub(crate) mod structures;
mod towers;
mod upgrades;
pub(crate) mod war;
#[cfg(test)]
mod cave_tests;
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
    #[cfg(feature = "riding-horses")]
    install_siege(app);
    app.init_resource::<Fortresses>()
        .init_resource::<Work>()
        .init_resource::<war::Wars>()
        .init_resource::<guards::Hiring>()
        .init_resource::<production::Deliveries>()
        .init_resource::<blessing::Blessings>()
        .init_resource::<Spent>()
        .add_message::<PlayerInputEvent<FortressReturn>>()
        .add_message::<PlayerInputEvent<ManageRequest>>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<PlayerInputEvent<RebirthRequest>>()
        .init_resource::<Caves>()
        .add_message::<CaveCall>()
        .add_message::<CaveFee>()
        .add_message::<crate::event::EntityDeath>()
        .add_message::<crate::event::DamageReceiveEvent>()
        .add_systems(
            Update,
            (
                refresh,
                settle,
                blessing::bless,
                production::deliver,
                cave::collect,
                cave::watch,
                requests,
                give_back,
                return_home,
            )
                .chain()
                .after(super::inventory::handle_inventory_input)
                .after(super::recovery::begin_gate_travel)
                .run_if(enabled),
        )
        .add_systems(Update, staff.after(refresh).run_if(enabled))
        .add_systems(
            Update,
            (guards::hire, guards::hired, field::employ, guards::fall, guards::leave)
                .chain()
                .after(war::run)
                .after(super::inventory::handle_item_use_input)
                .run_if(enabled),
        )
        .add_systems(
            Update,
            (ranks::score, sites::build, sites::repair, war::run, towers::strike, sites::clear, fallen::wait, war::people, war::evict, structures::doors)
                .chain()
                .after(return_home)
                .after(super::damage::handle_damage)
                .after(super::inventory::handle_item_use_input)
                .run_if(enabled),
        )
        .add_systems(PostUpdate, greet.after(super::join::load_finished).run_if(enabled));
}

#[cfg(feature = "riding-horses")]
fn install_siege(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| settings.systems.fortress_war && settings.systems.siege_vehicles;
    app.init_resource::<crate::game::mounts::Rides>()
        .init_resource::<siege::Crews>()
        .add_message::<PlayerInputEvent<silkroad_protocol::mounts::CompanionRequest>>()
        .add_message::<PlayerInputEvent<silkroad_protocol::movement::PlayerMovementRequest>>()
        .add_systems(
            Update,
            (siege::board, siege::bombard)
                .chain()
                .after(guards::leave)
                .after(war::run)
                .after(super::inventory::handle_item_use_input)
                .run_if(enabled),
        );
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

/// The menus of the war. Only fortresses that take part have them.
pub(crate) fn war_options(npc: u32, code: &str, settings: &FortressConfig) -> u64 {
    let has = |fortress: Option<&catalog::Fortress>| fortress.is_some_and(|fortress| settings.takes_part(fortress.id));
    if has(catalog::official(npc)) {
        1 << NPC_MENU_BIT_OFFICIAL
    } else if has(catalog::of_pulley(code)) {
        1 << NPC_MENU_BIT_PULLEY
    } else {
        0
    }
}

/// Battle aide and smith serve nobody until the guild that owns the fortress
/// employs them.
fn staff(fortresses: Res<Fortresses>, settings: Res<GameConfig>, mut npcs: Query<(&GameEntity, &mut NPC)>) {
    for (entity, mut npc) in &mut npcs {
        let aide = catalog::of_aide(entity.ref_id).map(|one| (one, AIDE, 1 << NPC_MENU_BIT_AIDE | 1 << NPC_MENU_BIT_SHOP));
        let smith = || catalog::of_smith(entity.ref_id).map(|one| (one, SMITH, 1 << NPC_MENU_BIT_SMITH));
        let Some((fortress, who, services)) = aide.or_else(smith) else { continue };
        let holding = fortresses.holding(fortress.id).filter(|_| settings.fortress.takes_part(fortress.id));
        let employed = holding.is_some_and(|holding| holding.employed & who != 0);
        let mask: u64 = if employed { npc.option_mask | services } else { npc.option_mask & !services };
        if npc.option_mask != mask {
            npc.option_mask = mask;
        }
    }
}

/// A guild that applied for the next war, or for the one that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Applicant {
    guild: u32,
    fortress: u32,
    side: WarSide,
    /// 0 for none.
    alliance: u32,
}

/// What the database knows.
#[derive(Clone, Debug, Default, PartialEq)]
struct Snapshot {
    owned: BTreeMap<u32, Holding>,
    /// Fortresses that were taken in the war that runs. `None` if the guild
    /// that took one is gone.
    taken: BTreeMap<u32, Option<Holding>>,
    applicants: Vec<Applicant>,
    /// The beginning of the last war for each fortress that is over.
    over: BTreeMap<u32, NaiveDateTime>,
    works: Works,
    guards: Vec<guards::Post>,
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
    /// Bits of the employed people.
    employed: u8,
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
    taken: BTreeMap<u32, Option<Holding>>,
    applicants: Vec<Applicant>,
    over: BTreeMap<u32, NaiveDateTime>,
    works: Works,
    guards: Vec<guards::Post>,
    reading: Option<Receiver<Option<Snapshot>>>,
    next: Duration,
}

impl Fortresses {
    fn adopt(&mut self, snapshot: Snapshot) {
        // A read that is under way may still have the old values.
        self.reading = None;
        self.owned = Some(snapshot.owned);
        self.taken = snapshot.taken;
        self.applicants = snapshot.applicants;
        self.over = snapshot.over;
        self.works = snapshot.works;
        self.guards = snapshot.guards;
    }

    /// Who holds the fortress now. In a war that can be somebody else than the
    /// owner, who keeps the taxes and the manager until the end.
    fn holder(&self, fortress: u32) -> Option<&Holding> {
        match self.taken.get(&fortress) {
            Some(holding) => holding.as_ref(),
            None => self.holding(fortress),
        }
    }

    /// The guilds in the war for a fortress and their alliances. Guilds that
    /// applied to defend need an alliance with the owner or the holder.
    fn fighting(&self, fortress: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        let (owner, holder) = (self.holding(fortress), self.holder(fortress));
        let friend = move |guild| [owner, holder].into_iter().flatten().any(|holding| holding.admits(guild));
        let applicants = self
            .applicants
            .iter()
            .filter(move |one| one.fortress == fortress && (one.side == WarSide::Siege || friend(one.guild)))
            .map(|one| (one.guild, one.alliance));
        [owner, holder].into_iter().flatten().map(|holding| (holding.guild, holding.alliance)).chain(applicants)
    }

    /// Allies are on one side. `None` for a guild that is not in this war.
    fn side(&self, fortress: u32, guild: u32) -> Option<u64> {
        let (_, alliance) = self.fighting(fortress).find(|(one, _)| *one == guild)?;
        Some(if self.holder(fortress).is_some_and(|holder| holder.admits(guild)) {
            structures::DEFENDERS
        } else if alliance != 0 {
            1 << 32 | u64::from(alliance)
        } else {
            guild.into()
        })
    }

    fn defenders(&self, fortress: u32) -> Vec<u32> {
        let mut guilds: Vec<_> = self
            .fighting(fortress)
            .map(|(guild, _)| guild)
            .filter(|guild| self.side(fortress, *guild) == Some(structures::DEFENDERS))
            .collect();
        guilds.sort_unstable();
        guilds.dedup();
        guilds
    }

    /// See `FortressConfig::next_war`.
    fn next_war(&self, settings: &FortressConfig, fortress: u32, now: NaiveDateTime) -> Option<Opening> {
        settings.next_war(fortress, self.over.get(&fortress).copied(), now)
    }

    fn due_war(&self, settings: &FortressConfig, fortress: u32, now: NaiveDateTime) -> Option<Opening> {
        settings.due_war(fortress, self.over.get(&fortress).copied(), now)
    }

    /// Whether there is or will be a war for this fortress.
    fn awaits_war(&self, settings: &FortressConfig, fortress: u32, now: NaiveDateTime) -> bool {
        self.due_war(settings, fortress, now).is_some() || self.next_war(settings, fortress, now).is_some()
    }

    fn application(&self, guild: Option<u32>) -> Option<&Applicant> {
        self.applicants.iter().find(|one| Some(one.guild) == guild)
    }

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

    fn list(&self, guild: Option<u32>, wars: &war::Wars, settings: &FortressConfig) -> FortressNews {
        let row = |fortress: &catalog::Fortress| {
            let holding = self.holder(fortress.id).cloned().unwrap_or_default();
            let (entry, heart) = wars.countdowns(fortress.id);
            FortressRow {
                fortress: fortress.id,
                guild: holding.name,
                guild_id: holding.guild,
                master: holding.master,
                introduction: holding.introduction,
                alliance: holding.alliance,
                entry,
                heart,
                ..Default::default()
            }
        };
        FortressNews::List {
            fortresses: catalog::FORTRESSES.iter().map(row).collect(),
            state: wars.state(settings, self),
            applied: self.application(guild).map_or(0, |one| one.fortress),
        }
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
    wars: Option<Res<'w, war::Wars>>,
}

impl Entrance<'_> {
    /// Goods stay outside, because the war sends people away without asking.
    pub(crate) fn refusal(
        &self,
        player: Entity,
        bag: &PlayerInventory,
        pets: Option<&PetKeeper>,
        gate: u32,
    ) -> Option<u16> {
        let fortress = catalog::entered_by(gate)?;
        if side_of(bag).is_some() {
            return Some(codes::GATE_JOB_UNIFORM);
        }
        if pets.is_some_and(PetKeeper::has_cargo) {
            return Some(super::caves::WITH_TRANSPORT);
        }
        let guild = self.directory.as_ref().and_then(|directory| directory.0.get(&player));
        let side = self.fortresses.as_ref().zip(guild).and_then(|(all, guild)| all.side(fortress.id, guild.0));
        if let Some(entry) = self.wars.as_ref().and_then(|wars| wars.entry(fortress, side, player)) {
            return entry.err();
        }
        let holding = self.fortresses.as_ref().and_then(|fortresses| fortresses.holding(fortress.id));
        match (holding, guild) {
            (Some(holding), Some(guild)) if holding.admits(guild.0) => None,
            _ => Some(codes::GATE_NOT_OWNER),
        }
    }
}

/// What `B045` shows of a fortress besides the menu.
#[derive(SystemParam)]
pub(crate) struct Menus<'w, 's> {
    fortresses: Option<Res<'w, Fortresses>>,
    structures: Query<'w, 's, &'static structures::Structure>,
}

impl Menus<'_, '_> {
    pub(crate) fn tax(&self, shop: u32) -> i16 {
        self.fortresses.as_ref().map_or(0, |fortresses| fortresses.rate_at(shop).into())
    }

    /// The gate that this pulley moves: 2 open, 0 closed or gone.
    pub(crate) fn gate_state(&self, pulley: &Position) -> u16 {
        let fortress = catalog::at(pulley.location().region());
        let gate = fortress.and_then(|fortress| structures::gate_near(pulley, fortress.id));
        let gate = self.structures.iter().find(|structure| Some(structure.id) == gate);
        gate.map_or(0, |gate| gate.state).min(STRUCTURE_OPEN) & STRUCTURE_OPEN
    }
}

fn refresh(
    mut fortresses: ResMut<Fortresses>,
    mut claimed: Local<bool>,
    wars: Res<war::Wars>,
    settings: Res<GameConfig>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time<Real>>,
) {
    if let Some(reading) = &mut fortresses.reading {
        match reading.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Some(snapshot)) => {
                *claimed = true;
                fortresses.adopt(snapshot);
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
    let now = wars.now();
    // `war` alone changes the rows of a war that it knows.
    let peace = (!wars.busy()).then_some(now);
    let start = (!*claimed).then(|| Start {
        owners: settings.fortress.owners.clone(),
        fortresses: settings.fortress.fortresses.iter().map(|name| *name as u32).collect(),
        opening: settings.fortress.schedule.current(now),
    });
    fortresses.reading = Some(tasks.create_task(async move {
        store::read(&pool, server, peace, start)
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
    directory: Res<Directory>,
    wars: Res<war::Wars>,
    settings: Res<GameConfig>,
    players: Query<(Entity, &Client, &Player), Without<Greeted>>,
    mut cmd: Commands,
) {
    if fortresses.owned.is_none() {
        return;
    }
    for (entity, client, player) in &players {
        if player.character.state == SpawningState::Finished {
            let guild = directory.0.get(&entity).map(|guild| guild.0);
            client.send(fortresses.list(guild, &wars, &settings.fortress));
            cmd.entity(entity).try_insert(Greeted);
        }
    }
}

enum Pending {
    Plain(Receiver<Settled>),
    /// Levied taxes and the fee of a siege change the wallet, so the bag and
    /// the wallet stay locked.
    Wallet(BalanceWrite<Settled, 1>),
}

struct Job {
    player: Entity,
    character: u32,
    fortress: u32,
    /// `None` if nobody asked for it.
    kind: Option<u8>,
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
    mut players: Query<(Entity, &Client, &Player, &mut GoldPouch, &mut PlayerInventory, &Position)>,
    directory: Res<Directory>,
    mut spent: ResMut<Spent>,
    mut blessings: ResMut<blessing::Blessings>,
    time: Res<Time<Real>>,
    entities: Query<Entity>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    caves: Res<Caves>,
    mut calls: MessageWriter<CaveCall>,
) {
    let mut news = Vec::new();
    // The guild, who did it, and what the others of the guild are told.
    let mut whispers = Vec::new();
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
        let wallet = matches!(job.result, Pending::Wallet(_));
        if wallet && settled == Settled::Unknown && present {
            tracing::warn!("Wallet diverged or commit result was lost at a fortress. Reload required.");
            job.discarding = true;
            disconnect.write(ClientDisconnectedEvent(job.player));
            continue;
        }
        let job = work.jobs.swap_remove(i);
        let fortress = job.fortress;
        let mut player = players.get_mut(job.player).ok().filter(|(_, _, player, ..)| player.character.id == job.character);
        if let (true, Some((_, _, _, gold, bag, _))) = (wallet, &mut player) {
            bag.quest_pending = false;
            match settled {
                Settled::Levied(amount) => gold.gain(amount),
                Settled::Refunded { fee, .. } => {
                    let after = gold.amount().saturating_add(fee);
                    gold.transfer(after);
                },
                Settled::Enrolled { paid, .. }
                | Settled::Employed { paid, .. }
                | Settled::Improved { paid, .. }
                | Settled::Blessed { paid, .. }
                | Settled::Producing { paid, .. } => gold.spend(paid),
                Settled::CavePaid { .. } => gold.spend(cave::GOLD),
                _ => {},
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
            Settled::Spending(rows) => ManageReply::Spending(rows),
            Settled::Enrolled { applicant, .. } => {
                let side = applicant.side;
                fortresses.reading = None;
                fortresses.applicants.retain(|one| one.guild != applicant.guild);
                fortresses.applicants.push(applicant);
                whispers.push((applicant.guild, Some(job.player), FortressNews::Applied { fortress, side }));
                ManageReply::Applied { fortress, side }
            },
            Settled::Withdrawn { guild, side } | Settled::Refunded { guild, side, .. } => {
                fortresses.reading = None;
                fortresses.applicants.retain(|one| one.guild != guild);
                // The reply tells the master who asked.
                let told = job.kind.map(|_| job.player);
                whispers.push((guild, told, FortressNews::ApplicationCancelled { fortress, side }));
                ManageReply::ApplicationCancelled { fortress, side }
            },
            Settled::Caves { created } => {
                let guild = directory.0.get(&job.player).map(|guild| guild.0);
                let (people, paid) = caves.window(fortress, guild, job.character);
                ManageReply::Cave { created, people, paid }
            },
            // `instance::cave` answers these two.
            Settled::CaveOpened { guild } => {
                calls.write(CaveCall::Open { player: job.player, fortress, guild });
                continue;
            },
            Settled::CavePaid { guild } => {
                spent.0.push(guild);
                calls.write(CaveCall::Enter { player: job.player, character: job.character, fortress, guild, paid: true });
                if let Pending::Wallet(write) = job.result {
                    write.release(&mut vitals);
                }
                continue;
            },
            Settled::Employed { guild, mask, .. } => {
                fortresses.change(fortress, |holding| holding.employed = mask);
                spent.0.push(guild);
                whispers.push((guild, Some(job.player), FortressNews::Employed { fortress, mask }));
                ManageReply::Hired { mask }
            },
            Settled::Improved { guild, structure, now, branch, .. } => {
                fortresses.change(fortress, |_| {});
                fortresses.works.insert((fortress, structure), now);
                // The client guesses the new form of a tower wrong.
                whispers.push((guild, None, upgrades::rows(&fortresses.works, fortress)));
                match branch {
                    Some(branch) => {
                        spent.0.push(guild);
                        ManageReply::Upgraded { fortress, structure, branch }
                    },
                    None => {
                        let health = upgrades::form(now.ref_id).map_or(0, |form| form.health);
                        ManageReply::Repaired { fortress, structure, health }
                    },
                }
            },
            Settled::Blessed { guild, blessing, .. } => {
                spent.0.push(guild);
                blessings.receive(blessing, time.elapsed());
                ManageReply::Blessed
            },
            Settled::Goods(goods) => ManageReply::Goods { fortress, goods },
            Settled::Producing { guild, item, count, seconds, .. } => {
                spent.0.push(guild);
                ManageReply::ProductionStarted { fortress, item, count, remaining: seconds.into() }
            },
            Settled::Stopped { item } => ManageReply::ProductionStopped { fortress, item },
            Settled::Refused(error) => ManageReply::Refused { kind: job.kind.unwrap_or_default(), error },
            Settled::Unknown => {
                fortresses.change(fortress, |_| {});
                ManageReply::Refused { kind: job.kind.unwrap_or_default(), error: codes::WRONG_STATE }
            },
        };
        if let Some((_, client, ..)) = player.filter(|_| job.kind.is_some()) {
            client.send(reply);
        }
        if let Pending::Wallet(write) = job.result {
            write.release(&mut vitals);
        }
    }
    for (entity, client, player, .., position) in &players {
        // Everybody else gets the list later.
        if player.character.state == SpawningState::Finished {
            for news in &news {
                client.send(news.clone());
            }
            let guild = directory.0.get(&entity).map(|guild| guild.0);
            let inside = catalog::at(position.location().region()).map(|fortress| fortress.id);
            for (_, _, news) in whispers.iter().filter(|(own, from, _)| Some(*own) == guild && *from != Some(entity)) {
                // The window with the structures opens only inside.
                if !matches!(news, FortressNews::Structures { fortress, .. } if inside != Some(*fortress)) {
                    client.send(news.clone());
                }
            }
        }
    }
}

/// What the database has to do, or the refusal.
fn order(action: &Manage, gold: u64, account: i32, awaits_war: bool) -> Result<Order, u16> {
    match action {
        Manage::Tax { .. } => Ok(Order::Look),
        Manage::Spending { .. } => Ok(Order::Spending),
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
        Manage::Apply { side, fortress } => {
            let fortress = catalog::get(*fortress).ok_or(codes::NO_FORTRESS)?;
            Ok(Order::Enrol { side: *side, fee: fortress.fee, seats: fortress.guilds, gold, account })
        },
        Manage::CancelApplication { side, .. } if !awaits_war => {
            Ok(Order::Refund { side: *side, purse: Purse { gold, account } })
        },
        Manage::CancelApplication { side, .. } => Ok(Order::Withdraw { side: *side }),
        Manage::Cave { .. } => Ok(Order::CountCaves),
        Manage::OpenCave { .. } => Ok(Order::OpenCave),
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

/// What the war knows about a request.
#[derive(SystemParam)]
struct Campaign<'w, 's> {
    fortresses: Res<'w, Fortresses>,
    wars: Res<'w, war::Wars>,
    settings: Res<'w, GameConfig>,
    directory: Res<'w, Directory>,
    ranks: Res<'w, Queue>,
    blessings: Res<'w, blessing::Blessings>,
    time: Res<'w, Time<Real>>,
    caves: Res<'w, Caves>,
    structures: Query<'w, 's, (&'static GameEntity, &'static mut structures::Structure)>,
}

impl Campaign<'_, '_> {
    /// The checks that need no database.
    fn refusal(&self, player: Entity, character: u32, action: &Manage) -> Option<u16> {
        let fortress = action.fortress().unwrap_or_default();
        let guild = self.directory.0.get(&player).map(|guild| guild.0);
        let settings = &self.settings.fortress;
        match action {
            Manage::Applications => None,
            Manage::Apply { .. } | Manage::CancelApplication { .. } => {
                let applies = matches!(action, Manage::Apply { .. });
                if applies && !settings.takes_part(fortress) {
                    return Some(codes::NO_FORTRESS);
                }
                // Cancelling ends only when the war begins.
                if applies && !self.wars.takes_applications(settings, &self.fortresses, fortress) || self.wars.settling(fortress) {
                    return Some(codes::NOT_APPLICATION_PERIOD);
                }
                let Some(guild) = guild else { return Some(codes::NO_GUILD) };
                if !self.ranks.is_master(player) {
                    return Some(codes::NOT_MASTER);
                }
                // Row 84 of the help. No text of the client fits it.
                (applies && self.ranks.wages_war(guild)).then_some(codes::WRONG_STATE)
            },
            Manage::Gate { .. } => {
                if !self.wars.rages(fortress) {
                    return Some(codes::WRONG_STATE);
                }
                let holds = guild.is_some() && guild == self.fortresses.holder(fortress).map(|holder| holder.guild);
                let leads = self.ranks.leads_battles(player, character);
                (!holds || !leads).then_some(codes::MAY_NOT_OPERATE)
            },
            Manage::StructureTimes { .. } | Manage::Upgrade { .. } | Manage::Repair { .. } => {
                let holding = self.fortresses.holding(fortress).filter(|holding| Some(holding.guild) == guild);
                let builds = self.ranks.siege_role(player, character) & BUILDERS != 0;
                let Some(holding) = holding.filter(|_| builds) else { return Some(codes::NO_PERMISSION) };
                if self.wars.settling(fortress) {
                    return Some(codes::NOT_DURING_WAR);
                }
                (holding.employed & AIDE == 0).then_some(codes::WRONG_STATE)
            },
            Manage::Goods { .. }
            | Manage::Produce { .. }
            | Manage::StopProduction { .. }
            | Manage::Collect { .. } => {
                let holding = self.fortresses.holding(fortress).filter(|holding| Some(holding.guild) == guild);
                let orders = matches!(action, Manage::Goods { .. }) || self.ranks.siege_role(player, character) & MAKERS != 0;
                let Some(holding) = holding.filter(|_| orders) else { return Some(codes::NO_PERMISSION) };
                if self.wars.settling(fortress) {
                    return Some(codes::NOT_DURING_WAR);
                }
                (holding.employed & SMITH == 0).then_some(codes::WRONG_STATE)
            },
            _ if guild.is_none() || guild != self.fortresses.holding(fortress).map(|holding| holding.guild) => {
                Some(codes::NOT_MASTER)
            },
            Manage::Schedule { .. } => None,
            Manage::Bless { .. } if self.ranks.siege_role(player, character) & silkroad_protocol::guild_war::role::COMMANDER == 0 => Some(codes::NOT_MASTER),
            _ if self.wars.settling(fortress) => Some(codes::NOT_DURING_WAR),
            Manage::OpenCave { .. } => self.cave_refusal(player, fortress, true),
            Manage::EnterCave { .. } => self.cave_refusal(player, fortress, false),
            _ => None,
        }
    }

    /// The answers that need no database.
    fn look(&self, player: Entity, served: u32, action: &Manage) -> Option<Result<ManageReply, u16>> {
        let settings = &self.settings.fortress;
        let now = self.wars.now();
        Some(match action {
            Manage::Employed { fortress } => {
                let mask = self.fortresses.holding(*fortress).map_or(0, |holding| holding.employed);
                Ok(ManageReply::Employed { mask })
            },
            Manage::StructureTimes { fortress } => {
                let times = upgrades::times(&self.fortresses.works, *fortress, now);
                Ok(ManageReply::StructureTimes { fortress: *fortress, times })
            },
            Manage::Schedule { fortress } => {
                let fought = settings.takes_part(*fortress);
                let day = |opening: Option<Opening>| {
                    opening.filter(|_| fought).map_or_else(WarDay::default, |opening| war_day(opening.start))
                };
                let due = self.fortresses.due_war(settings, *fortress, now);
                let next = due.or_else(|| self.fortresses.next_war(settings, *fortress, now));
                Ok(ManageReply::Schedule {
                    previous: day(settings.schedule.previous(now)),
                    next: day(next),
                    applied: self.fortresses.applicants.iter().any(|one| one.fortress == *fortress),
                })
            },
            Manage::Applications => {
                let guild = self.directory.0.get(&player).map(|guild| guild.0);
                let war = self.fortresses.next_war(settings, served, now);
                let times = war.zip(self.wars.applications(settings, &self.fortresses, served));
                times.ok_or(codes::NOT_APPLICATION_PERIOD).map(|(war, time)| ManageReply::Applications {
                    war: [war_time(war.start), war_time(war.end)],
                    application: [war_time(time.start), war_time(time.end)],
                    applied: self.fortresses.application(guild).map(|one| (one.fortress, one.side)),
                })
            },
            _ => return None,
        })
    }

    /// What only the owner of a fortress can buy, if this is such a request.
    fn purchase(&self, action: &Manage, purse: Purse, level: u8) -> Option<Result<Order, u16>> {
        let care = |fortress: u32, structure: u32, care: Care| {
            let place = structures::places(fortress).find(|place| place.id == structure);
            let place = place.filter(|place| !place.kind.is_put_up()).ok_or(codes::WRONG_STATE)?;
            Ok(Order::Care { structure, seen: upgrades::stored(&self.fortresses.works, place), care, purse })
        };
        let make = |make| Ok(Order::Make { make, now: self.wars.now(), purse });
        let settings = &self.settings.fortress;
        Some(match *action {
            // The trainer would have nothing to do.
            Manage::Employ { fortress, npc: npc @ (AIDE | SMITH) } if settings.takes_part(fortress) => {
                let (gold, points) = (settings.employment_gold, settings.employment_points);
                Ok(Order::Employ { npc, gold, points, purse })
            },
            Manage::Upgrade { fortress, structure, branch } => {
                care(fortress, structure, Care::Upgrade { branch, level, now: self.wars.now() })
            },
            Manage::Repair { fortress, structure } => care(fortress, structure, Care::Repair),
            Manage::Bless { fortress, buff } => self
                .blessings
                .choose(fortress, buff, self.time.elapsed())
                .map(|blessing| Order::Bless { blessing, purse }),
            Manage::Goods { .. } => make(Make::Look),
            Manage::Produce { item, count, .. } => make(Make::Start { item, count }),
            Manage::StopProduction { item, .. } => make(Make::Stop { item }),
            _ => return None,
        })
    }

    /// Opens or closes the gate at this pulley. The news is for everybody else
    /// inside. Nothing changes if somebody else was faster.
    fn pull(&mut self, fortress: u32, state: u16, pulley: &Position) -> Result<(ManageReply, Option<FortressNews>), u16> {
        let gate = structures::gate_near(pulley, fortress).ok_or(codes::WRONG_STATE)?;
        let (entity, mut structure) = self
            .structures
            .iter_mut()
            .find(|(_, structure)| structure.id == gate && structure.stands())
            .filter(|_| matches!(state, 0 | STRUCTURE_OPEN))
            .ok_or(codes::WRONG_STATE)?;
        let news = (structure.state != state).then(|| {
            structure.state = state;
            structure.news(entity.unique_id)
        });
        Ok((ManageReply::Gate { fortress, structure: gate, state }, news))
    }
}

fn war_time(at: NaiveDateTime) -> WarTime {
    WarTime { month: at.month() as u8, day: at.day() as u8, hour: at.hour() as u8, minute: at.minute() as u8 }
}

fn war_day(at: NaiveDateTime) -> WarDay {
    let WarTime { month, day, hour, minute } = war_time(at);
    WarDay { month, day, weekday: at.weekday().num_days_from_sunday() as u8, hour, minute }
}

#[cfg(not(test))]
fn goods_item(id: u32) -> Option<&'static silkroad_data::itemdata::RefItemData> {
    crate::world::WorldData::items().find_id(id)
}

/// The tests have no game data.
#[cfg(test)]
use tests::goods_item;

type Master = (
    Entity,
    &'static Client,
    &'static Player,
    &'static Health,
    &'static Position,
    Option<&'static Target>,
    &'static GoldPouch,
    &'static mut PlayerInventory,
    Option<&'static Leveled>,
);

fn requests(
    mut requests: MessageReader<PlayerInputEvent<ManageRequest>>,
    mut players: Query<Master, Without<Recovery>>,
    npcs: Query<(&GameEntity, &Position, &NPC), Without<Player>>,
    mut campaign: Campaign,
    mut work: ResMut<Work>,
    mut deliveries: ResMut<production::Deliveries>,
    mut saves: Saves,
    time: Res<Time<Real>>,
    mut calls: MessageWriter<CaveCall>,
) {
    for event in requests.read() {
        let action = &event.input.action;
        if matches!(action, Manage::LeaveCave { .. }) {
            // From inside the cave, where `instance::cave` answers.
            continue;
        }
        let Ok((_, client, player, health, position, target, gold, mut bag, level)) = players.get_mut(event.player) else {
            continue;
        };
        let (account, character) = (player.user.id, player.character.id);
        // These come from the bar of a selected guard or structure, without an NPC.
        // Both stand only in a war, and then the client has a text against it.
        if let Manage::Dismiss { fortress } | Manage::Remove { fortress } = action {
            let error = if campaign.wars.settling(*fortress) { codes::NOT_DURING_WAR } else { codes::WRONG_STATE };
            client.send(ManageReply::Refused { kind: action.kind(), error });
            continue;
        }
        let menu = match action {
            Manage::Applications | Manage::Apply { .. } | Manage::CancelApplication { .. } => NPC_MENU_BIT_OFFICIAL,
            Manage::Gate { .. } => NPC_MENU_BIT_PULLEY,
            Manage::StructureTimes { .. } | Manage::Upgrade { .. } | Manage::Repair { .. } => NPC_MENU_BIT_AIDE,
            Manage::Goods { .. }
            | Manage::Produce { .. }
            | Manage::StopProduction { .. }
            | Manage::Collect { .. } => NPC_MENU_BIT_SMITH,
            _ => NPC_MENU_BIT_MANAGER,
        };
        let desk = target.and_then(|target| npcs.get(target.entity()).ok()).filter(|(model, place, npc)| {
            model.unique_id == event.input.npc
                && npc.option_mask & (1 << menu) != 0
                && place.gap_to(position) < MAX_TARGET_DISTANCE
        });
        // An official stands in a town and serves one fortress. The others
        // serve the fortress that they stand in.
        let served = desk.and_then(|(model, ..)| match menu {
            NPC_MENU_BIT_OFFICIAL => catalog::official(model.ref_id),
            _ => catalog::at(position.location().region()),
        });
        let refuse = |error| client.send(ManageReply::Refused { kind: action.kind(), error });
        let fits = served.is_some_and(|served| action.fortress().is_none_or(|fortress| fortress == served.id));
        let Some((fortress, (_, place, _))) = served.zip(desk).filter(|_| fits) else {
            refuse(codes::WRONG_STATE);
            continue;
        };
        let fortress = fortress.id;
        if player.character.state != SpawningState::Finished
            || health.is_dead()
            || bag.busy()
            || work.jobs.iter().any(|job| job.player == event.player)
            || !work.attempts.allow(account, time.elapsed())
        {
            refuse(codes::WRONG_STATE);
            continue;
        }
        if let Some(error) = campaign.refusal(event.player, character, action) {
            refuse(error);
            continue;
        }
        if let Some(answer) = campaign.look(event.player, fortress, action) {
            match answer {
                Ok(reply) => {
                    if matches!(action, Manage::StructureTimes { .. }) {
                        // The window shows what the client knows about them.
                        client.send(upgrades::rows(&campaign.fortresses.works, fortress));
                    }
                    client.send(reply);
                },
                Err(error) => refuse(error),
            }
            continue;
        }
        if let Manage::EnterCave { .. } = action {
            let guild = campaign.directory.0.get(&event.player).map(|guild| guild.0).unwrap_or_default();
            calls.write(CaveCall::Enter { player: event.player, character, fortress, guild, paid: false });
            continue;
        }
        if let Manage::Gate { state, .. } = action {
            match campaign.pull(fortress, *state, place) {
                Ok((reply, news)) => {
                    client.send(reply);
                    let inside = |position: &Position| {
                        catalog::at(position.location().region()).is_some_and(|place| place.id == fortress)
                    };
                    for (entity, client, player, _, position, ..) in &players {
                        let there = player.character.state == SpawningState::Finished && inside(position);
                        if let Some(news) = news.as_ref().filter(|_| there && entity != event.player) {
                            client.send(news.clone());
                        }
                    }
                },
                Err(error) => refuse(error),
            }
            continue;
        }
        if let Manage::Collect { item, count, .. } = *action {
            let reference = production::goods(fortress).find(|good| good.item == item).and_then(|good| goods_item(good.item));
            // The database knows whether they are there at all.
            let room = reference.ok_or(codes::NO_GOODS).and_then(|reference| {
                if !(1..=reference.max_stack_size).contains(&count) {
                    return Err(codes::TOO_MANY_COLLECTED);
                }
                Room::find(&bag, reference, count).ok_or(codes::GOODS_BAG_FULL)
            });
            let mut room = match room {
                Ok(room) => room,
                Err(error) => {
                    refuse(error);
                    continue;
                },
            };
            flush_inventory(&mut saves.progression, &saves.tasks, &saves.pool, player, &mut bag);
            bag.quest_pending = true;
            let now = campaign.wars.now();
            let claim = Claim { server: saves.server.0, fortress, character, item, count, now };
            let slots = std::mem::take(&mut room.changes);
            let places = slots.iter().map(production::slot_of).collect();
            let run = production::hand_over((**saves.pool).clone(), claim, slots);
            let result = saves.progression.enqueue(&saves.tasks, account, run);
            deliveries.push(event.player, action.kind(), claim, room.goods, places, result);
            continue;
        }
        let awaits_war =
            campaign.fortresses.awaits_war(&campaign.settings.fortress, fortress, campaign.wars.now());
        let purse = Purse { gold: gold.amount(), account };
        let purchase = campaign.purchase(action, purse, level.map_or(1, Leveled::current_level));
        let order = match purchase.unwrap_or_else(|| order(action, gold.amount(), account, awaits_war)) {
            Ok(order) => order,
            Err(error) => {
                refuse(error);
                continue;
            },
        };
        // Defending is free.
        let wallet = matches!(
            order,
            Order::Levy { .. }
                | Order::Enrol { side: WarSide::Siege, .. }
                | Order::Refund { .. }
                | Order::Employ { .. }
                | Order::Care { .. }
                | Order::Bless { .. }
                | Order::Make { make: Make::Start { .. }, .. }
        );
        // The transaction checks the rank and the owner again.
        let run = store::run((**saves.pool).clone(), saves.server.0, fortress, character, order);
        let result = if wallet {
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
            fortress,
            kind: Some(action.kind()),
            result,
            discarding: false,
        });
    }
}

/// Returns the fee for a fortress that takes part in no war any more, as soon
/// as the master of the guild is there.
fn give_back(
    mut players: Query<(Entity, &Player, &GoldPouch, &mut PlayerInventory), (Without<Recovery>, With<Client>)>,
    campaign: Campaign,
    mut work: ResMut<Work>,
    mut saves: Saves,
    time: Res<Time<Real>>,
    mut next: Local<Duration>,
) {
    let (wars, settings) = (&campaign.wars, &campaign.settings.fortress);
    if time.elapsed() < *next || wars.busy() || campaign.fortresses.owned.is_none() {
        return;
    }
    let now = wars.now();
    let fortresses = &campaign.fortresses;
    let stranded = fortresses.applicants.iter().filter(|one| !fortresses.awaits_war(settings, one.fortress, now));
    for &Applicant { guild, fortress, side, .. } in stranded {
        *next = time.elapsed() + REFRESH;
        let master = players.iter_mut().find(|(entity, player, ..)| {
            campaign.directory.0.get(entity).is_some_and(|own| own.0 == guild)
                && campaign.ranks.is_master(*entity)
                && player.character.state == SpawningState::Finished
        });
        let Some((entity, player, gold, mut bag)) = master else { continue };
        if bag.busy() || work.jobs.iter().any(|job| job.player == entity) {
            continue;
        }
        let (account, character) = (player.user.id, player.character.id);
        let order = Order::Refund { side, purse: Purse { gold: gold.amount(), account } };
        let run = store::run((**saves.pool).clone(), saves.server.0, fortress, character, order);
        let write = saves.progression.enqueue_wallet(&mut saves.vitals, &saves.tasks, account, character, run);
        let Some(write) = write else { continue };
        bag.quest_pending = true;
        let result = Pending::Wallet(write);
        work.jobs.push(Job { player: entity, character, fortress, kind: None, result, discarding: false });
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
    wars: Res<war::Wars>,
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
            // It would be a way around the gates and the count of people.
            || fortress.is_some_and(|fortress| wars.settling(fortress.id))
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
