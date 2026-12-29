//! Owner-only portal character sheet. Apply one paid rank per transaction.
#[cfg(test)]
pub(crate) mod test;
use super::{Admin, Failure};
use crate::{
    comp::{mastery::MasteryKnowledge, skill::SkillBook},
    game::{boosters::Boost, macro_settings::hunt::drive},
    world::WorldData,
};
use axum::{extract::State, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use silkroad_data::skilldata::SkillParam;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    owner: i32,
    character: i32,
    op: String,
    target: Option<u32>,
    version: Option<String>,
    revision: Option<i64>,
    command: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct Sheet {
    version: String,
    charname: String,
    level: i16,
    sp: i32,
    strength: i16,
    intelligence: i16,
    stat_points: i16,
    european: bool,
    job: i16,
    job_level: i16,
}

const STALE: Failure = Failure::Conflict("Character changed. Refresh before spending points.");
const BUSY: Failure = Failure::Conflict("Log out of the game and finish any active hunt or stall first.");

pub(super) async fn endpoint(State(admin): State<Admin>, Json(r): Json<Request>) -> Result<Json<Value>, Failure> {
    let id = r.character;
    if admin.shutdown.requested() {
        return Err(Failure::Unavailable);
    }
    let write = r.op != "view";
    let launch = r.op == "launch";
    // Holding admission across read, charge and commit prevents racing a world load.
    let _guard = if write && !launch {
        Some(admin.queue.hold_offline(r.owner).ok_or(BUSY)?)
    } else {
        None
    };
    if write && !admin.tasks.idle() {
        return Err(Failure::Conflict("Character save in progress. Try again shortly."));
    }
    let mut tx = admin.pool.begin().await?;
    let c = sqlx::query_as::<_, Sheet>(
        "SELECT c.xmin::text AS version,c.charname,c.level,c.sp,c.strength,c.intelligence,c.stat_points,
        c.race='european' AS european,coalesce(s.job,0)::smallint AS job,coalesce(j.level,1)::smallint AS job_level
        FROM characters c LEFT JOIN user_servers s ON s.user_id=c.user_id AND s.server_id=c.server_id
        LEFT JOIN character_jobs j ON j.character_id=c.id AND j.server_id=c.server_id
        WHERE c.id=$1 AND c.user_id=$2 AND c.server_id=$3 AND c.deletion_end IS NULL FOR UPDATE OF c",
    )
    .bind(id)
    .bind(r.owner)
    .bind(admin.server)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(STALE)?;
    if write && r.version.as_ref() != Some(&c.version) {
        return Err(STALE);
    }
    let plus = sqlx::query_scalar::<_, i32>(
        "SELECT item_ref_id FROM character_boosters WHERE character_id=$1 AND kind IN (4,6)
        AND expires_at_ms>extract(epoch from now())*1000",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .any(|v| Boost::plus_ticket(v as u32));
    if launch {
        if !plus {
            return Err(Failure::Bad("Active Premium Gold Time PLUS required."));
        }
        let (rev, command) = (r.revision.ok_or(STALE)?, r.command.ok_or(STALE)?);
        let ready = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM character_hunt WHERE character_id=$1 AND revision=$2 AND command=$3
            AND settings->>'destination' IN ('world','dungeon'))",
        )
        .bind(id)
        .bind(rev)
        .bind(command)
        .fetch_one(&mut *tx)
        .await?;
        if !ready {
            return Err(Failure::Conflict(
                "Save a training destination and refresh before starting.",
            ));
        }
        let token = admin.queue.begin_hunt(r.owner).ok_or(BUSY)?;
        if !admin.tasks.idle() {
            return Err(STALE);
        }
        tx.commit().await?;
        let user = silkroad_agent_persistence::UserPersistence::new(admin.pool.clone())
            .server_user(r.owner as u32, admin.server as u16)
            .await
            .map_err(|_| Failure::Unavailable)?
            .ok_or(STALE)?;
        let key = crate::login::portal::join(user, token, id, c.charname)
            .await
            .map_err(Failure::Conflict)?;
        let launched=sqlx::query("UPDATE character_hunt h SET offline=true,run_session=$1,command=command+1,
            settings=settings-'webDungeon'-'webStall' FROM characters c WHERE c.id=h.character_id AND c.id=$2 AND c.user_id=$3
            AND c.server_id=$4 AND c.deletion_end IS NULL AND h.command=$5 AND h.revision=$6")
            .bind(key).bind(id).bind(r.owner).bind(admin.server).bind(command).bind(rev).execute(&admin.pool).await?;
        if launched.rows_affected() != 1 {
            return Err(STALE);
        }
        return Ok(Json(json!({"id":id,"requested":true})));
    }
    let target = r.target.unwrap_or_default();
    if matches!(r.op.as_str(), "str" | "int") {
        if target == 0 || target > c.stat_points.max(0) as u32 {
            return Err(STALE);
        }
        sqlx::query("UPDATE characters SET strength=strength+$2,intelligence=intelligence+$3,stat_points=stat_points-$4 WHERE id=$1")
            .bind(id).bind(if r.op=="str"{target as i16}else{0i16}).bind(if r.op=="int"{target as i16}else{0i16}).bind(target as i16).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(Json(json!({"id":id})));
    }
    let levels = |rows: Vec<(i32, i16)>| rows.into_iter().map(|(id, l)| (id as u32, l as u8)).collect::<Vec<_>>();
    let knowledge = MasteryKnowledge::new(&levels(
        sqlx::query_as("SELECT mastery_id,level FROM character_masteries WHERE character_id=$1")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?,
    ));
    let book = SkillBook::new(&levels(
        sqlx::query_as("SELECT skill_group_id,level FROM character_skills WHERE character_id=$1")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?,
    ));
    let cap = admin.mastery_caps[c.european as usize] * c.level as u16;
    let mut masteries = Vec::new();
    let mut charge = None;
    let ids: &[u32] = if c.european {
        &[513, 514, 515, 516, 517, 518]
    } else {
        &[257, 258, 259, 276, 277]
    };
    let affordable = |cost: u32| cost <= c.sp.max(0) as u32;
    for &m in ids {
        if WorldData::masteries().find_id(m).is_none() {
            continue;
        }
        let lv = knowledge.level_of(m).unwrap_or(0);
        let cost = WorldData::levels()
            .get_mastery_sp_for_level(lv)
            .or((lv == 0).then_some(0));
        let can = knowledge.total() < cap && i16::from(lv) < c.level && cost.is_some_and(affordable);
        masteries.push(json!({"id":m,"level":lv,"cost":cost,"can":can}));
        if r.op == "mastery" && target == m && can {
            charge = cost;
            sqlx::query(
                "INSERT INTO character_masteries(character_id,mastery_id,level) VALUES($1,$2,$3)
                ON CONFLICT(character_id,mastery_id) DO UPDATE SET level=excluded.level",
            )
            .bind(id)
            .bind(m as i32)
            .bind(i16::from(lv) + 1)
            .execute(&mut *tx)
            .await?;
        }
    }
    let jobs = admin.jobs && matches!(c.job, 1 | 2);
    if jobs {
        masteries.push(json!({"id":1000,"level":c.job_level,"can":false}))
    }
    let mut tree = BTreeMap::new();
    let mut learned = drive::learned(&book);

    for skill in WorldData::skills().iter() {
        let Some(m) = skill.mastery.map(|m| u32::from(m.get())) else {
            continue;
        };
        if !(ids.contains(&m) || m == 1000 && jobs)
            || !(skill.race == 3 || skill.race == u8::from(c.european))
            || crate::game::revival::is_followup(&skill.id)
            || crate::agent::chain::is_follow_up(skill.ref_id)
        {
            continue;
        }
        let rank = book.knows_rank(skill.group, skill.level);
        if !rank && !book.next_rank(skill.group, skill.level) {
            continue;
        }
        let (need, met) = if m == 1000 {
            let need = skill
                .params
                .iter()
                .find_map(|p| match p {
                    SkillParam::Extension { tag, values } if tag == "jobs" => values.first().copied(),
                    _ => None,
                })
                .unwrap_or(0);
            (need, need > 0 && c.job_level as u32 >= need)
        } else {
            let need = skill.mastery_level.map_or(0, |v| v.get());
            (u32::from(need), knowledge.level_of(m).is_some_and(|v| v >= need))
        };
        let prereq = book.has_required_skills_for(skill);
        let can = !rank && met && prereq && affordable(skill.sp);
        if r.op == "skill" && target == skill.ref_id && can {
            charge = Some(skill.sp);
            crate::game::macro_settings::hunt::ranks::upgrade(&mut tx, id, skill.group, skill.level).await?;
            sqlx::query(
                "INSERT INTO character_skills(character_id,skill_group_id,level) VALUES($1,$2,$3)
                ON CONFLICT(character_id,skill_group_id) DO UPDATE SET level=excluded.level",
            )
            .bind(id)
            .bind(skill.group as i32)
            .bind(i16::from(skill.level))
            .execute(&mut *tx)
            .await?;
        }
        if !write && (!rank || !book.knows_rank(skill.group, skill.level.saturating_add(1))) {
            let entry = tree.entry(skill.group).or_insert_with(
                || json!({"mastery":m,"name":super::catalogue::label(&skill.id),"type":drive::category(skill)}),
            );
            if rank {
                entry["id"] = json!(skill.ref_id);
                entry["level"] = json!(skill.level)
            } else {
                entry["next"] = json!(skill.ref_id);
                entry["cost"] = json!(skill.sp);
                entry["can"] = json!(can);
                entry["need"] = json!(need);
                entry["prereq"] = json!(prereq)
            }
        }
    }
    if write {
        let sp = charge.ok_or(Failure::Bad("Check your SP, mastery limit and required skills."))?;
        sqlx::query("UPDATE characters SET sp=sp-$2 WHERE id=$1")
            .bind(id)
            .bind(sp as i32)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Json(json!({"id":id})));
    }
    tx.commit().await?;
    learned.sort_unstable();
    Ok(Json(
        json!({"id":id,"version":c.version,"busy":admin.queue.account_busy(r.owner),"plus":plus,"sp":c.sp,"str":c.strength,"int":c.intelligence,
        "points":c.stat_points,"masteries":masteries,"cap":cap,"total":knowledge.total(),"tree":tree.into_values().collect::<Vec<_>>(),"learned":learned}),
    ))
}
