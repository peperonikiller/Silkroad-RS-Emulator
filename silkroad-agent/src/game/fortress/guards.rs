//! Guards of a fortress. The owner assigns them with a scroll (704C) between two
//! wars. They stand at their posts while a war runs.
use super::campaign::fought;
use super::structures::DEFENDERS;
use super::upgrades::{seat, BUILDERS};
use super::war::Wars;
use super::{catalog, Fortresses, Holding};
use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, Dead};
use crate::chat::guild::{Directory, Queue};
use crate::chat::guild_extras::lock_guilds;
use crate::comp::damage::DamageReceiver;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, MonsterAiBundle, MonsterBundle, RandomStroll, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, EntityIdPool, Navmesh};
use crate::game::contest::{ContestKind, Contests, CONTESTS_OPEN};
use crate::game::inventory::INVALID_ITEM;
use crate::game::jobs::side_of;
use crate::game::recovery::Recovery;
use crate::game::spend_item::Spend;
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, ProgressionWrites, WriteOutcome};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use cgmath::{MetricSpace, Vector3};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::{Region, TypeId};
use silkroad_game_base::{Heading, Inventory, LocalPosition, SpawningState};
use silkroad_protocol::fortress::{codes, guard_post};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use sqlx::{PgConnection, PgPool};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// ITEM_COS_GUARD_*. Like the manuals it names what it places in column 119.
const SCROLL: TypeId = TypeId(3, 3, 3, 7);
const BUSY: u16 = 0x181e;
const LEVEL_TOO_LOW: u16 = 0x1810;
/// Local choice: about as far as a camp can be placed.
const REACH: f32 = 220.;
/// The character data has each kind of guard for the levels 1 to 140.
const LEVELS: u32 = 140;
/// Column 94: how far a guard that stays, and one that patrols, leaves the post.
const STAY: f32 = 8.;
const PATROL: f32 = 500.;
/// Local choice: how far a guard on patrol sees. That is the range of a proactive monster.
const SIGHT: f32 = 200.;

/// One kind of guard. siegefortressguard.txt says which fortress may have it.
struct Kind {
    code: &'static str,
    /// Its row for level 1. The other levels follow.
    first: u32,
    patrol: bool,
    fortresses: &'static [u32],
}

const fn kind(code: &'static str, first: u32, patrol: bool, fortresses: &'static [u32]) -> Kind {
    Kind { code, first, patrol, fortresses }
}

const KINDS: [Kind; 12] = [
    kind("COS_GUARD_CH_SPEAR_01_001", 19235, false, &[1, 6]),
    kind("COS_GUARD_CH_SPEAR_02_001", 19643, true, &[1, 6]),
    kind("COS_GUARD_CH_BOW_01_001", 19783, false, &[1, 6]),
    kind("COS_GUARD_CH_BOW_02_001", 19923, true, &[1, 6]),
    kind("COS_GUARD_IS_DAGGER_01_001", 20063, false, &[3]),
    kind("COS_GUARD_IS_DAGGER_02_001", 20203, true, &[3]),
    kind("COS_GUARD_IS_CAKRAM_01_001", 20343, false, &[3]),
    kind("COS_GUARD_IS_CAKRAM_02_001", 20483, true, &[3]),
    kind("COS_GUARD_EU_SPEAR_01_001", 20623, false, &[4]),
    kind("COS_GUARD_EU_SPEAR_02_001", 20763, true, &[4]),
    kind("COS_GUARD_EU_BOW_01_001", 20903, false, &[4]),
    kind("COS_GUARD_EU_BOW_02_001", 21043, true, &[4]),
];

fn kind_of(ref_id: u32) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| (kind.first..kind.first + LEVELS).contains(&ref_id))
}

/// A guard and its place, as the database has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Post {
    pub(super) id: i64,
    pub(super) fortress: u32,
    pub(super) guild: u32,
    pub(super) ref_id: u32,
    pub(super) region: u16,
    pub(super) place: [f32; 3],
}

impl Post {
    fn stand(&self) -> Position {
        let [x, y, z] = self.place;
        Position::new(LocalPosition(Region::new(self.region), Vector3::new(x, y, z)).to_global(), Heading(0.))
    }
}

/// On a guard in a war. It is a `Monster` too, so that it moves and fights like one.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct Guard {
    id: i64,
    fortress: u32,
    pub(crate) guild: u32,
    pub(crate) name: String,
    side: u64,
    call: Call,
}

/// How it came to the war.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Call {
    /// Assigned before the war, with a row in the database.
    Hired,
    /// Placed in the war with an item. It ends with the war.
    Placed,
    /// The same, but an ordinary monster for the client (type 1.2.1.1).
    Beast,
}

impl Guard {
    /// A flag or a monster that a guild placed in the war.
    pub(super) fn placed(fortress: u32, (guild, name): (u32, String), side: u64, beast: bool) -> Self {
        Self { id: 0, fortress, guild, name, side, call: if beast { Call::Beast } else { Call::Placed } }
    }

    /// Whether the client makes a `CICGuard` of it.
    pub(crate) fn is_soldier(&self) -> bool {
        self.call != Call::Beast
    }

    /// Whether this guard and a player with these sides may hurt each other:
    /// everybody who fights in this war on another side.
    pub(crate) fn fights(&self, contests: Option<&Contests>) -> bool {
        let side = contests.and_then(|contests| contests.side(ContestKind::Fortress, self.fortress.into()));
        CONTESTS_OPEN && side.is_some_and(|side| side != self.side)
    }

    #[cfg(test)]
    pub(crate) fn for_test(fortress: u32, guild: u32) -> Self {
        Self { id: 0, fortress, guild, name: "Dawn".into(), side: DEFENDERS, call: Call::Hired }
    }
}

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(silkroad_game_base::Item, Option<&'static Kind>)> {
    let slot = bag.slot_from_raw(raw).ok()?;
    let item = *bag.get_item_at(slot).filter(|item| item.reference.common.type_id == SCROLL)?;
    let kind = KINDS.iter().find(|kind| item.reference.linked_skill.as_deref() == Some(kind.code));
    Some((item, kind))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hired {
    Done(Post),
    Refused(u16),
    /// The database may or may not have it, or the bag differs.
    Reload,
}

struct Job {
    player: Entity,
    character: u32,
    request: (u8, [u8; 4]),
    scroll: Spend,
    result: Receiver<Hired>,
}

#[derive(Resource, Default)]
pub(super) struct Hiring(Vec<Job>);

#[cfg(test)]
impl Hiring {
    /// Replaces the database by this answer. `None` loses it.
    pub(super) fn answer_for_test(&mut self, hired: Option<Hired>) {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.0[0].result = receiver;
        if let Some(hired) = hired {
            sender.send(hired).unwrap();
        }
    }

    pub(super) fn idle_for_test(&self) -> bool {
        self.0.is_empty()
    }
}

/// The height where a guard can stand at this place, if the player gets there.
#[cfg(not(test))]
pub(super) fn footing(navmesh: &Navmesh, from: &Position, to: &Position) -> Option<f32> {
    let place = to.location();
    navmesh.clear_segment(from, place, |_| true).then(|| navmesh.walkable_height_near(place, from.position().0.y))?
}

/// The tests have no map.
#[cfg(test)]
pub(super) fn footing(_: &Navmesh, from: &Position, _: &Position) -> Option<f32> {
    Some(from.position().0.y)
}

type Leader = (
    &'static Client,
    &'static Player,
    &'static mut PlayerInventory,
    &'static Health,
    &'static Position,
    &'static ActiveStatusEffects,
    &'static Leveled,
);

#[allow(clippy::too_many_arguments)]
pub(super) fn hire(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut leaders: Query<Leader, Without<Recovery>>,
    (wars, fortresses, mut hiring): (Res<Wars>, Res<Fortresses>, ResMut<Hiring>),
    (directory, ranks): (Res<Directory>, Res<Queue>),
    settings: Res<GameConfig>,
    navmesh: Res<Navmesh>,
    mut writes: ResMut<ProgressionWrites>,
    (tasks, pool, server): (Res<TaskCreator>, Res<DbPool>, Res<ServerId>),
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, health, position, status, level)) = leaders.get_mut(event.player) else {
            continue;
        };
        let Some((item, kind)) = scroll_at(&bag, event.input.slot) else { continue };
        let character = player.character.id;
        let guild = directory.0.get(&event.player).map(|guild| guild.0);
        let level = level.current_level();
        let check = || -> Result<(Spend, Post, i64), u16> {
            let scroll = Spend::at(&bag, event.input.slot, |item| item.common.type_id == SCROLL);
            let scroll = scroll.filter(|_| event.input.is_for(SCROLL)).ok_or(INVALID_ITEM)?;
            if health.is_dead()
                || player.character.state != SpawningState::Finished
                || bag.busy()
                || status.is_action_blocked()
            {
                return Err(BUSY);
            }
            if side_of(&bag).is_some() {
                return Err(codes::ITEM_JOB_UNIFORM);
            }
            let fortress = catalog::at(position.location().region()).filter(|one| settings.fortress.takes_part(one.id));
            let fortress = fortress.ok_or(codes::ITEM_OUTSIDE)?;
            if wars.settling(fortress.id) {
                return Err(codes::ITEM_NOT_IN_WAR);
            }
            let owner = fortresses.holding(fortress.id).map(|holding| holding.guild);
            let guild = guild.filter(|guild| owner == Some(*guild)).ok_or(codes::ITEM_NO_FORTRESS)?;
            if ranks.siege_role(event.player, character) & BUILDERS == 0 {
                return Err(codes::ITEM_NO_PERMISSION);
            }
            if item.reference.required_level.is_some_and(|least| level < least.get()) {
                return Err(LEVEL_TOO_LOW);
            }
            let kind = kind.filter(|kind| kind.fortresses.contains(&fortress.id)).ok_or(codes::ITEM_NOT_ALLOWED)?;
            let (_, region, [x, y, z]) =
                guard_post(&event.input.extra).filter(|post| post.0 == fortress.id).ok_or(codes::ITEM_WRONG_PLACE)?;
            // Local choice: the scroll names level 1 and nothing says which level comes.
            let ref_id = kind.first + u32::from(level).clamp(1, LEVELS) - 1;
            let post = Post { id: 0, fortress: fortress.id, guild, ref_id, region, place: [x, y, z] };
            let place = post.stand();
            let inside = catalog::at(place.location().region()).is_some_and(|one| one.id == fortress.id);
            let near = place.location().0.distance(position.location().0) <= REACH;
            let height = footing(&navmesh, position, &place).filter(|_| inside && near).ok_or(codes::ITEM_WRONG_PLACE)?;
            if fortresses.guards.iter().filter(|one| one.fortress == fortress.id).count() as i64 >= fortress.guards {
                return Err(codes::ITEM_QUOTA);
            }
            Ok((scroll, Post { place: [x, height, z], ..post }, fortress.guards))
        };
        let (scroll, post, quota) = match check() {
            Ok(found) => found,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        flush_inventory(&mut writes, &tasks, &pool, player, &mut bag);
        bag.quest_pending = true;
        let run = store((**pool).clone(), server.0, character, post, quota, scroll);
        let result = writes.enqueue(&tasks, player.user.id, run);
        let request = (event.input.slot, event.input.type_id);
        hiring.0.push(Job { player: event.player, character, request, scroll, result });
    }
}

pub(super) fn hired(
    mut hiring: ResMut<Hiring>,
    mut fortresses: ResMut<Fortresses>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory)>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for i in (0..hiring.0.len()).rev() {
        let outcome = match hiring.0[i].result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Hired::Reload,
            Ok(outcome) => outcome,
        };
        let job = hiring.0.swap_remove(i);
        // A read that is under way may not have it yet.
        fortresses.reading = None;
        if let Hired::Done(post) = outcome {
            tracing::info!(character = job.character, fortress = post.fortress, guard = post.ref_id, "Guard assigned");
            // The war may have begun with a read that has it.
            fortresses.guards.retain(|one| one.id != post.id);
            fortresses.guards.push(post);
        }
        let Ok((client, player, mut bag)) = players.get_mut(job.player) else { continue };
        if player.character.id != job.character {
            continue;
        }
        let (slot, type_id) = job.request;
        match outcome {
            Hired::Done(_) if job.scroll.show(&mut bag).is_some() => {
                bag.quest_pending = false;
                let left = bag.slot_from_raw(slot).ok().and_then(|slot| bag.get_item_at(slot));
                let remaining_amount = left.map_or(0, |item| item.stack_size());
                client.send(ItemUseResponse::Success { slot, remaining_amount, type_id });
            },
            Hired::Refused(error_code) => {
                bag.quest_pending = false;
                client.send(ItemUseResponse::Failure { error_code });
            },
            // Only a reload can tell what the bag holds. It stays locked.
            Hired::Done(_) | Hired::Reload => {
                tracing::warn!(character = job.character, "A guard was not acknowledged. Reload required.");
                disconnect.write(ClientDisconnectedEvent(job.player));
            },
        }
    }
}

async fn store(pool: PgPool, server: u16, character: u32, post: Post, quota: i64, scroll: Spend) -> Hired {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let hired = enlist(&mut tx, server, character as i32, post, quota, scroll).await?;
        if !matches!(hired, Hired::Done(_)) {
            tx.rollback().await?;
            return Ok(hired);
        }
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), character, "fortress guard") {
            WriteOutcome::Stored => hired,
            WriteOutcome::Rejected => Hired::Refused(BUSY),
            WriteOutcome::Uncertain => Hired::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Guard rolled back");
        Hired::Refused(BUSY)
    })
}

/// Only `Done` may be committed.
pub(super) async fn enlist(
    db: &mut PgConnection,
    server: u16,
    character: i32,
    post: Post,
    quota: i64,
    scroll: Spend,
) -> Result<Hired, sqlx::Error> {
    let (server, fortress) = (i32::from(server), post.fortress as i16);
    lock_guilds(db).await?;
    let seat = seat(db, server, fortress, character, BUILDERS).await?;
    if seat.is_none_or(|(guild, _)| guild as u32 != post.guild) {
        return Ok(Hired::Refused(codes::ITEM_NO_PERMISSION));
    }
    if fought(db, server, fortress).await? {
        return Ok(Hired::Refused(codes::ITEM_NOT_IN_WAR));
    }
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM local_fortress_guard WHERE server_id = $1 AND fortress_id = $2")
            .bind(server)
            .bind(fortress)
            .fetch_one(&mut *db)
            .await?;
    if count >= quota {
        return Ok(Hired::Refused(codes::ITEM_QUOTA));
    }
    if !scroll.write(db, character).await? {
        return Ok(Hired::Reload);
    }
    let [x, y, z] = post.place;
    let id = sqlx::query_scalar(
        "INSERT INTO local_fortress_guard (server_id, fortress_id, guild_id, ref_id, region, x, y, z)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(server)
    .bind(fortress)
    .bind(post.guild as i32)
    .bind(post.ref_id as i32)
    .bind(i32::from(post.region))
    .bind(x)
    .bind(y)
    .bind(z)
    .fetch_one(db)
    .await?;
    Ok(Hired::Done(Post { id, ..post }))
}

type PostRow = (i64, i16, i32, i32, i32, f32, f32, f32);

pub(super) async fn load(db: &mut PgConnection, server: i32) -> Result<Vec<Post>, sqlx::Error> {
    let rows: Vec<PostRow> = sqlx::query_as(
        "SELECT id, fortress_id, guild_id, ref_id, region, x, y, z FROM local_fortress_guard
         WHERE server_id = $1 ORDER BY id",
    )
    .bind(server)
    .fetch_all(db)
    .await?;
    let read = |(id, fortress, guild, ref_id, region, x, y, z): PostRow| Post {
        id,
        fortress: fortress as u32,
        guild: guild as u32,
        ref_id: ref_id as u32,
        region: region as u16,
        place: [x, y, z],
    };
    Ok(rows.into_iter().map(read).collect())
}

pub(super) async fn dismiss_all(db: &mut PgConnection, server: i32, fortress: i16) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM local_fortress_guard WHERE server_id = $1 AND fortress_id = $2")
        .bind(server)
        .bind(fortress)
        .execute(db)
        .await
        .map(drop)
}

/// The body, and how far a weapon reaches.
#[cfg(not(test))]
fn body(entity: GameEntity) -> Option<(Agent, f32)> {
    use crate::game::attack::Attack;
    let reference = crate::world::WorldData::characters().find_id(entity.ref_id)?;
    let reach = silkroad_game_base::AttackSkill::get_range_for_attack(Attack::find_attack_for_monster(entity)?, None);
    // `agent::system` adds the same.
    Some((Agent::from_character_data(reference), reach + 20.))
}

/// Most tests have no game data.
#[cfg(test)]
fn body(_: GameEntity) -> Option<(Agent, f32)> {
    Some((Agent::default(), 60.))
}

/// The guards of the guild that holds the fortress take their posts. After a
/// restart in a war those that are left do.
pub(super) fn muster(
    fortress: u32,
    posts: &[Post],
    holder: Option<&Holding>,
    ids: &mut EntityIdPool,
    commands: &mut Commands,
) {
    let Some(holder) = holder else { return };
    for post in posts.iter().filter(|post| post.fortress == fortress && post.guild == holder.guild) {
        let patrol = kind_of(post.ref_id).is_some_and(|kind| kind.patrol);
        let shape = super::structures::health(post.ref_id).zip(body(GameEntity { unique_id: 0, ref_id: post.ref_id }));
        let Some((health, (navigation, reach))) = shape else {
            tracing::error!(guard = post.ref_id, "The files do not know this guard");
            continue;
        };
        let unique_id = ids.request_id().expect("Should have ID available for guard");
        let (name, side) = (holder.name.clone(), DEFENDERS);
        let guard = Guard { id: post.id, fortress, guild: post.guild, name, side, call: Call::Hired };
        let entity = GameEntity { unique_id, ref_id: post.ref_id };
        let position = post.stand();
        // A guard that stays goes only so far that the weapon reaches everybody in sight.
        let mind = if patrol { patrolling(&position) } else { mind(&position, 0., reach + STAY, reach + STAY) };
        commands.spawn((guard, soldier(entity, position, health, navigation), mind));
    }
}

fn mind(position: &Position, radius: f32, leash: f32, sight: f32) -> MonsterAiBundle {
    let mut stroll = RandomStroll::new(position.location(), radius, 10..60);
    stroll.home_floor = Some(position.position().0.y);
    (stroll.leash, stroll.sight) = (leash, sight);
    MonsterAiBundle { stroll, goal: GoalTracker::default() }
}

fn patrolling(position: &Position) -> MonsterAiBundle {
    mind(position, PATROL, PATROL, SIGHT)
}

fn soldier(entity: GameEntity, position: Position, health: u32, navigation: Agent) -> MonsterBundle {
    MonsterBundle {
        monster: Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) },
        health: Health::new(health),
        position,
        entity,
        visibility: Visibility::with_radius(500.),
        spawner: SpawnedBy::Fortress,
        navigation,
        state_queue: AgentStateQueue::default(),
        movement_state: MovementState::default_monster(),
        damage_receiver: DamageReceiver::default(),
        status: ActiveStatusEffects::default(),
    }
}

/// Puts up what an item of the war names. `None` if the files do not know it.
/// Something with a weapon moves like a guard on patrol.
pub(super) fn place(
    guard: Guard,
    ref_id: u32,
    position: Position,
    armed: bool,
    ids: &mut EntityIdPool,
    commands: &mut Commands,
) -> Option<Entity> {
    let health = super::structures::health(ref_id)?;
    let navigation = if armed { body(GameEntity { unique_id: 0, ref_id })?.0 } else { Agent::default() };
    let unique_id = ids.request_id().expect("Should have ID available for guard");
    let mind = armed.then(|| patrolling(&position));
    let mut placed = commands.spawn((guard, soldier(GameEntity { unique_id, ref_id }, position, health, navigation)));
    if let Some(mind) = mind {
        placed.insert(mind);
    }
    Some(placed.id())
}

/// Guards leave with the war, and when their guild does not hold the fortress any
/// more. What was placed in the war leaves when its guild changes the side.
pub(super) fn leave(
    guards: Query<(Entity, &Guard)>,
    wars: Res<Wars>,
    fortresses: Res<Fortresses>,
    mut commands: Commands,
) {
    for (entity, guard) in &guards {
        let holds = match guard.call {
            Call::Hired => fortresses.holder(guard.fortress).is_some_and(|holder| holder.guild == guard.guild),
            Call::Placed | Call::Beast => fortresses.side(guard.fortress, guard.guild) == Some(guard.side),
        };
        if !holds || !wars.rages(guard.fortress) {
            commands.entity(entity).try_despawn();
        }
    }
}

/// A guard that fell does not come back after a restart.
pub(super) fn fall(
    fallen: Query<&Guard, Added<Dead>>,
    mut fortresses: ResMut<Fortresses>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for guard in fallen.iter().filter(|guard| guard.call == Call::Hired) {
        let (id, pool) = (guard.id, (**pool).clone());
        fortresses.guards.retain(|post| post.id != id);
        fortresses.reading = None;
        tasks.spawn(async move {
            for pause in [1, 5, 30] {
                match bury(&pool, id).await {
                    Ok(()) => return,
                    Err(error) => tracing::warn!(%error, id, "A fallen guard was not stored"),
                }
                tokio::time::sleep(Duration::from_secs(pause)).await;
            }
        });
    }
}

async fn bury(pool: &PgPool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM local_fortress_guard WHERE id = $1").bind(id).execute(pool).await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::DataEntry;

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_files_know_every_guard() {
        use crate::game::attack::Attack;
        use crate::world::WorldData;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        for kind in &KINDS {
            for level in 1..=LEVELS {
                let id = kind.first + level - 1;
                let shipped = WorldData::characters().find_id(id).unwrap();
                let code = kind.code.replace("_001", &format!("_{level:03}"));
                let type_id = TypeId(1, 2, 4, if kind.patrol { 1 } else { 4 });
                assert_eq!((shipped.common.id.as_str(), shipped.common.type_id.to_packed_u32()), (code.as_str(), type_id.to_packed_u32()));
                assert_eq!((u32::from(shipped.level), shipped.hp > 0), (level, true), "{id}");
                let attack = Attack::find_attack_for_monster(GameEntity { unique_id: 1, ref_id: id });
                assert!(attack.is_some(), "{id} cannot hit");
            }
            let scrolls = WorldData::items().iter().filter(|item| item.linked_skill.as_deref() == Some(kind.code));
            let scrolls: Vec<_> = scrolls.map(|item| (item.common.type_id.to_packed_u32(), item.extra_params[0])).collect();
            assert_eq!(scrolls, [(SCROLL.to_packed_u32(), BUILDERS.into())], "{}", kind.code);
        }
        for aide in [19522, 22458, 22463, 22444] {
            assert!(catalog::of_aide(aide).is_some() && WorldData::has_npc_shop(aide), "{aide}");
        }
    }
}
