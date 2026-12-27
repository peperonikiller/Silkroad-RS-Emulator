//! Read-only public world state. The schedule comes from the same timers as gameplay.
use super::*;
use crate::{
    ext::DbPool,
    game::{events::schedule, jobs::Dress},
    management::admin::catalogue::label,
    server_plugin::ServerId,
    tasks::TaskCreator,
};
use serde_json::{Value, json};
use std::sync::RwLock;

static REPORT: RwLock<Option<Value>> = RwLock::new(None);

pub(crate) fn snapshot() -> Option<Value> {
    REPORT.read().ok()?.clone()
}

pub(crate) fn record(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&Monster, &Position)>,
    players: Query<(&Player, Dress)>,
    config: Res<GameConfig>,
    server: Res<ServerId>,
    pool: Res<DbPool>,
    tasks: Res<TaskCreator>,
) {
    if !config.unique_spawns_enabled {
        return;
    }
    for death in deaths.read() {
        let Ok((monster, place)) = monsters.get(death.died.0) else {
            continue;
        };
        if place.copy_number() != 0 || !has_timer(monster.rarity.kind()) {
            continue;
        }
        let killer = death
            .killer
            .and_then(|k| players.get(k.0).ok())
            .map(|(p, dress)| dress.public_name(&p.character.name));
        let db = sqlx::PgPool::clone(&pool);
        let (shard, id, at) = (
            i32::from(server.0),
            death.died.1.ref_id as i32,
            chrono::Utc::now().timestamp_millis(),
        );
        tasks.spawn(async move {
            if let Err(e) = sqlx::query(
                "INSERT INTO world_unique_result(server_id,ref_id,killer,defeated_ms)
                VALUES($1,$2,$3,$4) ON CONFLICT(server_id,ref_id) DO UPDATE
                SET killer=excluded.killer, defeated_ms=excluded.defeated_ms
                WHERE world_unique_result.defeated_ms <= excluded.defeated_ms",
            )
            .bind(shard)
            .bind(id)
            .bind(killer)
            .bind(at)
            .execute(&db)
            .await
            {
                tracing::warn!(error=%e,"Cannot record world unique result");
            }
        });
    }
}

fn carnival(config: &GameConfig, now: chrono::NaiveDateTime) -> Value {
    let b = &config.events.balloon;
    if !config.systems.balloon_event || !b.planned() {
        return Value::Null;
    }
    let mut windows = Vec::new();
    let mut opening = b.schedule.current(now).or_else(|| b.schedule.next(now));
    for _ in 0..8 {
        let Some(window) = opening else { break };
        windows.push(json!({"start":window.start.to_string(),"end":window.end.to_string()}));
        opening = b.schedule.next(window.start);
    }
    if windows.is_empty() {
        return Value::Null;
    }
    let gifts: Vec<_> = b
        .rewards
        .iter()
        .map(|level| {
            level
                .0
                .iter()
                .map(|r| {
                    json!({
                        "gold":r.gold,"item":r.item,"amount":r.amount,"chance":r.chance
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect();
    json!({"active":b.schedule.current(now).is_some(),"windows":windows,"daily":b.daily_limit,
        "claims":b.hourly_claims,"gap":b.level_gap,"rubber":b.rubber_chance,
        "season":b.season,"points":b.points,"chances":b.chances,"gifts":gifts})
}

fn next_in(alive: bool, delay: Option<Duration>) -> Option<u64> {
    if alive {
        None
    } else {
        delay.map(|time| time.as_millis() as u64)
    }
}

pub(crate) fn publish(
    time: Res<Time>,
    mut last: Local<Option<Duration>>,
    timers: Res<UniqueTimers>,
    config: Res<GameConfig>,
    monsters: Query<(&GameEntity, &Monster, &Position, &Health), Without<Dead>>,
) {
    if last.is_some_and(|t| time.elapsed().saturating_sub(t) < Duration::from_secs(3)) {
        return;
    }
    *last = Some(time.elapsed());
    let mut bosses = BTreeMap::new();
    if config.unique_spawns_enabled {
        for spawn in &timers.0 {
            bosses.insert(spawn.reference, (0usize, Some(spawn.timer.remaining())));
        }
        // Include event-driven public uniques while present. Their next spawn has no fixed timer.
        for (id, mob, place, hp) in &monsters {
            if has_timer(mob.rarity.kind()) && place.copy_number() == 0 && !hp.is_dead() {
                bosses.entry(id.ref_id).or_insert((0, None)).0 += 1;
            }
        }
    }
    let rows: Vec<_> = bosses
        .into_iter()
        .filter_map(|(id, (count, delay))| {
            let entry = WorldData::characters().find_id(id)?;
            if !entry.common.service {
                return None;
            }
            Some(
                json!({"id":id,"name":label(entry.code()),"level":entry.level,"alive":count,
            "remaining":next_in(count>0,delay)}),
            )
        })
        .collect();
    let now = schedule::now();
    let data = json!({"sampled":chrono::Utc::now().timestamp_millis(),"clock":now.to_string(),
        "uniques":rows,"carnival":carnival(&config,now)});
    if let Ok(mut current) = REPORT.write() {
        *current = Some(data)
    }
}

#[test]
fn living_boss_never_exposes_a_poll_as_a_spawn() {
    assert_eq!(next_in(true, Some(Duration::from_secs(15))), None);
    assert_eq!(next_in(false, Some(Duration::from_secs(31))), Some(31000));
    assert_eq!(next_in(false, None), None);
}
#[test]
fn event_uses_live_switch_and_settings() {
    let mut config = GameConfig::default();
    let now = schedule::now();
    config.systems.balloon_event = true;
    config.events.balloon.daily_limit = 7;
    let data = carnival(&config, now);
    assert_eq!(data["daily"], 7);
    assert_eq!(data["active"], true);
    assert_eq!(data["windows"].as_array().unwrap().len(), 8);
    config.systems.balloon_event = false;
    assert!(carnival(&config, now).is_null());
}
