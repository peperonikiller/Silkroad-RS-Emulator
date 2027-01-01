//! Read-only public world state. The schedule comes from the same timers as gameplay.
use super::*;
pub(crate) mod radar;
use crate::{
    ext::DbPool,
    game::events::seasonal::Carnival,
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
    mut deaths: MessageReader<UniqueKilledEvent>,
    config: Res<GameConfig>,
    server: Res<ServerId>,
    pool: Res<DbPool>,
    tasks: Res<TaskCreator>,
) {
    if !config.unique_spawns_enabled {
        return;
    }
    for death in deaths.read() {
        if death.copy != 0 {
            continue;
        }
        let killer = (death.player != NOBODY).then(|| death.player.clone());
        let db = sqlx::PgPool::clone(&pool);
        let (shard, id, at) = (
            i32::from(server.0),
            death.unique.ref_id as i32,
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

fn carnival(config: &GameConfig, clock: chrono::DateTime<chrono::Local>, managed: Option<Carnival>) -> Value {
    let now = clock.naive_local();
    let b = &config.events.balloon;
    if !config.systems.balloon_event || !b.planned() {
        return Value::Null;
    }
    let mut windows = Vec::new();
    let active = if let Some(event) = managed {
        let Some((window, active)) = event.window(clock.timestamp_millis()) else { return Value::Null };
        windows.push(json!({"start":window.start.to_string(),"end":window.end.to_string()}));
        active
    } else {
        let current = b.schedule.current(now);
        let mut opening = current.or_else(|| b.schedule.next(now));
        for _ in 0..8 {
            let Some(window) = opening else { break };
            windows.push(json!({"start":window.start.to_string(),"end":window.end.to_string()}));
            opening = b.schedule.next(window.start);
        }
        current.is_some()
    };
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
    json!({"active":active,"windows":windows,"daily":b.daily_limit,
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
    matching: Option<Res<crate::game::party::Parties>>,
    time: Res<Time>,
    mut last: Local<Option<Duration>>,
    seasons: Option<Res<crate::game::events::seasonal::Seasonal>>,
    players: Query<(&Player, &Position)>,
    timers: Res<UniqueTimers>,
    config: Res<GameConfig>,
    monsters: Query<(&GameEntity, &Monster, &Position, &Health), Without<Dead>>,
) {
    if last.is_some_and(|t| time.elapsed().saturating_sub(t) < Duration::from_secs(3)) {
        return;
    }
    *last = Some(time.elapsed());
    if radar::requested() {
        let mut scan = radar::Scan::default();
        for (player, place) in &players {
            if player.character.state == SpawningState::Finished {
                scan.add(place, radar::Target::Player(player.character.name.to_string()));
            }
        }
        for (entity, mob, place, hp) in &monsters {
            if !hp.is_dead() {
                scan.add(place, radar::Target::Monster(entity.ref_id, has_timer(mob.rarity.kind())));
            }
        }
        scan.publish();
    }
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
    let clock = chrono::Local::now();
    let event = carnival(&config, clock, seasons.as_ref().and_then(|s| s.carnival()));
    let active = event["active"].as_bool().unwrap_or(false);
    let data = json!({"sampled":clock.timestamp_millis(),"clock":clock.naive_local().to_string(),
        "parties":matching.as_deref().map(|p|p.open_listings().into_iter().map(|(id,min,max,size,limit)|
            json!({"id":id,"min":min,"max":max,"size":size,"limit":limit})).collect::<Vec<_>>()),
        "uniques":rows,"seasonal":seasons.as_ref().map(|s|s.report(active)),"carnival":event});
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
fn managed_carnival_has_one_window_and_no_repeating_fallback() {
    let mut config = GameConfig::default();
    config.systems.balloon_event = true;
    let clock = chrono::Local::now();
    let ms = clock.timestamp_millis();
    let managed = Some(serde_json::from_value(json!({"enabled":true, "start":ms, "end":ms+60_000})).unwrap());
    let data = carnival(&config, clock, managed);
    assert_eq!(data["windows"].as_array().unwrap().len(), 1);
    assert_eq!(data["active"], true);
    assert_eq!(carnival(&config, clock - chrono::Duration::seconds(1), managed)["active"], false);
    assert!(carnival(&config, clock + chrono::Duration::minutes(1), managed).is_null());
    assert!(carnival(&config, clock, Some(Carnival::default())).is_null());
    config.systems.balloon_event = false;
    assert!(carnival(&config, clock, managed).is_null());
}

#[test]
fn event_uses_live_switch_and_settings() {
    let mut config = GameConfig::default();
    let now = chrono::Local::now();
    config.systems.balloon_event = true;
    config.events.balloon.daily_limit = 7;
    let data = carnival(&config, now, None);
    assert_eq!(data["daily"], 7);
    assert_eq!(data["active"], true);
    assert_eq!(data["windows"].as_array().unwrap().len(), 8);
    config.systems.balloon_event = false;
    assert!(carnival(&config, now, None).is_null());
}
