//! Opening the Cave of Discipline and paying for it. `instance::cave` has the cave itself.
use super::store::{Purse, Settled};
use super::{war, Campaign, Fortresses, Job, Master, Pending, Saves, Work};
use crate::chat::guild_extras::{lock_guilds, record_spending};
use crate::game::instance::{CaveCall, CaveFee, Caves};
use crate::game::recovery::Recovery;
use bevy::prelude::*;
use silkroad_protocol::fortress::{codes, ManageReply};
use sqlx::PgConnection;

/// refsiegedungeon.txt, the same for all four fortresses.
const PER_DAY: i16 = 2;
pub(super) const GOLD: u64 = 600_000;
pub(super) const GUILD_POINTS: i32 = 3_000;
/// "Cave" in the list of spent guild points (00EB22A0).
const PURPOSE: u8 = 7;

/// The guild of this character, if it owns the fortress.
async fn owner(db: &mut PgConnection, server: i32, fortress: i16, character: i32, master: bool) -> Result<Option<i32>, sqlx::Error> {
    lock_guilds(db).await?;
    sqlx::query_scalar(
        "SELECT f.guild_id FROM local_fortress f
         JOIN local_guild_member m ON m.guild_id = f.guild_id AND m.character_id = $3 AND (m.grade = 3 OR NOT $4)
         JOIN characters c ON c.id = m.character_id AND c.deletion_end IS NULL
         WHERE f.server_id = $1 AND f.fortress_id = $2",
    )
    .bind(server)
    .bind(fortress)
    .bind(character)
    .bind(master)
    .fetch_optional(db)
    .await
}

/// How many caves were opened today. The day is the UTC day of the database, as for the other dungeons.
pub(super) async fn count(db: &mut PgConnection, server: i32, fortress: i16, character: i32) -> Result<Settled, sqlx::Error> {
    if owner(db, server, fortress, character, false).await?.is_none() {
        return Ok(Settled::Refused(codes::NOT_MASTER));
    }
    let created: Option<i16> = sqlx::query_scalar(
        "SELECT created FROM local_fortress_cave
         WHERE server_id = $1 AND fortress_id = $2 AND day = (now() AT TIME ZONE 'utc')::date",
    )
    .bind(server)
    .bind(fortress)
    .fetch_optional(db)
    .await?;
    Ok(Settled::Caves { created: created.unwrap_or(0) as u8 })
}

pub(super) async fn create(db: &mut PgConnection, server: i32, fortress: i16, character: i32) -> Result<Settled, sqlx::Error> {
    let Some(guild) = owner(db, server, fortress, character, true).await? else {
        return Ok(Settled::Refused(codes::NOT_MASTER));
    };
    let counted = sqlx::query(
        "INSERT INTO local_fortress_cave AS c (server_id, fortress_id, day, created)
         VALUES ($1, $2, (now() AT TIME ZONE 'utc')::date, 1)
         ON CONFLICT (server_id, fortress_id) DO UPDATE SET
           created = CASE WHEN c.day = EXCLUDED.day THEN c.created + 1 ELSE 1 END, day = EXCLUDED.day
         WHERE c.day <> EXCLUDED.day OR c.created < $3",
    )
    .bind(server)
    .bind(fortress)
    .bind(PER_DAY)
    .execute(db)
    .await?;
    Ok(if counted.rows_affected() == 1 {
        Settled::CaveOpened { guild: guild as u32 }
    } else {
        Settled::Refused(codes::NO_MORE_CAVES)
    })
}

/// Gold of the player and points of the guild, both or none.
pub(super) async fn pay(
    db: &mut PgConnection, server: i32, fortress: i16, character: i32, purse: Purse,
) -> Result<Settled, sqlx::Error> {
    let Some(guild) = owner(db, server, fortress, character, false).await? else {
        return Ok(Settled::Refused(codes::NOT_MASTER));
    };
    let Some((before, after)) = i64::try_from(purse.gold).ok().zip(purse.gold.checked_sub(GOLD).map(|left| left as i64)) else {
        return Ok(Settled::Refused(codes::GOLD));
    };
    let points = sqlx::query("UPDATE local_guild SET points = points - $2 WHERE id = $1 AND points >= $2")
        .bind(guild)
        .bind(GUILD_POINTS)
        .execute(&mut *db)
        .await?;
    if points.rows_affected() != 1 {
        return Ok(Settled::Refused(codes::GUILD_POINTS));
    }
    record_spending(db, guild, character, GUILD_POINTS, PURPOSE).await?;
    let gold = sqlx::query(
        "UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4 AND deletion_end IS NULL",
    )
    .bind(after)
    .bind(character)
    .bind(purse.account)
    .bind(before)
    .execute(db)
    .await?;
    Ok(if gold.rows_affected() == 1 { Settled::CavePaid { guild: guild as u32 } } else { Settled::Unknown })
}

/// The cave let the player in, so the fee is due.
pub(super) fn collect(
    mut due: MessageReader<CaveFee>,
    mut players: Query<Master, Without<Recovery>>,
    mut work: ResMut<Work>,
    mut saves: Saves,
) {
    for &CaveFee { player: entity, fortress } in due.read() {
        let Ok((_, client, player, _, _, _, gold, mut bag, _)) = players.get_mut(entity) else { continue };
        let refuse = |error| client.send(ManageReply::Refused { kind: 0x1f, error });
        if gold.amount() < GOLD {
            refuse(codes::GOLD);
            continue;
        }
        if bag.busy() || work.jobs.iter().any(|job| job.player == entity) {
            refuse(codes::WRONG_STATE);
            continue;
        }
        let (account, character) = (player.user.id, player.character.id);
        let order = super::store::Order::PayCave(Purse { gold: gold.amount(), account });
        let run = super::store::run((**saves.pool).clone(), saves.server.0, fortress, character, order);
        let Some(write) = saves.progression.enqueue_wallet(&mut saves.vitals, &saves.tasks, account, character, run) else {
            refuse(codes::WRONG_STATE);
            continue;
        };
        bag.quest_pending = true;
        let result = Pending::Wallet(write);
        work.jobs.push(Job { player: entity, character, fortress, kind: Some(0x1f), result, discarding: false });
    }
}

/// Only the guild that opened a cave has it, and not during a war.
pub(super) fn watch(fortresses: Res<Fortresses>, wars: Res<war::Wars>, caves: Res<Caves>, mut calls: MessageWriter<CaveCall>) {
    if fortresses.owned.is_none() {
        return;
    }
    for (fortress, guild) in caves.open() {
        let owned = fortresses.holding(fortress).is_some_and(|holding| holding.guild == guild);
        if !owned || wars.settling(fortress) {
            calls.write(CaveCall::Close { fortress });
        }
    }
}

impl Campaign<'_, '_> {
    /// Entering and opening need the cave, and opening the master.
    pub(super) fn cave_refusal(&self, player: Entity, fortress: u32, opens: bool) -> Option<u16> {
        let open = self.caves.open().any(|(other, _)| other == fortress);
        if !opens {
            return (!open).then_some(codes::NO_CAVE);
        }
        if !self.ranks.is_master(player) {
            Some(codes::NOT_MASTER)
        } else if open {
            Some(codes::CAVE_EXISTS)
        } else {
            (!self.caves.ready()).then_some(codes::CAVE_FAILED)
        }
    }
}
