//! What a guild buys at the manager and at the battle aide: people, better
//! structures and repairs. The structures stand only in a war, so between two
//! wars all of this is rows in the database.
use super::campaign::fought;
use super::store::{Purse, Settled};
use super::structures::{places, Place};
use crate::chat::guild_extras::{lock_guilds, record_spending};
use chrono::{Duration as Span, NaiveDateTime, SubsecRound};
use silkroad_protocol::fortress::{codes, FortressNews, StructureRow};
use silkroad_protocol::guild_war::role::{BATTLE, COMMANDER};
use silkroad_protocol::spawn::STRUCTURE_DESTROYED;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// Who manages structures and guards: 00B0E4D3, 00B0E4ED and column 126 of the scrolls.
pub(super) const BUILDERS: u8 = COMMANDER | BATTLE;
/// The battle aide in the mask of the employed people. Smith and trainer (2 and
/// 4) only produce goods, which is not built.
pub(super) const AIDE: u8 = 1;
/// Purposes in the history of guild points.
const SPENT_ON_STRUCTURE: u8 = 1;
const SPENT_ON_EMPLOYMENT: u8 = 2;

/// One level of a structure: columns 1, 59, 33 and 94 to 96 of the character
/// data and the next ones from siegestructupgradedata.txt. The client has no
/// character data for level 5.
pub(super) struct Form {
    pub(super) health: u32,
    /// The least level of the character who upgrades to it.
    level: u8,
    /// What it costs to upgrade from it.
    gold: u64,
    points: i32,
    /// From reaching it until it can be upgraded.
    wait: Span,
    /// A guard tower becomes one of four towers.
    next: Vec<u32>,
}

pub(super) fn form(ref_id: u32) -> Option<&'static Form> {
    static FORMS: OnceLock<HashMap<u32, Form>> = OnceLock::new();
    FORMS
        .get_or_init(|| {
            include_str!("../../../data/fortress-upgrades-1696.tsv").lines().map(|line| read(line).unwrap()).collect()
        })
        .get(&ref_id)
}

fn read(line: &str) -> Option<(u32, Form)> {
    let columns: Vec<_> = line.split('\t').collect();
    let &[id, health, level, gold, points, wait, next] = &columns[..] else { return None };
    let next = if next == "-" { Vec::new() } else { next.split(',').map(str::parse).collect::<Result<_, _>>().ok()? };
    let form = Form {
        health: health.parse().ok()?,
        level: level.parse().ok()?,
        gold: gold.parse().ok()?,
        points: points.parse().ok()?,
        wait: Span::minutes(wait.parse().ok()?),
        next,
    };
    Some((id.parse().ok()?, form))
}

/// What the database knows about one structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stored {
    pub(super) ref_id: u32,
    /// Health that it lost in the last war.
    pub(super) missing: u32,
    /// When it can be upgraded again.
    pub(super) ready_at: Option<NaiveDateTime>,
}

/// By fortress and structure. A structure that is missing here is whole and has
/// its first form.
pub(super) type Works = BTreeMap<(u32, u32), Stored>;

pub(super) fn stored(works: &Works, place: &Place) -> Stored {
    let first = Stored { ref_id: place.ref_id, missing: 0, ready_at: None };
    works.get(&(place.fortress, place.id)).copied().unwrap_or(first)
}

fn permanent(fortress: u32) -> impl Iterator<Item = &'static Place> {
    places(fortress).filter(|place| !place.kind.is_put_up())
}

/// The structures as the window of the aide shows them.
pub(super) fn rows(works: &Works, fortress: u32) -> FortressNews {
    let row = |place: &Place| {
        let Stored { ref_id, missing, .. } = stored(works, place);
        let health = form(ref_id).map_or(0, |form| form.health).saturating_sub(missing);
        let state = if health == 0 { STRUCTURE_DESTROYED } else { 0 };
        StructureRow { structure: place.id, ref_id, health, state, guild: None }
    };
    let mut structures: Vec<_> = permanent(fortress).map(row).collect();
    structures.sort_by_key(|row| row.structure);
    FortressNews::Structures { fortress, structures }
}

/// Minutes until each structure can be upgraded, rounded up.
pub(super) fn times(works: &Works, fortress: u32, now: NaiveDateTime) -> Vec<(u32, u32)> {
    let left = |place: &Place| {
        let seconds = stored(works, place).ready_at.map_or(0, |at| (at - now).num_seconds().max(0));
        (place.id, u32::try_from((seconds + 59) / 60).unwrap_or(u32::MAX))
    };
    let mut times: Vec<_> = permanent(fortress).map(left).collect();
    times.sort_unstable();
    times
}

/// 00B0D7A0: one gold for each point, and something fallen counts as one point.
pub(super) fn repair_price(health: u32, missing: u32) -> u64 {
    missing.min(health.saturating_sub(1)).into()
}

/// The upgrade that a character of this level can order now, and the refusal.
pub(super) fn upgrade(
    stored: Stored,
    branch: u8,
    level: u8,
    now: NaiveDateTime,
) -> Result<(&'static Form, Stored), u16> {
    let form = form(stored.ref_id).ok_or(codes::WRONG_STATE)?;
    // Only a guard tower has a choice.
    let branch = if form.next.len() > 1 { branch.into() } else { 0 };
    let ref_id = *form.next.get(branch).ok_or(codes::WRONG_STATE)?;
    let next = self::form(ref_id).ok_or(codes::WRONG_STATE)?;
    if stored.missing > 0 {
        return Err(codes::WRONG_STATE);
    }
    if level < next.level {
        return Err(codes::UPGRADE_LEVEL);
    }
    if stored.ready_at.is_some_and(|at| now < at) {
        return Err(codes::UPGRADE_TOO_EARLY);
    }
    // Whole seconds, so that the database returns the same.
    let ready_at = (next.wait > Span::zero()).then(|| (now + next.wait).trunc_subsecs(0));
    Ok((form, Stored { ref_id, missing: 0, ready_at }))
}

pub(super) struct Price {
    pub(super) gold: u64,
    pub(super) points: i32,
    pub(super) purpose: u8,
    pub(super) no_gold: u16,
}

/// Takes the gold from the character and the points from the guild. `None` if
/// both are paid. The caller rolls back otherwise.
pub(super) async fn pay(
    db: &mut PgConnection,
    guild: i32,
    character: i32,
    purse: Purse,
    price: Price,
) -> Result<Option<Settled>, sqlx::Error> {
    let (Ok(before), Ok(cost)) = (i64::try_from(purse.gold), i64::try_from(price.gold)) else {
        return Ok(Some(Settled::Refused(codes::WRONG_STATE)));
    };
    if before < cost {
        return Ok(Some(Settled::Refused(price.no_gold)));
    }
    if price.points > 0 {
        let paid = sqlx::query("UPDATE local_guild SET points = points - $2 WHERE id = $1 AND points >= $2")
            .bind(guild)
            .bind(price.points)
            .execute(&mut *db)
            .await?;
        if paid.rows_affected() != 1 {
            return Ok(Some(Settled::Refused(codes::GUILD_POINTS)));
        }
        record_spending(db, guild, character, price.points, price.purpose).await?;
    }
    if cost > 0 {
        let paid = sqlx::query(
            "UPDATE characters SET gold = $1 WHERE id = $2 AND user_id = $3 AND gold = $4 AND deletion_end IS NULL",
        )
        .bind(before - cost)
        .bind(character)
        .bind(purse.account)
        .bind(before)
        .execute(db)
        .await?;
        if paid.rows_affected() != 1 {
            return Ok(Some(Settled::Unknown));
        }
    }
    Ok(None)
}

/// Instead of roles: everybody in the guild. No role has this bit.
pub(super) const ANYBODY: u8 = 64;

/// The guild of this character, if it owns the fortress and the character has one
/// of these roles in it. Locks the fortress. The guilds are locked.
pub(super) async fn seat(
    db: &mut PgConnection,
    server: i32,
    fortress: i16,
    character: i32,
    roles: u8,
) -> Result<Option<(i32, u8)>, sqlx::Error> {
    let seat: Option<(i32, i16)> = sqlx::query_as(
        "SELECT f.guild_id, f.employed FROM local_fortress f
         JOIN local_guild_member m ON m.guild_id = f.guild_id AND m.character_id = $3
         JOIN characters c ON c.id = m.character_id AND c.deletion_end IS NULL
         WHERE f.server_id = $1 AND f.fortress_id = $2
         AND (((CASE WHEN m.grade = 3 THEN 1 ELSE m.role END)::integer | 64) & $4) <> 0
         FOR NO KEY UPDATE OF f",
    )
    .bind(server)
    .bind(fortress)
    .bind(character)
    .bind(i32::from(roles))
    .fetch_optional(db)
    .await?;
    Ok(seat.map(|(guild, employed)| (guild, employed as u8)))
}

pub(super) async fn employ(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    npc: u8,
    (gold, points): (u64, u32),
    purse: Purse,
) -> Result<Settled, sqlx::Error> {
    let (server, place) = (i32::from(server), fortress as i16);
    lock_guilds(db).await?;
    let Some((guild, employed)) = seat(db, server, place, character, COMMANDER).await? else {
        return Ok(Settled::Refused(codes::NOT_MASTER));
    };
    if fought(db, server, place).await? {
        return Ok(Settled::Refused(codes::NOT_DURING_WAR));
    }
    if employed & npc != 0 {
        return Ok(Settled::Refused(codes::ALREADY_EMPLOYED));
    }
    let Ok(points) = i32::try_from(points) else { return Ok(Settled::Refused(codes::GUILD_POINTS)) };
    let price = Price { gold, points, purpose: SPENT_ON_EMPLOYMENT, no_gold: codes::GOLD };
    if let Some(refusal) = pay(db, guild, character, purse, price).await? {
        return Ok(refusal);
    }
    let mask = employed | npc;
    sqlx::query("UPDATE local_fortress SET employed = $3 WHERE server_id = $1 AND fortress_id = $2")
        .bind(server)
        .bind(place)
        .bind(i16::from(mask))
        .execute(db)
        .await?;
    Ok(Settled::Employed { guild: guild as u32, mask, paid: gold })
}

/// What the aide shall do with a structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Care {
    Upgrade { branch: u8, level: u8, now: NaiveDateTime },
    Repair,
}

/// `seen` is what the character saw. Somebody else may have been faster, and
/// then nobody pays for something that they did not order.
#[allow(clippy::too_many_arguments)]
pub(super) async fn care(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    character: i32,
    structure: u32,
    seen: Stored,
    care: Care,
    purse: Purse,
) -> Result<Settled, sqlx::Error> {
    let refused = |code| Ok(Settled::Refused(code));
    let Some(place) = permanent(fortress).find(|place| place.id == structure) else {
        return refused(codes::WRONG_STATE);
    };
    let (server, fortress) = (i32::from(server), fortress as i16);
    lock_guilds(db).await?;
    let Some((guild, employed)) = seat(db, server, fortress, character, BUILDERS).await? else {
        return refused(codes::NO_PERMISSION);
    };
    if fought(db, server, fortress).await? {
        return refused(codes::NOT_DURING_WAR);
    }
    let works = load(db, server, Some(place)).await?;
    let now = stored(&works, place);
    if employed & AIDE == 0 || now != seen {
        return refused(codes::WRONG_STATE);
    }
    let (next, price) = match care {
        Care::Upgrade { branch, level, now: time } => match upgrade(now, branch, level, time) {
            Ok((form, next)) => {
                let (gold, points) = (form.gold, form.points);
                (next, Price { gold, points, purpose: SPENT_ON_STRUCTURE, no_gold: codes::UPGRADE_COST })
            },
            Err(error) => return refused(error),
        },
        Care::Repair => {
            let Some(form) = form(now.ref_id).filter(|_| now.missing > 0) else { return refused(codes::WRONG_STATE) };
            let gold = repair_price(form.health, now.missing);
            let price = Price { gold, points: 0, purpose: SPENT_ON_STRUCTURE, no_gold: codes::REPAIR_GOLD };
            (Stored { missing: 0, ..now }, price)
        },
    };
    let paid = price.gold;
    if let Some(refusal) = pay(db, guild, character, purse, price).await? {
        return Ok(refusal);
    }
    sqlx::query(
        "INSERT INTO local_fortress_structure (server_id, fortress_id, structure_id, ref_id, missing, ready_at)
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (server_id, fortress_id, structure_id) DO UPDATE
         SET ref_id = EXCLUDED.ref_id, missing = EXCLUDED.missing, ready_at = EXCLUDED.ready_at",
    )
    .bind(server)
    .bind(fortress)
    .bind(structure as i16)
    .bind(next.ref_id as i32)
    .bind(next.missing as i32)
    .bind(next.ready_at)
    .execute(db)
    .await?;
    let branch = if let Care::Upgrade { branch, .. } = care { Some(branch) } else { None };
    Ok(Settled::Improved { guild: guild as u32, structure, now: next, branch, paid })
}

type WorkRow = (i16, i16, i32, i32, Option<NaiveDateTime>);

pub(super) async fn load(db: &mut PgConnection, server: i32, only: Option<&Place>) -> Result<Works, sqlx::Error> {
    let rows: Vec<WorkRow> = sqlx::query_as(
        "SELECT fortress_id, structure_id, ref_id, missing, ready_at FROM local_fortress_structure
         WHERE server_id = $1 AND ($2::smallint IS NULL OR (fortress_id, structure_id) = ($2, $3))",
    )
    .bind(server)
    .bind(only.map(|place| place.fortress as i16))
    .bind(only.map(|place| place.id as i16))
    .fetch_all(db)
    .await?;
    let read = |(fortress, structure, ref_id, missing, ready_at): WorkRow| {
        ((fortress as u32, structure as u32), Stored { ref_id: ref_id as u32, missing: missing as u32, ready_at })
    };
    Ok(rows.into_iter().map(read).collect())
}

/// How a structure was left at the end of a war.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Remains {
    pub(super) structure: u32,
    pub(super) ref_id: u32,
    pub(super) missing: u32,
}

/// The owner repairs it before the next war or fights with what is left. Runs in
/// the transaction that ends the war. Nobody cares for a fortress without an owner.
pub(super) async fn keep(
    db: &mut PgConnection,
    server: u16,
    fortress: u32,
    remains: &[Remains],
) -> Result<(), sqlx::Error> {
    for left in remains {
        sqlx::query(
            "INSERT INTO local_fortress_structure (server_id, fortress_id, structure_id, ref_id, missing)
             SELECT $1, $2, $3, $4, $5 FROM local_fortress
             WHERE server_id = $1 AND fortress_id = $2 AND guild_id IS NOT NULL
             ON CONFLICT (server_id, fortress_id, structure_id) DO UPDATE SET missing = EXCLUDED.missing",
        )
        .bind(i32::from(server))
        .bind(fortress as i16)
        .bind(left.structure as i16)
        .bind(left.ref_id as i32)
        .bind(left.missing as i32)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Somebody took the fortress. Its structures start anew and the guards go.
pub(super) async fn raze(db: &mut PgConnection, server: i32, fortress: i16) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM local_fortress_structure WHERE server_id = $1 AND fortress_id = $2")
        .bind(server)
        .bind(fortress)
        .execute(&mut *db)
        .await?;
    super::guards::dismiss_all(db, server, fortress).await
}

#[cfg(test)]
mod tests {
    use super::super::structures::Kind;
    use super::*;

    const TOWER: u32 = 19536;

    fn at(day: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(12, 0, 0).unwrap()
    }

    fn whole(ref_id: u32) -> Stored {
        Stored { ref_id, missing: 0, ready_at: None }
    }

    #[test]
    fn the_wait_ends_on_a_whole_second_like_in_the_database() {
        let (_, next) = upgrade(whole(TOWER), 0, 140, at(1) + Span::nanoseconds(123_456_789)).unwrap();
        assert_eq!(next.ready_at.map(|ready| ready.trunc_subsecs(0)), next.ready_at);
        assert!(next.ready_at.is_some());
    }

    #[test]
    fn every_structure_has_four_levels() {
        for fortress in [1, 3, 4, 6] {
            for place in permanent(fortress) {
                let mut now = whole(place.ref_id);
                let mut costs = Vec::new();
                let mut health = 0;
                while let Ok((form, next)) = upgrade(Stored { ready_at: None, ..now }, 0, 140, at(1)) {
                    costs.push((form.gold, form.points));
                    assert!(form.health > health);
                    (health, now) = (form.health, next);
                }
                assert_eq!(costs, [(10_000, 1_000), (20_000, 2_000), (30_000, 3_000)], "{}", place.id);
            }
        }
    }

    #[test]
    fn an_upgrade_needs_a_choice_a_level_time_and_a_whole_structure() {
        let choose = |branch| upgrade(whole(TOWER), branch, 40, at(1)).map(|(_, next)| next.ref_id);
        assert_eq!([0, 1, 2, 3].map(choose), [19537, 19541, 19545, 19549].map(Ok));
        assert_eq!(choose(4), Err(codes::WRONG_STATE));
        assert_eq!(upgrade(whole(TOWER), 0, 39, at(1)).err(), Some(codes::UPGRADE_LEVEL));
        let hurt = Stored { missing: 1, ..whole(TOWER) };
        assert_eq!(upgrade(hurt, 0, 140, at(1)).err(), Some(codes::WRONG_STATE));

        let (_, second) = upgrade(whole(TOWER), 2, 60, at(1)).unwrap();
        assert_eq!(second.ready_at, Some(at(8)), "10,080 minutes");
        assert_eq!(upgrade(second, 0, 60, at(7)).err(), Some(codes::UPGRADE_TOO_EARLY));
        // The branch means nothing any more, whatever the client sends.
        let (_, third) = upgrade(second, 255, 60, at(8)).unwrap();
        assert_eq!((third.ref_id, third.ready_at), (19546, None));
        assert_eq!(upgrade(third, 0, 89, at(8)).err(), Some(codes::UPGRADE_LEVEL));
        let (_, fourth) = upgrade(third, 0, 90, at(8)).unwrap();
        assert_eq!(upgrade(fourth, 0, 140, at(30)).err(), Some(codes::WRONG_STATE), "the client has no fifth");
    }

    #[test]
    fn a_repair_costs_one_gold_for_each_point() {
        assert_eq!(repair_price(464_000, 1_000), 1_000);
        assert_eq!(repair_price(464_000, 464_000), 463_999, "fallen");
    }

    #[test]
    fn the_window_shows_what_is_stored() {
        let hurt = Stored { ref_id: 19541, missing: 40_000, ready_at: Some(at(2)) };
        let fallen = Stored { missing: 464_000, ..whole(22507) };
        let works = Works::from([((6, 138), hurt), ((6, 140), fallen)]);
        let FortressNews::Structures { fortress: 6, structures } = rows(&works, 6) else { panic!() };
        let seen: Vec<_> = structures.iter().map(|row| (row.structure, row.ref_id, row.health, row.state)).collect();
        let gate = |id, health, state| (id, 22507, health, state);
        assert_eq!(seen[..2], [(137, 22554, 464_000, 0), (138, 19541, 600_000, 0)]);
        assert_eq!(seen[3..], [gate(140, 0, STRUCTURE_DESTROYED), gate(141, 464_000, 0)]);
        assert_eq!(times(&works, 6, at(1) + Span::seconds(1)), [(137, 0), (138, 1_440), (139, 0), (140, 0), (141, 0)]);
        assert_eq!(times(&works, 6, at(3))[1], (138, 0));
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_files_know_every_level() {
        use crate::world::WorldData;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        for line in include_str!("../../../data/fortress-upgrades-1696.tsv").lines() {
            let (id, form) = read(line).unwrap();
            let shipped = WorldData::characters().find_id(id).unwrap();
            assert_eq!(shipped.hp, form.health, "{id}");
        }
        assert!(permanent(6).any(|place| place.kind == Kind::Tower && place.ref_id == TOWER));
    }
}
