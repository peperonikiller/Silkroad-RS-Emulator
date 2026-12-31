//! Guild and alliance crests, switch `guild-crests`. An item carries the picture
//! to the server. Clients ask for the pictures that they have no file for.
mod store;

use super::guild::{Directory, Queue};
use super::limits::Throttle;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::spend_item::Spend;
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, ProgressionWrites};
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, SpawningState};
use silkroad_protocol::guild_crest::*;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;
use store::Outcome;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Items 9268 to 9271.
const CREST_ITEM: TypeId = TypeId(3, 3, 12, 2);
const INVALID_ITEM: u16 = 0x1803;
const BUSY: u16 = 0x181e;
/// Local choice. A busy town can show many guilds at once.
const PICTURE_BURST: u32 = 60;
const PICTURE_INTERVAL: Duration = Duration::from_millis(500);
const OPEN_READS: usize = 64;
/// How many pictures can wait for each player.
const MAX_WAITING: usize = 256;
/// How often a picture is read when the database fails.
const MAX_READS: u8 = 4;
const READ_AGAIN: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Guild,
    Alliance,
}

impl Kind {
    fn of(kind: u8) -> Option<Self> {
        match kind {
            GUILD_CREST => Some(Kind::Guild),
            ALLIANCE_CREST => Some(Kind::Alliance),
            _ => None,
        }
    }

    fn wire(self) -> u8 {
        match self {
            Kind::Guild => GUILD_CREST,
            Kind::Alliance => ALLIANCE_CREST,
        }
    }
}

/// What a crest item does. Without a picture it deletes the crest.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Order {
    kind: Kind,
    picture: Option<Box<[u8; CREST_BYTES]>>,
}

impl Order {
    /// The item decides what happens. The client only adds the picture, and any
    /// 256 bytes are one, because each byte is a number in its palette.
    fn read(params: [isize; 4], extra: &[u8]) -> Option<Self> {
        let kind = u8::try_from(params[0]).ok().and_then(Kind::of)?;
        let picture = match params[1] {
            1 => Some(Box::new(<[u8; CREST_BYTES]>::try_from(extra).ok()?)),
            2 if extra.is_empty() => None,
            _ => return None,
        };
        Some(Order { kind, picture })
    }
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    let item = bag.slot_from_raw(request.slot).ok().and_then(|slot| bag.get_item_at(slot));
    item.is_some_and(|item| item.reference.common.type_id == CREST_ITEM)
}

struct Job {
    player: Entity,
    character: u32,
    guild: u32,
    request: (u8, [u8; 4]),
    /// The bag is locked until this is settled.
    item: Spend,
    result: Receiver<Outcome>,
}

struct Reading {
    player: Entity,
    /// The picture and the guild that the client named.
    crest: (Kind, i32),
    reads: u8,
    result: Receiver<Result<Option<CrestReply>, sqlx::Error>>,
}

/// A picture that is not being read yet.
struct Wanted {
    crest: (Kind, i32),
    reads: u8,
    from: Duration,
}

#[derive(Resource)]
struct Crests {
    jobs: Vec<Job>,
    readings: Vec<Reading>,
    waiting: HashMap<Entity, VecDeque<Wanted>>,
    pictures: Throttle,
    attempts: Throttle,
}

impl Default for Crests {
    fn default() -> Self {
        Crests {
            jobs: Vec::new(),
            readings: Vec::new(),
            waiting: HashMap::new(),
            pictures: Throttle::new(PICTURE_BURST, PICTURE_INTERVAL),
            attempts: Throttle::new(2, Duration::from_secs(5)),
        }
    }
}

fn enabled(config: Res<GameConfig>) -> bool {
    config.systems.guild_crests && config.systems.guild_extras
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Crests>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<PlayerInputEvent<CrestRequest>>()
        .add_systems(Update, (settle, use_item, show).chain().before(super::guild::handle).run_if(enabled));
}

type Owner = (&'static Client, &'static Player, &'static Health, &'static mut PlayerInventory);

fn use_item(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<Owner>,
    mut crests: ResMut<Crests>,
    mut writes: ResMut<ProgressionWrites>,
    directory: Res<Directory>,
    queue: Res<Queue>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time>,
) {
    for event in requests.read() {
        let Ok((client, player, health, mut bag)) = players.get_mut(event.player) else { continue };
        let input = &event.input;
        if !claims_item_use(&bag, input) {
            continue;
        }
        let guild = directory.0.get(&event.player).map(|guild| guild.0).filter(|_| queue.is_master(event.player));
        let item = Spend::at(&bag, input.slot, |item| item.common.type_id == CREST_ITEM);
        let params = bag.slot_from_raw(input.slot).ok().and_then(|slot| bag.get_item_at(slot)).map(|item| item.reference.params);
        let order = params.and_then(|params| Order::read(params, &input.extra));
        let (account, character) = (player.user.id, player.character.id);
        let checked = if player.character.state != SpawningState::Finished || bag.busy() {
            Err(BUSY)
        } else if input.kind() != CREST_ITEM.to_packed_le_bytes() || health.is_dead() {
            Err(INVALID_ITEM)
        } else {
            match (guild, item, order) {
                (Some(guild), Some(item), Some(order)) => Ok((guild, item, order)),
                _ => Err(INVALID_ITEM),
            }
        };
        let checked = checked.and_then(|found| {
            crests.attempts.allow(account, time.elapsed()).then_some(found).ok_or(BUSY)
        });
        let (guild, item, order) = match checked {
            Ok(found) => found,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        flush_inventory(&mut writes, &tasks, &pool, player, &mut bag);
        bag.quest_pending = true;
        let result = writes.enqueue(&tasks, account, store::change((**pool).clone(), character, guild, order, item));
        let request = (input.slot, input.type_id);
        crests.jobs.push(Job { player: event.player, character, guild, request, item, result });
    }
}

fn settle(
    mut crests: ResMut<Crests>,
    mut queue: ResMut<Queue>,
    mut players: Query<Owner>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    if let Ok(mut changed) = WEB_CHANGES.lock() {
        if !changed.is_empty() {
            queue.sync(std::mem::take(&mut *changed));
        }
    }
    for i in (0..crests.jobs.len()).rev() {
        let outcome = match crests.jobs[i].result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Outcome::Reload,
            Ok(outcome) => outcome,
        };
        let job = crests.jobs.swap_remove(i);
        if outcome != Outcome::Refused {
            // The members and their allies learn the new number from this.
            queue.sync(vec![job.guild as i32]);
        }
        let Ok((client, player, _, mut bag)) = players.get_mut(job.player) else { continue };
        if player.character.id != job.character {
            continue;
        }
        let (slot, type_id) = job.request;
        match outcome {
            Outcome::Done if job.item.show(&mut bag).is_some() => {
                bag.quest_pending = false;
                let left = bag.slot_from_raw(slot).ok().and_then(|slot| bag.get_item_at(slot));
                let remaining_amount = left.map_or(0, |item| item.stack_size());
                client.send(ItemUseResponse::Success { slot, remaining_amount, type_id });
            },
            Outcome::Refused => {
                bag.quest_pending = false;
                client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            },
            // Only a reload can tell what the bag holds. It stays locked.
            Outcome::Done | Outcome::Reload => {
                tracing::warn!(character = job.character, "Crest change was not acknowledged. Reload required.");
                disconnect.write(ClientDisconnectedEvent(job.player));
            },
        }
    }
}

/// 766C. The client asks once for each new crest number and never again, so a
/// request waits when it cannot be read at once. An unknown crest gets no answer.
fn show(
    mut requests: MessageReader<PlayerInputEvent<CrestRequest>>,
    mut crests: ResMut<Crests>,
    players: Query<(&Client, &Player)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time>,
) {
    let now = time.elapsed();
    let Crests { readings, waiting, pictures, .. } = &mut *crests;
    readings.retain_mut(|reading| {
        let picture = match reading.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => None,
            Ok(picture) => picture.inspect_err(|error| tracing::error!(%error, "Crest was not read")).ok(),
        };
        match (picture, players.get(reading.player)) {
            (Some(Some(reply)), Ok((client, _))) => client.send(reply),
            (None, Ok(_)) if reading.reads < MAX_READS => {
                let again = Wanted { crest: reading.crest, reads: reading.reads, from: now + READ_AGAIN };
                waiting.entry(reading.player).or_default().push_back(again);
            },
            _ => {},
        }
        false
    });
    for event in requests.read() {
        let (true, Some(kind)) = (players.contains(event.player), Kind::of(event.input.kind)) else { continue };
        let Some(guild) = i32::try_from(event.input.guild).ok().filter(|guild| *guild != 0) else { continue };
        let crest = (kind, guild);
        let queue = waiting.entry(event.player).or_default();
        let known = queue.iter().any(|wanted| wanted.crest == crest)
            || readings.iter().any(|reading| reading.player == event.player && reading.crest == crest);
        if !known && queue.len() < MAX_WAITING {
            queue.push_back(Wanted { crest, reads: 0, from: now });
        }
    }
    waiting.retain(|entity, queue| {
        let Ok((_, player)) = players.get(*entity) else { return false };
        while readings.len() < OPEN_READS {
            let Some(next) = queue.iter().position(|wanted| wanted.from <= now) else { break };
            if !pictures.allow(player.user.id, now) {
                break;
            }
            let Some(Wanted { crest, reads, .. }) = queue.remove(next) else { break };
            let result = tasks.create_task(store::picture((**pool).clone(), crest.0, crest.1));
            readings.push(Reading { player: *entity, crest, reads: reads + 1, result });
        }
        !queue.is_empty()
    });
}

#[cfg(test)]
mod tests;

static WEB_CHANGES: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn web_changed(guild: i32) {
    if let Ok(mut updates) = WEB_CHANGES.lock() {
        if !updates.contains(&guild) {
            updates.push(guild);
        }
    }
}

pub(crate) async fn web_write(
    db: &mut sqlx::PgConnection, actor: i32, guild: i32, alliance: bool,
    pixels: Option<Vec<u8>>, expected: i32,
) -> Result<bool, sqlx::Error> {
    use super::guild_extras::lock_guilds;
    lock_guilds(db).await?;
    let kind = if alliance { Kind::Alliance } else { Kind::Guild };
    let current: Option<i32> = sqlx::query_scalar(if alliance {
        "SELECT c.number FROM local_alliance a JOIN local_alliance_crest c ON c.alliance_id=a.id WHERE a.leader=$1"
    } else {
        "SELECT number FROM local_guild_crest WHERE guild_id=$1"
    }).bind(guild).fetch_optional(&mut *db).await?;
    if current.unwrap_or(0) != expected || pixels.is_some() == current.is_some() {
        return Ok(false);
    }
    let id = match (alliance, pixels.is_none()) {
        (false, false) => 9268, (false, true) => 9269,
        (true, false) => 9270, (true, true) => 9271,
    };
    let Some(reference) = crate::world::WorldData::items().find_id(id) else { return Ok(false) };
    let Some(order) = Order::read(reference.params, pixels.as_deref().unwrap_or_default()) else { return Ok(false) };
    if !reference.common.service || reference.common.type_id != CREST_ITEM || order.kind != kind
        || order.picture.is_some() != pixels.is_some() { return Ok(false); }
    let stored: Option<(i16,i16)> = sqlx::query_as(
        "SELECT slot,amount FROM character_items WHERE character_id=$1 AND item_obj_id=$2
         AND slot BETWEEN 17 AND 241 AND amount>0 ORDER BY slot LIMIT 1 FOR UPDATE"
    ).bind(actor).bind(id as i32).fetch_optional(&mut *db).await?;
    let Some(item) = stored.and_then(|(slot,n)| Spend::stored_crest(slot,id as i32,n)) else { return Ok(false) };
    Ok(store::write(db, actor, guild, &order, item).await? == Outcome::Done)
}
