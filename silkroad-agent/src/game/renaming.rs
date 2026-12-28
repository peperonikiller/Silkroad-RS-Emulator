//! Change the name of a character or a guild, or a job alias, for a permit, at an NPC. The name
//! is checked when it is typed and again in the transaction that takes the
//! permit and changes it.
use super::exchange::Exchanges;
use super::guild_storage::GuildStorage;
use super::jobs::{side_of, Career};
use super::party::Parties;
use super::spend_item::Spend;
use super::stall::Stalls;
use super::target::{Target, MAX_TARGET_DISTANCE};
use crate::chat::guild::{self, Directory, Queue};
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::login::names;
use crate::persistence::{flush_inventory, ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_data::DataEntry;
use silkroad_game_base::SpawningState;
use silkroad_protocol::jobs::JobResponse;
use silkroad_protocol::renaming::*;
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Shared with the guild commands and the letters, which both read names.
pub(super) const LOCK: i64 = 781036721;
/// The input field of the client.
const NAME_LIMITS: std::ops::RangeInclusive<usize> = 2..=12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Character,
    Guild,
    Alias,
}

impl Kind {
    fn of(kind: u8) -> Option<Self> {
        match kind {
            CHARACTER_NAME => Some(Kind::Character),
            GUILD_NAME => Some(Kind::Guild),
            JOB_ALIAS => Some(Kind::Alias),
            _ => None,
        }
    }

    fn wire(self) -> u8 {
        match self {
            Kind::Character => CHARACTER_NAME,
            Kind::Guild => GUILD_NAME,
            Kind::Alias => JOB_ALIAS,
        }
    }

    fn permits(self) -> [&'static str; 3] {
        match self {
            Kind::Character => ["ITEM_MALL_CHANGE_NAME", "ITEM_EVENT_CHANGE_NAME", "ITEM_PRE_MALL_CHANGE_NAME"],
            Kind::Guild => ["ITEM_MALL_CHANGE_GUILD", "ITEM_EVENT_CHANGE_GUILD", "ITEM_PRE_MALL_CHANGE_GUILD"],
            Kind::Alias => {
                ["ITEM_MALL_CHANGE_JOB_NAME", "ITEM_EVENT_CHANGE_JOB_NAME", "ITEM_PRE_MALL_CHANGE_JOB_NAME"]
            },
        }
    }

    fn menu_bit(self) -> u8 {
        match self {
            Kind::Character => NPC_MENU_BIT_CHARACTER_NAME,
            Kind::Guild => NPC_MENU_BIT_GUILD_NAME,
            Kind::Alias => NPC_MENU_BIT_JOB_ALIAS,
        }
    }

    fn unavailable(self) -> u16 {
        match self {
            Kind::Character => reason::NAME_UNAVAILABLE,
            Kind::Guild => reason::GUILD_NAME_UNAVAILABLE,
            Kind::Alias => reason::ALIAS_UNAVAILABLE,
        }
    }

    fn outfit_worn(self) -> u16 {
        match self {
            Kind::Guild => reason::GUILD_OUTFIT_WORN,
            Kind::Character | Kind::Alias => reason::OUTFIT_WORN,
        }
    }

    fn accepts(self, name: &str) -> bool {
        match self {
            Kind::Character | Kind::Alias => NAME_LIMITS.contains(&name.len()) && names::check_new_name(name).is_ok(),
            Kind::Guild => guild::valid_name(name),
        }
    }

    fn permit(self, bag: &PlayerInventory) -> Option<Spend> {
        Spend::find(bag, |item| self.permits().contains(&item.code()))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Allowed, or stored when it was the last step.
    Done,
    Refused(u16),
    /// Nothing changed in the database.
    Failed,
    /// The stored bag differs or the commit was not acknowledged.
    Reload,
}

struct Job {
    player: Entity,
    character: u32,
    kind: Kind,
    step: u8,
    name: String,
    /// Taken in the last step. The bag is locked meanwhile.
    permit: Option<Spend>,
    /// The guild that shows the new name. Set in the last step.
    guild: Option<u32>,
    result: Receiver<Outcome>,
}

#[derive(Resource, Default)]
struct Renames {
    jobs: Vec<Job>,
    /// Checked names that wait for the player's yes.
    checked: HashMap<Entity, (Kind, String)>,
}

/// Why the name cannot be given, or nothing. Without a name only the right to
/// change it is checked.
async fn refusal(db: &mut PgConnection, kind: Kind, actor: u32, name: &str) -> Result<Option<u16>, sqlx::Error> {
    if kind == Kind::Guild {
        let master: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM local_guild_member WHERE character_id=$1 AND grade=3)",
        )
        .bind(actor as i32)
        .fetch_one(&mut *db)
        .await?;
        if !master {
            return Ok(Some(reason::NOT_MASTER));
        }
        // The war of a fortress is stored while it runs.
        let (fights, holds): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM local_fortress_applicant a JOIN local_fortress_war w
                       ON w.server_id=a.server_id AND w.fortress_id=a.fortress_id WHERE a.guild_id=m.guild_id),
                    EXISTS(SELECT 1 FROM local_fortress f WHERE f.guild_id=m.guild_id)
               FROM local_guild_member m WHERE m.character_id=$1",
        )
        .bind(actor as i32)
        .fetch_one(&mut *db)
        .await?;
        if fights || holds {
            return Ok(Some(if fights { reason::GUILD_AT_WAR } else { reason::HOLDS_FORTRESS }));
        }
    }
    if kind == Kind::Character {
        // A sold listing still holds gold for this seller. The storage lease
        // shows the name of its holder to the other members.
        let engaged: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM consignment_listings WHERE seller_id=$1)
                 OR EXISTS(SELECT 1 FROM local_guild_storage WHERE holder=$1 AND held_until>now())",
        )
        .bind(actor as i32)
        .fetch_one(&mut *db)
        .await?;
        if engaged {
            return Ok(Some(reason::ENGAGED));
        }
    }
    if kind == Kind::Alias {
        let used: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM character_jobs WHERE character_id=$1)")
            .bind(actor as i32)
            .fetch_one(&mut *db)
            .await?;
        if !used {
            return Ok(Some(reason::NO_ALIAS));
        }
    }
    if name.is_empty() {
        return Ok(None);
    }
    // The owner may change the case of the present name.
    let taken: bool = sqlx::query_scalar(match kind {
        Kind::Character => {
            "SELECT EXISTS(SELECT 1 FROM characters c JOIN characters me ON me.server_id=c.server_id
              WHERE me.id=$1 AND lower(c.charname)=lower($2) AND (c.id<>me.id OR c.charname=$2))
                 OR EXISTS(SELECT 1 FROM character_jobs j JOIN characters me ON me.server_id=j.server_id
              WHERE me.id=$1 AND lower(j.alias)=lower($2) AND j.character_id<>me.id)"
        },
        Kind::Guild => {
            "SELECT EXISTS(SELECT 1 FROM local_guild g JOIN characters me ON me.server_id=g.server_id
              WHERE me.id=$1 AND lower(g.name)=lower($2) AND (g.name=$2 OR g.id<>
                (SELECT guild_id FROM local_guild_member WHERE character_id=$1)))"
        },
        // Nobody may hide behind the name of another character.
        Kind::Alias => {
            "SELECT EXISTS(SELECT 1 FROM character_jobs j JOIN characters me ON me.server_id=j.server_id
              WHERE me.id=$1 AND lower(j.alias)=lower($2) AND (j.character_id<>me.id OR j.alias=$2))
                 OR EXISTS(SELECT 1 FROM characters c JOIN characters me ON me.server_id=c.server_id
              WHERE me.id=$1 AND lower(c.charname)=lower($2) AND c.id<>me.id)"
        },
    })
    .bind(actor as i32)
    .bind(name)
    .fetch_one(db)
    .await?;
    Ok(taken.then_some(kind.unavailable()))
}

async fn check(pool: PgPool, kind: Kind, actor: u32, name: String) -> Outcome {
    let checked = async { refusal(&mut *pool.acquire().await?, kind, actor, &name).await };
    match checked.await {
        Ok(None) => Outcome::Done,
        Ok(Some(reason)) => Outcome::Refused(reason),
        Err(error) => {
            tracing::error!(%error, actor, "Could not check a new name");
            Outcome::Failed
        },
    }
}

/// Only `Done` may be committed.
async fn write(
    db: &mut PgConnection,
    kind: Kind,
    actor: u32,
    name: &str,
    permit: Spend,
) -> Result<Outcome, sqlx::Error> {
    sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *db).await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(LOCK).execute(&mut *db).await?;
    if let Some(reason) = refusal(db, kind, actor, name).await? {
        return Ok(Outcome::Refused(reason));
    }
    if !permit.write(db, actor as i32).await? {
        return Ok(Outcome::Reload);
    }
    let changed = match kind {
        Kind::Character => {
            // Letters keep the name of their sender. An answer to the old one
            // could reach whoever takes that name next. Old letters have no ID.
            sqlx::query(
                "UPDATE personal_mail m SET sender=$2 FROM characters me,characters r
                  WHERE me.id=$1 AND r.id=m.recipient AND r.server_id=me.server_id
                    AND (m.sender_id=me.id OR m.sender_id IS NULL AND m.sender=me.charname)",
            )
            .bind(actor as i32)
            .bind(name)
            .execute(&mut *db)
            .await?;
            // The list of spent guild points keeps names too.
            sqlx::query(
                "UPDATE local_guild_spending s SET name=$2 FROM characters me,local_guild g
                  WHERE me.id=$1 AND g.id=s.guild_id AND g.server_id=me.server_id AND s.name=me.charname",
            )
            .bind(actor as i32)
            .bind(name)
            .execute(&mut *db)
            .await?;
            sqlx::query("UPDATE characters SET charname=$2 WHERE id=$1 AND deletion_end IS NULL")
        },
        Kind::Guild => sqlx::query(
            "UPDATE local_guild SET name=$2 WHERE id=(SELECT guild_id FROM local_guild_member WHERE character_id=$1 AND grade=3)",
        ),
        Kind::Alias => sqlx::query("UPDATE character_jobs SET alias=$2 WHERE character_id=$1"),
    }
    .bind(actor as i32)
    .bind(name)
    .execute(&mut *db)
    .await?;
    Ok(if changed.rows_affected() == 1 { Outcome::Done } else { Outcome::Reload })
}

async fn rename(pool: PgPool, kind: Kind, actor: u32, name: String, permit: Spend) -> Outcome {
    let attempt = async {
        let mut tx = pool.begin().await?;
        let outcome = write(&mut tx, kind, actor, &name, permit).await?;
        if outcome != Outcome::Done {
            tx.rollback().await?;
            return Ok(outcome);
        }
        // A connection loss at COMMIT cannot safely be treated as a rollback.
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), actor, "name change") {
            WriteOutcome::Stored => Outcome::Done,
            WriteOutcome::Rejected => Outcome::Failed,
            WriteOutcome::Uncertain => Outcome::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        // A character created at the same moment can still win the name.
        if error.as_database_error().is_some_and(|error| error.is_unique_violation()) {
            return Outcome::Refused(kind.unavailable());
        }
        tracing::error!(%error, actor, "Name change rolled back");
        Outcome::Failed
    })
}

#[derive(SystemParam)]
struct Store<'w> {
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

/// What a character can be in the middle of while others see the name.
#[derive(SystemParam)]
struct Engagements<'w, 's> {
    parties: Res<'w, Parties>,
    exchanges: Res<'w, Exchanges>,
    stalls: Res<'w, Stalls>,
    guilds: Res<'w, Directory>,
    votes: Res<'w, Queue>,
    rooms: Query<'w, 's, (), With<GuildStorage>>,
}

impl Engagements<'_, '_> {
    fn any(&self, player: Entity) -> bool {
        self.parties.engaged(player)
            || self.exchanges.busy(player)
            || self.stalls.others_inside(player).is_some()
            || self.rooms.contains(player)
            || self.guilds.0.get(&player).is_some_and(|guild| self.votes.votes(guild.0))
    }
}

type Bag = (&'static mut PlayerInventory, Option<&'static Target>, Option<&'static mut Career>);

/// Nothing in here may read the bag, which the systems change.
#[derive(QueryData)]
struct Owner {
    client: &'static Client,
    player: &'static Player,
    health: &'static Health,
    position: &'static Position,
}

impl OwnerItem<'_, '_> {
    fn ready(&self) -> bool {
        self.player.character.state == SpawningState::Finished && !self.health.is_dead()
    }
}

fn requests(
    config: Res<GameConfig>,
    mut renames: ResMut<Renames>,
    engagements: Engagements,
    players: Query<Owner>,
    mut bags: Query<Bag>,
    npcs: Query<(&GameEntity, &Position, &NPC)>,
    mut store: Store,
    mut requests: MessageReader<PlayerInputEvent<RenameRequest>>,
) {
    renames.checked.retain(|player, _| players.contains(*player));
    for event in requests.read() {
        let input = &event.input;
        let (Ok(peer), Ok((mut bag, target, career)), Some(kind)) =
            (players.get(event.player), bags.get_mut(event.player), Kind::of(input.kind))
        else {
            continue;
        };
        let nearby = target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(object, place, npc)| {
            object.unique_id == input.npc
                && npc.option_mask & (1 << kind.menu_bit()) != 0
                && place.gap_to(&peer.position) < MAX_TARGET_DISTANCE
        });
        // The client has no text for these.
        if !config.systems.renaming
            || !nearby
            || !peer.ready()
            || (kind == Kind::Alias && career.is_none())
            || renames.jobs.iter().any(|job| job.player == event.player)
        {
            continue;
        }
        // A trade or a stall also locks the bag, but has an answer.
        if kind == Kind::Character && engagements.any(event.player) {
            renames.checked.remove(&event.player);
            peer.client.send(RenameResponse::failure(input.kind, input.step, reason::ENGAGED));
            continue;
        }
        if bag.busy() {
            continue;
        }
        let no_alias = kind == Kind::Alias
            && (peer.player.user.job == 0 || career.is_none_or(|career| career.alias().is_none()));
        let at_war = kind == Kind::Guild
            && engagements.guilds.0.get(&event.player).is_some_and(|guild| engagements.votes.wages_war(guild.0));
        let hindrance = if no_alias {
            Some(reason::NO_ALIAS)
        } else if at_war {
            Some(reason::GUILD_AT_WAR)
        } else {
            side_of(&bag).map(|_| kind.outfit_worn())
        };
        if let Some(reason) = hindrance {
            renames.checked.remove(&event.player);
            peer.client.send(RenameResponse::failure(input.kind, input.step, reason));
            continue;
        }
        let (character, account) = (peer.player.character.id, peer.player.user.id);
        // A confirmation is good for one attempt.
        let checked = renames.checked.remove(&event.player);
        let name = match input.step {
            START => String::new(),
            CHECK => input.name.as_deref().unwrap_or_default().to_owned(),
            CONFIRM => match checked {
                Some((checked, name)) if checked == kind => name,
                _ => continue,
            },
            _ => continue,
        };
        let permit = kind.permit(&bag);
        let refused = if permit.is_none() {
            Some(reason::NO_PERMIT)
        } else if input.step != START && !kind.accepts(&name) {
            Some(kind.unavailable())
        } else {
            None
        };
        if let Some(reason) = refused {
            peer.client.send(RenameResponse::failure(input.kind, input.step, reason));
            continue;
        }
        let pool = (**store.pool).clone();
        let permit = permit.filter(|_| input.step == CONFIRM);
        let result = if let Some(permit) = permit {
            flush_inventory(&mut store.writes, &store.tasks, &store.pool, peer.player, &mut bag);
            bag.quest_pending = true;
            store.writes.enqueue(&store.tasks, account, rename(pool, kind, character, name.clone(), permit))
        } else {
            store.writes.enqueue(&store.tasks, account, check(pool, kind, character, name.clone()))
        };
        let guild = engagements.guilds.0.get(&event.player).filter(|_| permit.is_some()).map(|own| own.0);
        let job = Job { player: event.player, character, kind, step: input.step, name, permit, guild, result };
        renames.jobs.push(job);
    }
}

fn settle(
    mut renames: ResMut<Renames>,
    mut guilds: ResMut<Directory>,
    players: Query<Owner>,
    mut bags: Query<Bag>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    let renames = &mut *renames;
    for mut job in std::mem::take(&mut renames.jobs) {
        let outcome = match job.result.try_recv() {
            Err(TryRecvError::Empty) => {
                renames.jobs.push(job);
                continue;
            },
            // An earlier save of this account was lost.
            Err(TryRecvError::Closed) => Outcome::Reload,
            Ok(outcome) => outcome,
        };
        if job.permit.is_some() && outcome == Outcome::Done {
            tracing::info!(character = job.character, kind = ?job.kind, name = job.name, "Name changed");
        }
        let stored = matches!(outcome, Outcome::Done | Outcome::Reload);
        if let Some(guild) = job.guild.filter(|_| stored) {
            // Members see the new name even if the master has left meanwhile.
            guilds.reload(guild);
        }
        let peer = players.get(job.player).ok().filter(|peer| peer.player.character.id == job.character);
        let (Some(peer), Ok((mut bag, _, career))) = (peer, bags.get_mut(job.player)) else { continue };
        finish(job, outcome, &peer, &mut bag, career, &mut renames.checked, &mut disconnect);
    }
}

fn finish(
    job: Job,
    outcome: Outcome,
    peer: &OwnerItem,
    bag: &mut PlayerInventory,
    career: Option<Mut<Career>>,
    checked: &mut HashMap<Entity, (Kind, String)>,
    disconnect: &mut MessageWriter<ClientDisconnectedEvent>,
) {
    let kind = job.kind.wire();
    let refuse = |reason| peer.client.send(RenameResponse::failure(kind, job.step, reason));
    match (outcome, job.permit) {
        (Outcome::Done, None) => {
            peer.client.send(RenameResponse::success(kind, job.step, &job.name));
            if job.step == CHECK {
                checked.insert(job.player, (job.kind, job.name));
            }
            return;
        },
        (Outcome::Done, Some(permit)) => {
            if let Some(packet) = permit.show(bag) {
                bag.quest_pending = false;
                peer.client.send(packet);
                peer.client.send(RenameResponse::success(kind, job.step, &job.name));
                match (job.kind, career) {
                    (Kind::Guild, _) => return,
                    (Kind::Alias, Some(mut career)) => {
                        // The client takes a new alias only from this answer.
                        career.rename(job.name.clone());
                        peer.client.send(JobResponse::alias(job.name));
                        return;
                    },
                    _ => {},
                }
                // No message that renames a character in a running client is
                // known. The next login shows the new name everywhere.
            }
        },
        (Outcome::Refused(reason), permit) => {
            if permit.is_some() {
                bag.quest_pending = false;
            }
            return refuse(reason);
        },
        (Outcome::Failed, permit) => {
            if permit.is_some() {
                bag.quest_pending = false;
            }
            return refuse(job.kind.unavailable());
        },
        (Outcome::Reload, None) => return refuse(job.kind.unavailable()),
        // Only a reload can tell what the bag holds. It stays locked.
        (Outcome::Reload, Some(_)) => {
            tracing::warn!(character = job.character, "Name change was not acknowledged. Reload required.");
        },
    }
    disconnect.write(ClientDisconnectedEvent(job.player));
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Renames>()
        .add_message::<PlayerInputEvent<RenameRequest>>()
        .add_systems(Update, (settle, requests).chain());
}

#[cfg(test)]
#[path = "renaming_tests.rs"]
mod tests;
