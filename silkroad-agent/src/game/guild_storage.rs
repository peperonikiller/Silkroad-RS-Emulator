//! Guild storage. One member at a time holds it open through a lease in the
//! database. Every transfer checks that lease again in the transaction that
//! moves the items, so two members can never act on the same cells.
//!
//! The switch is `guild-extras`. Without the component nothing here answers.
use crate::chat::guild::Directory;
use crate::chat::guild_extras::{enabled, lock_guilds};
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::chest::{load_cells, AccountChest, LoadedAccountChest, Vault};
use crate::game::jobs::{side_of, Career};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_game_base::SpawningState;
use silkroad_protocol::guild_extras::*;
use silkroad_protocol::inventory::{InventoryOperationRequest, StorageDataChunk};
use silkroad_protocol::local_guild::{GuildAck, CREATE_MASK};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const BUSY: u16 = 0x4c06;
const DEAD: u16 = 0x4c07;
const NOT_DONE: u16 = 0x4c1b;
const DENIED: u16 = 0x4c1e;
const LEVEL_TOO_LOW: u16 = 0x4c4a;
/// "While assuming a Job, you cannot access the guild storage." (00CD9999)
const JOB_OUTFIT: u16 = 0x4c5f;
const TOO_FAR: u16 = 0x4c60;

/// The client opens the storage from guild level 2 and shows pages of 30.
const FIRST_LEVEL: u8 = 2;
/// Local choice: one more page for each level.
const SLOTS_PER_LEVEL: u8 = 30;
/// The lease lasts five minutes, see `HOLD`. A crash frees it after that.
const RENEW_EVERY: Duration = Duration::from_secs(60);
const HOLD: &str = "UPDATE local_guild_storage SET holder = $2, held_until = now() + interval '5 minutes'
     WHERE guild_id = $1";
/// A decided vote waits until neither the old nor the new master uses the
/// storage. Neither may open it again or renew the lease until then.
const AWAITED: &str = "EXISTS (SELECT 1 FROM local_guild_election e
     JOIN local_guild_member m ON m.guild_id = e.guild_id AND m.character_id = $2
     WHERE e.guild_id = $1 AND e.winner IS NOT NULL AND (m.grade = 3 OR e.winner = $2))";

fn capacity(level: u8) -> u8 {
    level.clamp(FIRST_LEVEL, MAX_GUILD_LEVEL).saturating_sub(1) * SLOTS_PER_LEVEL
}

/// The room as this player sees it, for as long as the lease is held.
#[derive(Component)]
pub(crate) struct GuildStorage {
    pub(crate) guild: u32,
    pub(crate) room: AccountChest,
    npc: u32,
    closing: bool,
    renew_at: Duration,
    renewal: Option<Receiver<bool>>,
}

pub(crate) fn is_guild_operation(request: &InventoryOperationRequest) -> bool {
    use InventoryOperationRequest as Ask;
    matches!(
        request,
        Ask::MoveGuild { .. }
            | Ask::DepositGuildItem { .. }
            | Ask::WithdrawGuildItem { .. }
            | Ask::DepositGuildGold { .. }
            | Ask::WithdrawGuildGold { .. }
    )
}

impl GuildStorage {
    #[cfg(test)]
    pub(crate) fn for_test(guild: u32, room: AccountChest) -> Self {
        Self { guild, room, npc: 1, closing: false, renew_at: Duration::MAX, renewal: None }
    }

    pub(crate) fn usable(&self, player: &Player) -> bool {
        !self.closing && player.character.state == SpawningState::Finished
    }

    /// Item operations name the guild manager. Gold operations do not.
    pub(crate) fn at_manager<'a>(
        &self,
        request: &InventoryOperationRequest,
        position: &Position,
        lookup: &EntityLookup,
        place: impl Fn(Entity) -> Option<&'a Position>,
    ) -> bool {
        use InventoryOperationRequest as Ask;
        let named = match request {
            Ask::MoveGuild { npc_unique_id, .. }
            | Ask::DepositGuildItem { npc_unique_id, .. }
            | Ask::WithdrawGuildItem { npc_unique_id, .. } => *npc_unique_id,
            _ => self.npc,
        };
        named == self.npc
            && lookup
                .get_entity_for_id(self.npc)
                .and_then(place)
                .is_some_and(|npc| npc.position().distance2(position.position().0) < MAX_TARGET_DISTANCE)
    }

    fn send(&self, client: &Client) {
        match StorageDataChunk::chunks_from_payload(&self.room.to_protocol_payload()) {
            Ok(chunks) => {
                client.send(StorageBegin { gold: self.room.gold() });
                for chunk in chunks {
                    client.send(StorageChunk::from(chunk));
                }
                client.send(StorageEnd);
            },
            Err(error) => {
                tracing::error!(?error, "Failed to serialize guild storage");
                client.send(StorageContentReply { result: GuildAck::Failure { error: NOT_DONE } });
            },
        }
    }
}

/// Runs inside the transaction of every transfer and keeps the lease, the
/// membership and the right until it ends.
pub(super) async fn permitted(
    tx: &mut Transaction<'_, Postgres>,
    guild: i32,
    holder: i32,
) -> Result<bool, sqlx::Error> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT s.guild_id FROM local_guild_storage s
         JOIN local_guild_member m ON m.guild_id = s.guild_id AND m.character_id = s.holder
         WHERE s.guild_id = $1 AND s.holder = $2 AND s.held_until > now() AND (m.rights & $3) <> 0
         FOR UPDATE OF s FOR SHARE OF m",
    )
    .bind(guild)
    .bind(holder)
    .bind(CAN_STORE)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.is_some())
}

enum Opened<Room = AccountChest> {
    Room(Room),
    InUse(String),
    Refused(u16),
}

async fn open(pool: PgPool, guild: i32, character: i32) -> Opened {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let opened = try_open(&mut tx, guild, character).await?;
        Ok(match opened {
            Opened::Room(stored) => {
                tx.commit().await?;
                Opened::Room(AccountChest::from_loaded(&stored))
            },
            Opened::InUse(name) => Opened::InUse(name),
            Opened::Refused(error) => Opened::Refused(error),
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Guild storage could not be opened");
        Opened::Refused(NOT_DONE)
    })
}

/// Only `Room` may be committed.
async fn try_open(db: &mut PgConnection, guild: i32, character: i32) -> Result<Opened<LoadedAccountChest>, sqlx::Error> {
    lock_guilds(db).await?;
    let seat: Option<(i16, i32)> = sqlx::query_as(
        "SELECT g.level, m.rights FROM local_guild_member m
         JOIN local_guild g ON g.id = m.guild_id JOIN characters c ON c.id = m.character_id
         WHERE m.guild_id = $1 AND m.character_id = $2 AND c.deletion_end IS NULL",
    )
    .bind(guild)
    .bind(character)
    .fetch_optional(&mut *db)
    .await?;
    let Some((level, rights)) = seat else { return Ok(Opened::Refused(DENIED)) };
    let level = level as u8;
    if level < FIRST_LEVEL {
        return Ok(Opened::Refused(LEVEL_TOO_LOW));
    }
    if rights & CAN_STORE == 0 {
        return Ok(Opened::Refused(DENIED));
    }
    let awaited: bool = sqlx::query_scalar(&format!("SELECT {AWAITED}"))
        .bind(guild)
        .bind(character)
        .fetch_one(&mut *db)
        .await?;
    if awaited {
        return Ok(Opened::Refused(BUSY));
    }
    sqlx::query("INSERT INTO local_guild_storage (guild_id) VALUES ($1) ON CONFLICT (guild_id) DO NOTHING")
        .bind(guild)
        .execute(&mut *db)
        .await?;
    let (gold, user): (i64, Option<String>) = sqlx::query_as(
        "SELECT s.gold, CASE WHEN s.holder <> $2 AND s.held_until > now() THEN coalesce(c.charname::text, '') END
         FROM local_guild_storage s LEFT JOIN characters c ON c.id = s.holder WHERE s.guild_id = $1 FOR UPDATE OF s",
    )
    .bind(guild)
    .bind(character)
    .fetch_one(&mut *db)
    .await?;
    if let Some(name) = user {
        return Ok(Opened::InUse(name));
    }
    sqlx::query(HOLD).bind(guild).bind(character).execute(&mut *db).await?;
    let capacity = capacity(level);
    let items = load_cells(db, Vault::Guild { guild, holder: character }, capacity).await?;
    Ok(Opened::Room(LoadedAccountChest { capacity, gold: gold.max(0) as u64, items }))
}

/// Safe to repeat. The queue runs it after the last transfer of this player.
fn release(writes: &mut ProgressionWrites, tasks: &TaskCreator, pool: &PgPool, account: i32, guild: u32, holder: u32) {
    let pool = pool.clone();
    writes.save(tasks, account, "guild storage lease", move || {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "UPDATE local_guild_storage SET holder = NULL, held_until = now() WHERE guild_id = $1 AND holder = $2",
            )
            .bind(guild as i32)
            .bind(holder as i32)
            .execute(&pool)
            .await
            .map(drop)
        }
    });
}

async fn renew(pool: PgPool, guild: i32, holder: i32) -> bool {
    let renewed = async { prolong(&mut *pool.acquire().await?, guild, holder).await };
    // Every transfer checks the lease. An outage alone does not close the room.
    renewed.await.unwrap_or(true)
}

async fn prolong(db: &mut PgConnection, guild: i32, holder: i32) -> Result<bool, sqlx::Error> {
    let changed = sqlx::query(&format!("{HOLD} AND holder = $2 AND held_until > now() AND NOT {AWAITED}"))
        .bind(guild)
        .bind(holder)
        .execute(db)
        .await?;
    Ok(changed.rows_affected() == 1)
}

struct Opening {
    player: Entity,
    account: i32,
    character: u32,
    guild: u32,
    npc: u32,
    result: Receiver<Opened>,
}

#[derive(Resource, Default)]
struct Openings(Vec<Opening>);

#[derive(SystemParam)]
struct Inputs<'w, 's> {
    opens: MessageReader<'w, 's, PlayerInputEvent<StorageOpen>>,
    contents: MessageReader<'w, 's, PlayerInputEvent<StorageContent>>,
    closes: MessageReader<'w, 's, PlayerInputEvent<StorageClose>>,
}

#[derive(SystemParam)]
struct Saves<'w> {
    progression: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Openings>()
        .add_message::<PlayerInputEvent<StorageOpen>>()
        .add_message::<PlayerInputEvent<StorageContent>>()
        .add_message::<PlayerInputEvent<StorageClose>>()
        .add_systems(Update, handle.after(super::inventory::checkout::finish).run_if(enabled))
        .add_systems(PostUpdate, release_on_exit.run_if(enabled));
}

type Visitor = (
    &'static Client,
    &'static Player,
    &'static Health,
    &'static Position,
    Option<&'static Target>,
    &'static PlayerInventory,
    Option<&'static mut GuildStorage>,
);

fn handle(
    careers: Query<(), With<Career>>,
    mut input: Inputs,
    mut openings: ResMut<Openings>,
    mut saves: Saves,
    mut players: Query<(Entity, Visitor)>,
    npcs: Query<(&GameEntity, &Position, &NPC)>,
    directory: Res<Directory>,
    lookup: Res<EntityLookup>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    for i in (0..openings.0.len()).rev() {
        let opened = match openings.0[i].result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Opened::Refused(NOT_DONE),
            Ok(opened) => opened,
        };
        let job = openings.0.swap_remove(i);
        let visitor = players.get(job.player).ok().filter(|(_, v)| v.1.character.id == job.character);
        let Some((_, (client, _, _, _, _, bag, _))) = visitor else {
            // Left while the answer was on its way. The exit system saw no room.
            release(&mut saves.progression, &saves.tasks, &saves.pool, job.account, job.guild, job.character);
            continue;
        };
        let visitor_dressed = side_of(bag).is_some();
        match opened {
            // Dressed while the answer was on its way.
            Opened::Room(_) if careers.contains(job.player) && visitor_dressed => {
                release(&mut saves.progression, &saves.tasks, &saves.pool, job.account, job.guild, job.character);
                client.send(StorageOpened::failure(JOB_OUTFIT));
            },
            Opened::Room(mut room) => {
                room.set_open_npc(lookup.get_entity_for_id(job.npc));
                commands.entity(job.player).try_insert(GuildStorage {
                    guild: job.guild,
                    room,
                    npc: job.npc,
                    closing: false,
                    renew_at: now + RENEW_EVERY,
                    renewal: None,
                });
                client.send(StorageOpened::success());
            },
            Opened::InUse(name) => client.send(StorageOpened::in_use(name)),
            Opened::Refused(error) => client.send(StorageOpened::failure(error)),
        }
    }
    for event in input.opens.read() {
        let Ok((_, (client, player, health, position, target, inventory, storage))) = players.get(event.player) else {
            continue;
        };
        let near = target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(npc, place, manager)| {
            npc.unique_id == event.input.npc
                && manager.option_mask & CREATE_MASK != 0
                && place.position().distance2(position.position().0) < MAX_TARGET_DISTANCE
        });
        let guild = directory.0.get(&event.player).map(|guild| guild.0);
        let refusal = if player.character.state != SpawningState::Finished
            || inventory.busy()
            || storage.is_some()
            || openings.0.iter().any(|job| job.player == event.player)
        {
            Some(BUSY)
        } else if health.is_dead() {
            Some(DEAD)
        } else if !near {
            Some(TOO_FAR)
        } else if careers.contains(event.player) && side_of(inventory).is_some() {
            Some(JOB_OUTFIT)
        } else if guild.is_none() {
            Some(DENIED)
        } else {
            None
        };
        let (None, Some(guild)) = (refusal, guild) else {
            client.send(StorageOpened::failure(refusal.unwrap_or(DENIED)));
            continue;
        };
        let (account, character) = (player.user.id, player.character.id);
        let work = open((**saves.pool).clone(), guild as i32, character as i32);
        let result = saves.progression.enqueue(&saves.tasks, account, work);
        openings.0.push(Opening { player: event.player, account, character, guild, npc: event.input.npc, result });
    }
    for event in input.contents.read() {
        let Ok((_, (client, _, _, _, _, _, storage))) = players.get(event.player) else { continue };
        match storage.filter(|storage| storage.npc == event.input.npc && !storage.closing) {
            Some(storage) => storage.send(client),
            None => client.send(StorageContentReply { result: GuildAck::Failure { error: NOT_DONE } }),
        }
    }
    for event in input.closes.read() {
        let Ok((_, (client, _, _, _, _, _, storage))) = players.get_mut(event.player) else { continue };
        match storage {
            Some(mut storage) => storage.closing = true,
            None => client.send(StorageClosed { result: GuildAck::Success }),
        }
    }
    for (entity, (client, player, health, position, _, inventory, storage)) in &mut players {
        let Some(mut storage) = storage else { continue };
        let near = lookup
            .get_entity_for_id(storage.npc)
            .and_then(|npc| npcs.get(npc).ok())
            .is_some_and(|npc| npc.1.position().distance2(position.position().0) < MAX_TARGET_DISTANCE);
        let lost = match storage.renewal.as_mut().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => false,
            Some(result) => {
                storage.renewal = None;
                result != Ok(true)
            },
        };
        if lost
            || !near
            || health.is_dead()
            || player.character.state != SpawningState::Finished
            || directory.0.get(&entity).map(|guild| guild.0) != Some(storage.guild)
        {
            storage.closing = true;
        }
        // A transfer under way still has to be applied to this room.
        if storage.closing {
            if !inventory.busy() {
                let (account, character) = (player.user.id, player.character.id);
                release(&mut saves.progression, &saves.tasks, &saves.pool, account, storage.guild, character);
                commands.entity(entity).try_remove::<GuildStorage>();
                client.send(StorageClosed { result: GuildAck::Success });
            }
        } else if storage.renewal.is_none() && now >= storage.renew_at {
            storage.renew_at = now + RENEW_EVERY;
            let work = renew((**saves.pool).clone(), storage.guild as i32, player.character.id as i32);
            storage.renewal = Some(saves.progression.enqueue(&saves.tasks, player.user.id, work));
        }
    }
}

fn release_on_exit(
    mut exits: MessageReader<ClientDisconnectedEvent>,
    players: Query<(&Player, &GuildStorage)>,
    mut saves: Saves,
) {
    for event in exits.read() {
        if let Ok((player, storage)) = players.get(event.0) {
            let (account, character) = (player.user.id, player.character.id);
            release(&mut saves.progression, &saves.tasks, &saves.pool, account, storage.guild, character);
        }
    }
}

#[cfg(test)]
#[path = "guild_storage_tests.rs"]
mod tests;
