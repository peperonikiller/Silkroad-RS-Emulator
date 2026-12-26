//! Academies in the database. Every rule about places, levels and waiting
//! times is checked here, under one lock, right before the change.
use super::rules::*;
use chrono::{DateTime, Utc};
use silkroad_protocol::academy::{AcademyNotice, AcademyRole, DISBANDING_LOCKED, FOUNDING_LOCKED};
use sqlx::{PgConnection, PgPool};

const LOCK: i64 = 781036722;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Seat {
    pub character: u32,
    pub name: String,
    pub model: u32,
    pub role: AcademyRole,
    /// As last saved. Online members use their live levels.
    pub level: u8,
    pub max_level: u8,
    pub joined: DateTime<Utc>,
    pub entry: u8,
    pub honor: u32,
    pub graduates: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Recruiting {
    pub kind: u8,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub id: u32,
    pub revision: i32,
    pub founded: DateTime<Utc>,
    pub notice: AcademyNotice,
    pub recruiting: Option<Recruiting>,
    /// The guardian first, then by the time of joining.
    pub seats: Vec<Seat>,
}

impl Group {
    pub fn seat(&self, character: u32) -> Option<&Seat> {
        self.seats.iter().find(|seat| seat.character == character)
    }

    pub fn guardian(&self) -> Option<&Seat> {
        self.seats.iter().find(|seat| seat.role == AcademyRole::Guardian)
    }

    pub fn count(&self, role: AcademyRole) -> usize {
        self.seats.iter().filter(|seat| seat.role == role).count()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Command {
    /// Only find out where the character belongs.
    Look,
    Join {
        academy: u32,
        candidate: u32,
        /// The highest level that the candidate has reached.
        level: u8,
        /// The kind of listing that an application answers.
        listed: Option<u8>,
    },
    Leave,
    Ban { name: String },
    /// With the evaluation of the guardian, from 0 to 4.
    Graduate { level: u8, rating: u8 },
    /// The live level when the member is online.
    ForceGraduate { name: String, level: Option<u8> },
    Notice(AcademyNotice),
    Publish(Recruiting),
    Edit(Recruiting),
    Unpublish,
    Disband,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Refusal {
    pub reason: u16,
    /// Seconds until a waiting time ends.
    pub remaining: Option<u32>,
}

impl From<u16> for Refusal {
    fn from(reason: u16) -> Self {
        Refusal { reason, remaining: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Exit {
    Left,
    Banned,
    Graduated { forced: bool },
    /// Deleted characters. Shown without a text.
    Gone,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Report {
    pub refusal: Option<Refusal>,
    pub groups: Vec<Group>,
    pub closed: Vec<u32>,
    pub exits: Vec<(u32, Exit)>,
    pub reward: Option<u32>,
}

pub(super) async fn run(pool: PgPool, actor: u32, command: Command) -> Result<Report, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let rewards = std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() == Ok("1");
    let report = execute(&mut tx, actor, command, rewards).await?;
    tx.commit().await?;
    Ok(report)
}

/// A refused command has written nothing except the succession.
pub(super) async fn execute(db: &mut PgConnection, actor: u32, command: Command, rewards: bool) -> Result<Report, sqlx::Error> {
    let (mut report, mut touched) = prepare(db).await?;
    match apply(db, actor, command, &mut report, rewards).await? {
        Ok(Some(academy)) => touched.push(academy),
        Ok(None) => {},
        Err(refusal) => report.refusal = Some(refusal),
    }
    touched.retain(|id| !report.closed.contains(id));
    report.groups = load(db, &touched).await?;
    Ok(report)
}

/// Everything that changes an academy waits here first.
pub(super) async fn lock(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *db).await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(LOCK).execute(db).await?;
    Ok(())
}

/// Take the honor points for a purchase. False means that nothing was changed.
pub(crate) async fn spend_honor(db: &mut PgConnection, character: i32, points: u32) -> Result<bool, sqlx::Error> {
    lock(db).await?;
    let academy: Option<i32> = sqlx::query_scalar(
        "UPDATE local_academy_standing s SET honor=s.honor-$2 FROM local_academy_member m
          WHERE s.character_id=$1 AND m.character_id=s.character_id AND s.honor>=$2 RETURNING m.academy_id",
    )
    .bind(character)
    .bind(points as i32)
    .fetch_optional(&mut *db)
    .await?;
    let Some(academy) = academy else { return Ok(false) };
    grown(db, academy as u32).await?;
    Ok(true)
}

/// Lock, then settle what deleted characters left behind. Also returns the
/// academies that this changed.
async fn prepare(db: &mut PgConnection) -> Result<(Report, Vec<u32>), sqlx::Error> {
    lock(db).await?;
    let rows: Vec<(i32, String, Option<i32>)> =
        sqlx::query_as("SELECT affected,outcome,person FROM local_academy_succession()").fetch_all(&mut *db).await?;
    let mut report = Report::default();
    let mut touched = Vec::new();
    for (academy, outcome, person) in rows {
        tracing::info!(academy, outcome, person, "Academy changed after a character was deleted");
        match (outcome.as_str(), person) {
            ("Closed", _) => report.closed.push(academy as u32),
            ("Place freed", Some(person)) => report.exits.push((person as u32, Exit::Gone)),
            _ => {},
        }
        touched.push(academy as u32);
    }
    Ok((report, touched))
}

struct Place {
    academy: u32,
    role: AcademyRole,
    /// Joined at least a day ago.
    settled: bool,
    max_level: u8,
}

fn role(value: i16) -> AcademyRole {
    match value {
        0 => AcademyRole::Guardian,
        1 => AcademyRole::Assistant,
        _ => AcademyRole::Apprentice,
    }
}

const PLACE: &str = "SELECT m.character_id,m.academy_id,m.role,m.joined<=now()-interval '24 hours',c.max_level
   FROM local_academy_member m JOIN characters c ON c.id=m.character_id";

type PlaceRow = (i32, i32, i16, bool, i16);

fn place((id, academy, kind, settled, max_level): PlaceRow) -> (u32, Place) {
    (id as u32, Place { academy: academy as u32, role: role(kind), settled, max_level: max_level as u8 })
}

async fn place_of(db: &mut PgConnection, character: u32) -> Result<Option<Place>, sqlx::Error> {
    let row = sqlx::query_as::<_, PlaceRow>(&format!("{PLACE} WHERE m.character_id=$1"))
        .bind(character as i32)
        .fetch_optional(db)
        .await?;
    Ok(row.map(|row| place(row).1))
}

/// A member of the academy other than the guardian.
async fn pupil(db: &mut PgConnection, academy: u32, name: &str) -> Result<Option<(u32, Place)>, sqlx::Error> {
    let row = sqlx::query_as::<_, PlaceRow>(&format!(
        "{PLACE} WHERE m.academy_id=$1 AND m.role>0 AND lower(c.charname)=lower($2)"
    ))
    .bind(academy as i32)
    .bind(name)
    .fetch_optional(db)
    .await?;
    Ok(row.map(place))
}

/// The academy and what it looks for.
async fn guarded(db: &mut PgConnection, actor: u32) -> Result<Result<(u32, Option<i16>), u16>, sqlx::Error> {
    let own = match place_of(db, actor).await? {
        None => return Ok(Err(reason::NOT_A_MEMBER)),
        Some(place) if place.role != AcademyRole::Guardian => return Ok(Err(reason::FAILED)),
        Some(place) => place.academy,
    };
    let recruiting = sqlx::query_scalar("SELECT recruit_kind FROM local_academy WHERE id=$1")
        .bind(own as i32)
        .fetch_one(db)
        .await?;
    Ok(Ok((own, recruiting)))
}

async fn full(db: &mut PgConnection, academy: u32, role: AcademyRole) -> Result<Option<u16>, sqlx::Error> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM local_academy_member WHERE academy_id=$1 AND role=$2")
        .bind(academy as i32)
        .bind(role as i16)
        .fetch_one(db)
        .await?;
    Ok((count >= places(role) as i64).then_some(match role {
        AcademyRole::Assistant => reason::ASSISTANTS_FULL,
        _ => reason::APPRENTICES_FULL,
    }))
}

/// After banning an apprentice the academy takes no new ones for a day.
async fn recruiting_locked(db: &mut PgConnection, academy: u32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT coalesce(apprentice_banned>now()-interval '24 hours',false) FROM local_academy WHERE id=$1",
    )
    .bind(academy as i32)
    .fetch_one(db)
    .await
}

async fn grown(db: &mut PgConnection, academy: u32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE local_academy SET revision=revision+1 WHERE id=$1").bind(academy as i32).execute(db).await?;
    Ok(())
}

async fn remove(db: &mut PgConnection, academy: u32, character: u32) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM local_academy_member WHERE character_id=$1").bind(character as i32).execute(&mut *db).await?;
    grown(db, academy).await
}

macro_rules! accept {
    ($checked:expr) => {
        match $checked {
            Ok(value) => value,
            Err(reason) => return Ok(Err(reason.into())),
        }
    };
}

async fn apply(
    db: &mut PgConnection,
    actor: u32,
    command: Command,
    report: &mut Report,
    rewards: bool,
) -> Result<Result<Option<u32>, Refusal>, sqlx::Error> {
    let refuse = |reason: u16| Ok(Err(Refusal::from(reason)));
    match command {
        Command::Look => return Ok(Ok(place_of(db, actor).await?.map(|place| place.academy))),
        Command::Leave => {
            let Some(own) = place_of(db, actor).await? else { return refuse(reason::NOT_A_MEMBER) };
            let hours = match own.role {
                AcademyRole::Guardian => return refuse(reason::FAILED),
                AcademyRole::Assistant => ASSISTANT_REJOIN_HOURS,
                AcademyRole::Apprentice => APPRENTICE_REJOIN_HOURS,
            };
            if !own.settled {
                return refuse(reason::LEAVING_LOCKED);
            }
            if own.role == AcademyRole::Assistant {
                sqlx::query("UPDATE local_academy_standing SET honor=greatest(honor-$2,0) WHERE character_id=$1")
                    .bind(actor as i32)
                    .bind(ASSISTANT_LEAVING_COST)
                    .execute(&mut *db)
                    .await?;
            }
            remove(db, own.academy, actor).await?;
            sqlx::query(
                "INSERT INTO local_academy_wait(character_id,may_join) VALUES($1,now()+make_interval(hours=>$2))
                 ON CONFLICT(character_id) DO UPDATE SET may_join=excluded.may_join",
            )
            .bind(actor as i32)
            .bind(hours)
            .execute(&mut *db)
            .await?;
            report.exits.push((actor, Exit::Left));
            return Ok(Ok(Some(own.academy)));
        },
        Command::Graduate { level, rating } => {
            let Some(own) = place_of(db, actor).await? else { return refuse(reason::NOT_A_MEMBER) };
            match graduation_level(own.role) {
                None => return refuse(reason::FAILED),
                Some(needed) if level.max(own.max_level) < needed => return refuse(reason::GRADUATION_LEVEL),
                Some(_) => {},
            }
            if own.role == AcademyRole::Apprentice {
                report.reward = graduate(db, own.academy, actor, rating, rewards).await?;
            }
            remove(db, own.academy, actor).await?;
            report.exits.push((actor, Exit::Graduated { forced: false }));
            return Ok(Ok(Some(own.academy)));
        },
        _ => {},
    }
    // Everything else belongs to the guardian.
    let (own, recruiting) = accept!(guarded(db, actor).await?);
    match command {
        Command::Join { academy, candidate, level, listed } => {
            if academy != own {
                return refuse(reason::FAILED);
            }
            accept!(join(db, own, recruiting, candidate, level, listed).await?);
        },
        Command::Ban { name } => {
            if recruiting.is_some() {
                return refuse(reason::LISTED_BAN);
            }
            let Some((target, place)) = pupil(db, own, &name).await? else { return refuse(reason::FAILED) };
            if !place.settled {
                return refuse(reason::BANNING_LOCKED);
            }
            remove(db, own, target).await?;
            if place.role == AcademyRole::Apprentice {
                sqlx::query("UPDATE local_academy SET apprentice_banned=now() WHERE id=$1")
                    .bind(own as i32)
                    .execute(&mut *db)
                    .await?;
            }
            report.exits.push((target, Exit::Banned));
        },
        Command::ForceGraduate { name, level } => {
            let Some((target, place)) = pupil(db, own, &name).await? else { return refuse(reason::FAILED) };
            let level = level.unwrap_or_default().max(place.max_level);
            if graduation_level(place.role).is_none_or(|needed| level <= needed) {
                return refuse(reason::FORCE_LEVEL);
            }
            if place.role == AcademyRole::Apprentice {
                // Nobody has evaluated the guardian.
                report.reward = graduate(db, own, target, 0, rewards).await?;
            }
            remove(db, own, target).await?;
            report.exits.push((target, Exit::Graduated { forced: true }));
        },
        Command::Notice(notice) => {
            sqlx::query("UPDATE local_academy SET title=$2,body=$3,revision=revision+1 WHERE id=$1")
                .bind(own as i32)
                .bind(notice.title)
                .bind(notice.body)
                .execute(&mut *db)
                .await?;
        },
        Command::Edit(_) if recruiting.is_none() => return refuse(reason::NOT_LISTED),
        Command::Publish(wanted) | Command::Edit(wanted) => {
            let role = accept!(recruited(wanted.kind).ok_or(reason::FAILED));
            if let Some(reason) = full(db, own, role).await? {
                return refuse(reason);
            }
            if role == AcademyRole::Apprentice && recruiting_locked(db, own).await? {
                return refuse(reason::RECRUITING_LOCKED);
            }
            list(db, own, Some(wanted)).await?;
        },
        Command::Unpublish => {
            if recruiting.is_none() {
                return refuse(reason::NOT_LISTED);
            }
            list(db, own, None).await?;
        },
        Command::Disband => {
            if recruiting.is_some() {
                return refuse(reason::LISTED_DISBAND);
            }
            let remaining: i64 = sqlx::query_scalar(
                "SELECT ceil(extract(epoch FROM founded+make_interval(days=>$2)-now()))::bigint
                   FROM local_academy WHERE id=$1",
            )
            .bind(own as i32)
            .bind(FOUNDING_DAYS)
            .fetch_one(&mut *db)
            .await?;
            if remaining > 0 {
                return Ok(Err(Refusal { reason: DISBANDING_LOCKED, remaining: Some(remaining as u32) }));
            }
            sqlx::query("DELETE FROM local_academy WHERE id=$1").bind(own as i32).execute(&mut *db).await?;
            sqlx::query(
                "INSERT INTO local_academy_wait(character_id,may_found) VALUES($1,now()+make_interval(days=>$2))
                 ON CONFLICT(character_id) DO UPDATE SET may_found=excluded.may_found",
            )
            .bind(actor as i32)
            .bind(FOUNDING_DAYS)
            .execute(&mut *db)
            .await?;
            // The guide: "your honor grade and honor point will be reseted".
            sqlx::query("UPDATE local_academy_standing SET honor=0,evaluation=0 WHERE character_id=$1")
                .bind(actor as i32)
                .execute(&mut *db)
                .await?;
            sqlx::query("DELETE FROM local_academy_ranking WHERE character_id=$1")
                .bind(actor as i32)
                .execute(&mut *db)
                .await?;
            report.closed.push(own);
        },
        Command::Look | Command::Leave | Command::Graduate { .. } => {},
    }
    Ok(Ok(Some(own)))
}

// The same transaction holds the roster lock, grants Honor, records pending
// XP and removes the seat. A retry can never publish the award a second time.
// Without `xp`, a local test aid, the result is always `None`.
async fn graduate(
    db: &mut PgConnection,
    academy: u32,
    apprentice: u32,
    rating: u8,
    xp: bool,
) -> Result<Option<u32>, sqlx::Error> {
    let result: Option<(i32, Option<i16>)> = sqlx::query_as(
        "INSERT INTO local_academy_graduation(apprentice, guardian, entry_level, pending_xp)
         SELECT a.character_id,g.character_id,a.entry_level,$3
           FROM local_academy_member a JOIN local_academy_member g USING (academy_id)
          WHERE a.academy_id=$1 AND a.character_id=$2 AND a.role=2 AND g.role=0
         ON CONFLICT (apprentice) DO NOTHING RETURNING guardian,entry_level",
    )
    .bind(academy as i32)
    .bind(apprentice as i32)
    .bind(if xp { super::graduation::GRADUATION_XP as i32 } else { 0 })
    .fetch_optional(&mut *db)
    .await?;
    let Some((guardian, entry)) = result else { return Ok(None) };
    standing(db, guardian, 0, rating.into(), 1).await?;
    // No inferred Honor for seats predating recorded enrollment levels.
    if let Some(level) = entry.filter(|level| *level < 30) {
        let points = 40_i16 - level;
        let granted: Vec<(i32, i16)> = sqlx::query_as(
            "INSERT INTO local_academy_honor(apprentice,recipient,points)
             SELECT $1,character_id,CASE WHEN character_id=$2 THEN $3::smallint ELSE $3::smallint/10 END
             FROM local_academy_member WHERE academy_id=$4 AND role IN (0,1) RETURNING recipient,points",
        )
        .bind(apprentice as i32)
        .bind(guardian)
        .bind(points)
        .bind(academy as i32)
        .fetch_all(&mut *db)
        .await?;
        for (recipient, points) in granted {
            standing(db, recipient, points.into(), 0, 0).await?;
        }
    }
    Ok(xp.then_some(apprentice))
}

async fn standing(
    db: &mut PgConnection,
    character: i32,
    honor: i32,
    evaluation: i32,
    graduates: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO local_academy_standing AS s(character_id,honor,evaluation,graduates) VALUES($1,$2,$3,$4)
         ON CONFLICT(character_id) DO UPDATE SET honor=s.honor+excluded.honor,
           evaluation=s.evaluation+excluded.evaluation,graduates=s.graduates+excluded.graduates",
    )
    .bind(character)
    .bind(honor)
    .bind(evaluation)
    .bind(graduates)
    .execute(db)
    .await?;
    Ok(())
}

async fn list(db: &mut PgConnection, academy: u32, wanted: Option<Recruiting>) -> Result<(), sqlx::Error> {
    let (kind, text) = wanted.map_or((None, String::new()), |wanted| (Some(i16::from(wanted.kind)), wanted.text));
    sqlx::query("UPDATE local_academy SET recruit_kind=$2,recruit_text=$3,revision=revision+1 WHERE id=$1")
        .bind(academy as i32)
        .bind(kind)
        .bind(text)
        .execute(db)
        .await?;
    Ok(())
}

async fn join(
    db: &mut PgConnection,
    academy: u32,
    recruiting: Option<i16>,
    candidate: u32,
    level: u8,
    listed: Option<u8>,
) -> Result<Result<(), u16>, sqlx::Error> {
    // The row lock waits for a deletion in progress.
    let present: Option<i32> =
        sqlx::query_scalar("SELECT id FROM characters WHERE id=$1 AND deletion_end IS NULL FOR NO KEY UPDATE")
            .bind(candidate as i32)
            .fetch_optional(&mut *db)
            .await?;
    if present.is_none() {
        return Ok(Err(reason::FAILED));
    }
    let Some(role) = role_for(level) else { return Ok(Err(reason::FAILED)) };
    if place_of(db, candidate).await?.is_some() {
        return Ok(Err(reason::OTHER_ACADEMY));
    }
    if let Some(kind) = listed {
        if recruiting != Some(i16::from(kind)) {
            return Ok(Err(reason::NOT_LISTED));
        }
        if recruited(kind) != Some(role) {
            return Ok(Err(reason::OTHER_KIND));
        }
    }
    let waiting: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM local_academy_wait WHERE character_id=$1 AND may_join>now())",
    )
    .bind(candidate as i32)
    .fetch_one(&mut *db)
    .await?;
    if waiting {
        return Ok(Err(reason::JOINING_LOCKED));
    }
    if role == AcademyRole::Apprentice && recruiting_locked(db, academy).await? {
        return Ok(Err(reason::RECRUITING_LOCKED));
    }
    if let Some(reason) = full(db, academy, role).await? {
        return Ok(Err(reason));
    }
    seat(db, academy, candidate, role, Some(i16::from(level))).await?;
    grown(db, academy).await?;
    Ok(Ok(()))
}

async fn seat(db: &mut PgConnection, academy: u32, character: u32, role: AcademyRole, entry: Option<i16>) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO local_academy_member(character_id,academy_id,role,entry_level) VALUES($1,$2,$3,$4)")
        .bind(character as i32)
        .bind(academy as i32)
        .bind(role as i16)
        .bind(entry)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Debug)]
pub(super) enum Founded {
    Created(Report),
    Refused(Refusal),
    /// Nothing changed.
    RolledBack,
    /// The gold differs or the commit was not acknowledged.
    Reload,
}

pub(super) async fn found(pool: PgPool, account: i32, founder: u32, gold: u64) -> Founded {
    use crate::persistence::WriteOutcome;
    let attempt = async {
        let mut tx = pool.begin().await?;
        let outcome = try_found(&mut tx, account, founder, gold).await?;
        if !matches!(outcome, Founded::Created(_)) {
            tx.rollback().await?;
            return Ok(outcome);
        }
        // A connection loss at COMMIT cannot safely be treated as a rollback.
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), founder, "academy foundation") {
            WriteOutcome::Stored => outcome,
            WriteOutcome::Rejected => Founded::RolledBack,
            WriteOutcome::Uncertain => Founded::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Academy foundation rolled back");
        Founded::RolledBack
    })
}

/// Only `Created` may be committed.
pub(super) async fn try_found(
    db: &mut PgConnection,
    account: i32,
    founder: u32,
    gold: u64,
) -> Result<Founded, sqlx::Error> {
    let (mut report, mut touched) = prepare(db).await?;
    let (Some(left), Ok(expected)) = (gold.checked_sub(FOUNDING_FEE), i64::try_from(gold)) else {
        return Ok(Founded::Reload);
    };
    let paid = sqlx::query(
        "UPDATE characters SET gold=$1 WHERE id=$2 AND user_id=$3 AND gold=$4 AND deletion_end IS NULL",
    )
    .bind(left as i64)
    .bind(founder as i32)
    .bind(account)
    .bind(expected)
    .execute(&mut *db)
    .await?;
    if paid.rows_affected() != 1 {
        return Ok(Founded::Reload);
    }
    if let Some(place) = place_of(db, founder).await? {
        return Ok(Founded::Refused(Refusal::from(match place.role {
            AcademyRole::Guardian => reason::ALREADY_FOUNDED,
            _ => reason::OTHER_ACADEMY,
        })));
    }
    let remaining: Option<i64> = sqlx::query_scalar(
        "SELECT ceil(extract(epoch FROM may_found-now()))::bigint FROM local_academy_wait
          WHERE character_id=$1 AND may_found>now()",
    )
    .bind(founder as i32)
    .fetch_optional(&mut *db)
    .await?;
    if let Some(remaining) = remaining {
        return Ok(Founded::Refused(Refusal { reason: FOUNDING_LOCKED, remaining: Some(remaining as u32) }));
    }
    let academy: i32 = sqlx::query_scalar("INSERT INTO local_academy DEFAULT VALUES RETURNING id").fetch_one(&mut *db).await?;
    seat(db, academy as u32, founder, AcademyRole::Guardian, None).await?;
    touched.push(academy as u32);
    report.groups = load(db, &touched).await?;
    Ok(Founded::Created(report))
}

type AcademyRow = (i32, i32, DateTime<Utc>, String, String, Option<i16>, String);
type SeatRow = (i32, i32, String, i32, i16, i16, i16, DateTime<Utc>, Option<i16>, i32, i32);

async fn load(db: &mut PgConnection, ids: &[u32]) -> Result<Vec<Group>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i32> = ids.iter().map(|&id| id as i32).collect();
    let academies: Vec<AcademyRow> = sqlx::query_as(
        "SELECT id,revision,founded,title,body,recruit_kind,recruit_text FROM local_academy WHERE id=ANY($1) ORDER BY id",
    )
    .bind(&ids)
    .fetch_all(&mut *db)
    .await?;
    let seats: Vec<SeatRow> = sqlx::query_as(
        "SELECT m.academy_id,c.id,c.charname,c.character_type::int,m.role,c.level,c.max_level,m.joined,m.entry_level,
                coalesce(s.honor,0),coalesce(s.graduates,0)
           FROM local_academy_member m JOIN characters c ON c.id=m.character_id
           LEFT JOIN local_academy_standing s ON s.character_id=c.id
          WHERE m.academy_id=ANY($1) ORDER BY m.role=0 DESC,m.joined,c.id",
    )
    .bind(&ids)
    .fetch_all(&mut *db)
    .await?;
    Ok(academies
        .into_iter()
        .map(|(id, revision, founded, title, body, kind, text)| Group {
            id: id as u32,
            revision,
            founded,
            notice: AcademyNotice { title, body },
            recruiting: kind.map(|kind| Recruiting { kind: kind as u8, text }),
            seats: seats
                .iter()
                .filter(|seat| seat.0 == id)
                .map(|(_, character, name, model, kind, level, max_level, joined, entry, points, graduates)| Seat {
                    character: *character as u32,
                    name: name.clone(),
                    model: *model as u32,
                    role: role(*kind),
                    level: *level as u8,
                    max_level: *max_level as u8,
                    joined: *joined,
                    entry: entry.unwrap_or_default() as u8,
                    honor: *points as u32,
                    graduates: *graduates as u32,
                })
                .collect(),
        })
        .collect())
}
