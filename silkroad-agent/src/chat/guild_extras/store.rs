//! The guild transactions. Each one reads grade, rights, level and points
//! again behind the lock that every other guild command takes.
use super::rules::*;
use super::history::record;
use crate::persistence::WriteOutcome;
use silkroad_protocol::guild_events::SPENT_ON_LEVEL;
use silkroad_protocol::guild_extras::*;
use sqlx::{PgConnection, PgPool};

#[derive(Clone, Debug)]
pub(super) enum Change {
    Notice(Notice),
    Title { member: i32, title: String },
    /// `left` is what the player keeps, as in every other save of skill points.
    Contribute { amount: i32, left: i32 },
    /// Server-only. Never write or reserve the hunter's personal SP.
    Hunt(i32),
    /// The guild of `actor` asked and the master of this guild accepted.
    Ally { master: i32, guild: i32 },
    LeaveAlliance,
    ExpelAlly { guild: i32 },
    /// 0 takes the role away.
    Role { member: i32, role: u8 },
}

/// Capture the alliance under the same lock as the deletion. Once the
/// transaction commits a fresh read can no longer identify the old roster.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Saved {
    pub guilds: Vec<i32>,
    pub departure: Option<(u32, AllianceDeparture)>,
}

impl Saved {
    pub(super) fn sync(guilds: Vec<i32>) -> Self {
        Self { guilds, departure: None }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Settled {
    /// Stored. The clients in these guilds need the new state.
    Saved(Saved),
    /// Nothing changed.
    Refused(u16),
    /// The connection was lost at the commit.
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Raised {
    Saved { cost: u64 },
    Refused(u16),
    /// The stored wallet differs from the live one, or the commit result is unknown.
    Reload,
}

/// The lock of `local_guild_command`.
pub(crate) async fn lock_guilds(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(781036721)").execute(db).await.map(drop)
}

struct Seat {
    grade: i16,
    rights: i32,
    level: u8,
    points: i32,
}

impl Seat {
    fn master(&self) -> bool {
        self.grade == 3
    }

    fn can(&self, right: i32) -> bool {
        self.rights & right != 0
    }
}

async fn seat(db: &mut PgConnection, character: i32, guild: i32) -> Result<Option<Seat>, sqlx::Error> {
    let row: Option<(i16, i32, i16, i32)> = sqlx::query_as(
        "SELECT m.grade, m.rights, g.level, g.points FROM local_guild_member m
         JOIN local_guild g ON g.id = m.guild_id JOIN characters c ON c.id = m.character_id
         WHERE m.character_id = $1 AND m.guild_id = $2 AND c.deletion_end IS NULL",
    )
    .bind(character)
    .bind(guild)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(grade, rights, level, points)| Seat { grade, rights, level: level as u8, points }))
}

pub(super) async fn run(pool: PgPool, actor: i32, guild: i32, change: Change) -> Settled {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let saved = match apply(&mut tx, actor, guild, &change).await? {
            Ok(saved) => saved,
            Err(error) => {
                tx.rollback().await?;
                return Ok(Settled::Refused(error));
            },
        };
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), actor as u32, "guild change") {
            WriteOutcome::Stored => Settled::Saved(saved),
            WriteOutcome::Rejected => Settled::Refused(NOT_DONE),
            WriteOutcome::Uncertain => Settled::Unknown,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Guild change rolled back");
        Settled::Refused(NOT_DONE)
    })
}

/// Only `Ok(Ok(_))` may be committed.
pub(super) async fn apply(
    db: &mut PgConnection,
    actor: i32,
    guild: i32,
    change: &Change,
) -> Result<Result<Saved, u16>, sqlx::Error> {
    lock_guilds(db).await?;
    let Some(seat) = seat(db, actor, guild).await? else { return Ok(Err(DENIED)) };
    match change {
        Change::Notice(notice) => {
            if !seat.can(CAN_NOTICE) {
                return Ok(Err(DENIED));
            }
            sqlx::query("UPDATE local_guild SET notice_title = $1, notice = $2 WHERE id = $3")
                .bind(&notice.title)
                .bind(&notice.text)
                .bind(guild)
                .execute(db)
                .await?;
        },
        Change::Title { member, title } => {
            if !seat.can(CAN_TITLE) || seat.level < TITLE_LEVEL {
                return Ok(Err(DENIED));
            }
            // Only the master may name the master.
            let named = sqlx::query(
                "UPDATE local_guild_member SET title = $1
                 WHERE character_id = $2 AND guild_id = $3 AND (grade < 3 OR character_id = $4)",
            )
            .bind(title)
            .bind(member)
            .bind(guild)
            .bind(actor)
            .execute(db)
            .await?;
            if named.rows_affected() != 1 {
                return Ok(Err(NO_MEMBER));
            }
        },
        Change::Hunt(amount) | Change::Contribute { amount, .. } => {
            let room = MAX_POINTS.saturating_sub(seat.points);
            let amount = match change {
                Change::Hunt(_) => (*amount).min(room),
                _ => *amount,
            };
            if amount <= 0 || amount > room {
                return Ok(Err(NOT_DONE));
            }
            sqlx::query("UPDATE local_guild SET points = points + $1 WHERE id = $2")
                .bind(amount)
                .bind(guild)
                .execute(&mut *db)
                .await?;
            sqlx::query(
                "UPDATE local_guild_member
                 SET contribution = LEAST(contribution::bigint + $1, 2147483647)::integer WHERE character_id = $2",
            )
            .bind(amount)
            .bind(actor)
            .execute(&mut *db)
            .await?;
            let Change::Contribute { left, .. } = change else {
                return Ok(Ok(Saved::sync(vec![guild])));
            };
            let paid = sqlx::query("UPDATE characters SET sp = $1 WHERE id = $2 AND deletion_end IS NULL")
                .bind(left)
                .bind(actor)
                .execute(db)
                .await?;
            if paid.rows_affected() != 1 {
                return Ok(Err(NOT_DONE));
            }
        },
        Change::Ally { master, guild: joining } => {
            return ally(db, guild, seat, *master, *joining).await;
        },
        Change::LeaveAlliance => {
            if !seat.master() {
                return Ok(Err(DENIED));
            }
            let Some((alliance, leader, guilds)) = alliance(db, guild).await? else {
                return Ok(Err(NO_GUILD));
            };
            let change = if leader == guild {
                AllianceDeparture::Breakup
            } else {
                AllianceDeparture::Left { guild: guild as u32 }
            };
            return leave(db, alliance, guilds, change).await;
        },
        Change::Role { member, role } => return assign(db, guild, seat, *member, *role).await,
        Change::ExpelAlly { guild: target } => {
            if *target == guild {
                return Ok(Err(OWN_GUILD));
            }
            match alliance(db, guild).await? {
                Some((_, leader, _)) if leader != guild || !seat.master() => return Ok(Err(DENIED)),
                Some((alliance, _, guilds)) if guilds.contains(target) => {
                    let change = AllianceDeparture::Expelled { guild: *target as u32 };
                    return leave(db, alliance, guilds, change).await;
                },
                _ => return Ok(Err(NO_GUILD)),
            }
        },
    }
    Ok(Ok(Saved::sync(vec![guild])))
}

async fn owns_fortress(db: &mut PgConnection, guild: i32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM local_fortress WHERE guild_id = $1)").bind(guild).fetch_one(db).await
}

async fn assign(
    db: &mut PgConnection,
    guild: i32,
    actor: Seat,
    member: i32,
    role: u8,
) -> Result<Result<Saved, u16>, sqlx::Error> {
    if !actor.master() {
        return Ok(Err(DENIED));
    }
    let known: Option<(i16, i16)> =
        sqlx::query_as("SELECT grade, role FROM local_guild_member WHERE character_id = $1 AND guild_id = $2")
            .bind(member)
            .bind(guild)
            .fetch_optional(&mut *db)
            .await?;
    let refusal = match known {
        None => Some(NO_MEMBER),
        Some((3, _)) => Some(ROLE_OF_MASTER),
        Some((_, 0)) if role == 0 => Some(NO_ROLE),
        Some(_) if role == 0 => None,
        Some((_, 0)) => match role_rules(role) {
            None => Some(NOT_DONE),
            Some((_, true)) if !owns_fortress(db, guild).await? => Some(NO_FORTRESS),
            Some((limit, _)) => {
                let holders: i64 =
                    sqlx::query_scalar("SELECT count(*) FROM local_guild_member WHERE guild_id = $1 AND role = $2")
                        .bind(guild)
                        .bind(i16::from(role))
                        .fetch_one(&mut *db)
                        .await?;
                (holders >= limit).then_some(ROLE_TAKEN)
            },
        },
        Some(_) => Some(HAS_ROLE),
    };
    if let Some(error) = refusal {
        return Ok(Err(error));
    }
    sqlx::query("UPDATE local_guild_member SET role = $1 WHERE character_id = $2 AND guild_id = $3")
        .bind(i16::from(role))
        .bind(member)
        .bind(guild)
        .execute(db)
        .await?;
    Ok(Ok(Saved::sync(vec![guild])))
}

type Alliance = (i32, i32, Vec<i32>);

/// The ID, the leading guild and all guilds. One guild alone is no alliance.
async fn alliance(db: &mut PgConnection, guild: i32) -> Result<Option<Alliance>, sqlx::Error> {
    let found: Option<Alliance> = sqlx::query_as(
        "SELECT a.id, a.leader, array_agg(o.guild_id ORDER BY o.guild_id) FROM local_alliance_guild p
         JOIN local_alliance a ON a.id = p.alliance_id JOIN local_alliance_guild o ON o.alliance_id = a.id
         WHERE p.guild_id = $1 GROUP BY a.id, a.leader",
    )
    .bind(guild)
    .fetch_optional(&mut *db)
    .await?;
    if let Some((id, _, guilds)) = &found {
        if guilds.len() < 2 {
            sqlx::query("DELETE FROM local_alliance WHERE id = $1").bind(id).execute(db).await?;
            return Ok(None);
        }
    }
    Ok(found)
}

async fn leave(
    db: &mut PgConnection,
    alliance: i32,
    guilds: Vec<i32>,
    change: AllianceDeparture,
) -> Result<Result<Saved, u16>, sqlx::Error> {
    let change = if guilds.len() <= 2 { AllianceDeparture::Breakup } else { change };
    let (statement, id) = match change {
        AllianceDeparture::Breakup => ("DELETE FROM local_alliance WHERE id = $1", alliance),
        AllianceDeparture::Left { guild } | AllianceDeparture::Expelled { guild } => {
            ("DELETE FROM local_alliance_guild WHERE guild_id = $1", guild as i32)
        },
    };
    sqlx::query(statement).bind(id).execute(db).await?;
    Ok(Ok(Saved { guilds, departure: Some((alliance as u32, change)) }))
}

async fn ally(
    db: &mut PgConnection,
    guild: i32,
    leader: Seat,
    master: i32,
    joining: i32,
) -> Result<Result<Saved, u16>, sqlx::Error> {
    if guild == joining {
        return Ok(Err(OWN_GUILD));
    }
    let Some(joiner) = seat(db, master, joining).await? else { return Ok(Err(TARGET_DENIED)) };
    if !leader.master() {
        return Ok(Err(DENIED));
    }
    if !joiner.master() {
        return Ok(Err(TARGET_DENIED));
    }
    if leader.level < ALLIANCE_LEVEL {
        return Ok(Err(FOUNDER_LEVEL));
    }
    if joiner.level < ALLIANCE_LEVEL {
        return Ok(Err(JOINER_LEVEL));
    }
    let own = alliance(db, guild).await?;
    match alliance(db, joining).await? {
        Some(theirs) if own.as_ref().is_some_and(|own| own.0 == theirs.0) => return Ok(Err(ALLIED_ALREADY)),
        Some(_) => return Ok(Err(TARGET_ALLIED)),
        None => {},
    }
    let (id, mut guilds) = match own {
        Some((_, first, _)) if first != guild => return Ok(Err(DENIED)),
        Some((_, _, guilds)) if guilds.len() >= MAX_ALLIED_GUILDS => return Ok(Err(ALLIANCE_FULL)),
        Some((id, _, guilds)) => (id, guilds),
        None => {
            let id: i32 = sqlx::query_scalar("INSERT INTO local_alliance (leader) VALUES ($1) RETURNING id")
                .bind(guild)
                .fetch_one(&mut *db)
                .await?;
            join(db, id, guild).await?;
            (id, vec![guild])
        },
    };
    join(db, id, joining).await?;
    guilds.push(joining);
    Ok(Ok(Saved::sync(guilds)))
}

async fn join(db: &mut PgConnection, alliance: i32, guild: i32) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO local_alliance_guild (guild_id, alliance_id) VALUES ($1, $2)")
        .bind(guild)
        .bind(alliance)
        .execute(db)
        .await
        .map(drop)
}

pub(super) async fn raise(pool: PgPool, account: i32, actor: i32, guild: i32, gold: u64) -> Raised {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let outcome = try_raise(&mut tx, account, actor, guild, gold).await?;
        if !matches!(outcome, Raised::Saved { .. }) {
            tx.rollback().await?;
            return Ok(outcome);
        }
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), actor as u32, "guild level") {
            WriteOutcome::Stored => outcome,
            WriteOutcome::Rejected => Raised::Refused(NOT_DONE),
            WriteOutcome::Uncertain => Raised::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Guild level rolled back");
        Raised::Refused(NOT_DONE)
    })
}

/// Only `Saved` may be committed.
pub(super) async fn try_raise(
    db: &mut PgConnection,
    account: i32,
    actor: i32,
    guild: i32,
    gold: u64,
) -> Result<Raised, sqlx::Error> {
    lock_guilds(db).await?;
    let Some(seat) = seat(db, actor, guild).await?.filter(Seat::master) else {
        return Ok(Raised::Refused(DENIED));
    };
    let Some((points, cost)) = level_cost(seat.level) else { return Ok(Raised::Refused(LEVEL_FULL)) };
    if seat.points < points as i32 {
        return Ok(Raised::Refused(FEW_POINTS));
    }
    let Some(left) = gold.checked_sub(cost) else { return Ok(Raised::Refused(FEW_GOLD)) };
    let (Ok(gold), Ok(left)) = (i64::try_from(gold), i64::try_from(left)) else { return Ok(Raised::Reload) };
    let paid = sqlx::query(
        "UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4 AND deletion_end IS NULL",
    )
    .bind(left)
    .bind(actor)
    .bind(account)
    .bind(gold)
    .execute(&mut *db)
    .await?;
    if paid.rows_affected() != 1 {
        return Ok(Raised::Reload);
    }
    sqlx::query("UPDATE local_guild SET level = level + 1, points = points - $1 WHERE id = $2")
        .bind(points as i32)
        .bind(guild)
        .execute(&mut *db)
        .await?;
    record(db, guild, actor, points as i32, SPENT_ON_LEVEL).await?;
    Ok(Raised::Saved { cost })
}
