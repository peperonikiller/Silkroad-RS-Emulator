//! Web starts are single-use, tied to a live character. Never create a second player.
use super::*;
use crate::agent::goal::GoalTracker;
use crate::comp::{
    drop::Drop, inventory::PlayerInventory, monster::Monster, skill::SkillBook, status::ActiveStatusEffects,
    visibility::Visibility, GameEntity, Health, Mana,
};
use crate::ext::DbPool;
use crate::game::logout::Logout;
use crate::world::WorldData;
use serde::Deserialize;
use serde_json::json;
use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction};
use silkroad_protocol::movement::PlayerMovementRequest;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
struct Plan {
    #[serde(default)]
    offline: bool,
    #[serde(default)]
    offline_potions: bool,
    radius: u32,
    minutes: u32,
    min_hp: u32,
    min_mp: u32,
    pace: u32,
    priority: String,
    avoid_busy: bool,
    party_mobs: bool,
    defend: bool,
    ranks: Vec<u8>,
    monsters: Vec<u32>,
    exclude: Vec<u32>,
    loot: String,
    loot_radius: u32,
    items: Vec<u32>,
    full_stop: bool,
    attack: String,
    buffs: bool,
    skills: Vec<u32>,
    buff_skills: Vec<u32>,
}
impl Plan {
    fn valid(&self) -> bool {
        (5..=100).contains(&self.radius)
            && (1..=480).contains(&self.minutes)
            && self.min_hp <= 95
            && self.min_mp <= 95
            && (700..=5000).contains(&self.pace)
            && (1..=30).contains(&self.loot_radius)
            && !self.ranks.is_empty()
            && self.ranks.iter().all(|r| matches!(r, 0 | 1 | 3 | 4 | 5 | 6 | 7 | 8))
            && matches!(self.attack.as_str(), "basic" | "macro" | "custom")
            && matches!(self.loot.as_str(), "off" | "all" | "allow" | "except")
            && matches!(self.priority.as_str(), "nearest" | "weak" | "rare" | "center")
    }
    fn accepts(&self, id: u32, rank: u8, party: bool, engaged: bool) -> bool {
        self.ranks.contains(&rank)
            && (!party || self.party_mobs)
            && (!engaged || !self.avoid_busy)
            && !self.exclude.contains(&id)
            && (self.monsters.is_empty() || self.monsters.contains(&id))
    }
    fn pick(&self, id: u32) -> bool {
        match self.loot.as_str() {
            "all" => true,
            "allow" => self.items.contains(&id),
            "except" => !self.items.contains(&id),
            _ => false,
        }
    }
}
/// Keep exactly one existing character, with no packet input. The normal
/// disconnect path still owns persistence, replacement and despawn.
#[derive(Component)]
pub(crate) struct OfflineHunt;

pub(crate) fn retire(
    time: Res<Time>,
    offline: Query<
        (
            Entity,
            Option<&Run>,
            Option<&crate::game::boosters::Boosters>,
            Option<&crate::comp::Playing>,
        ),
        With<OfflineHunt>,
    >,
    mut exits: MessageWriter<crate::event::ClientDisconnectedEvent>,
) {
    let now = crate::game::inventory::current_unix_ms();
    for (entity, run, boosts, playing) in &offline {
        if playing.is_some_and(|p| p.1.is_replaced()) {
            continue; // close_replaced_sessions already handles this case.
        }
        if !run.is_some_and(|r| {
            r.plan.as_ref().is_some_and(|p| p.offline)
                && time.elapsed().saturating_sub(r.fresh) <= Duration::from_secs(6)
        }) || boosts.and_then(|b| b.offline_hunt_until(now)).is_none()
        {
            exits.write(crate::event::ClientDisconnectedEvent(entity));
        }
    }
}

#[derive(Component)]
pub(crate) struct Run {
    key: String,
    seq: i64,
    state: &'static str,
    plan: Option<Plan>,
    center: Position,
    since: Duration,
    fresh: Duration,
    next: Duration,
    buff_due: Duration,
    cursor: usize,
    attempts: u32,
    pickups: u32,
    last: Option<(Entity, Duration)>,
    skip: Option<(Entity, Duration)>,
}
impl Run {
    fn new(center: Position) -> Self {
        Self {
            key: format!("{:032x}", rand::random::<u128>()),
            seq: 0,
            state: "Ready",
            plan: None,
            center,
            since: Duration::ZERO,
            fresh: Duration::ZERO,
            next: Duration::ZERO,
            buff_due: Duration::ZERO,
            cursor: 0,
            attempts: 0,
            pickups: 0,
            last: None,
            skip: None,
        }
    }
    fn receive(&mut self, now: Duration, seq: i64, start: Option<String>, cfg: &str, at: Position) {
        self.fresh = now;
        if seq <= self.seq {
            return;
        }
        self.seq = seq;
        self.plan = None;
        if start.as_deref() != Some(&self.key) {
            self.state = "Stopped";
            return;
        }
        let Ok(plan) = serde_json::from_str::<Plan>(cfg) else {
            self.state = "Invalid settings";
            return;
        };
        if !plan.valid() {
            self.state = "Invalid settings";
            return;
        }
        self.center = at;
        self.since = now;
        self.plan = Some(plan);
        self.next = now;
        self.cursor = 0;
        self.buff_due = now;
        self.attempts = 0;
        self.pickups = 0;
        self.last = None;
        self.skip = None;
        self.state = "Searching";
    }
}
type Row = (i32, String, i64, Option<String>, String);
#[derive(Default)]
pub(crate) struct Poll {
    next: Duration,
    pending: Option<(Duration, Receiver<Result<Vec<Row>, sqlx::Error>>)>,
}
/// Only opted-in characters have a row. Batch all updates and never block the world.
const PULSE: &str = "UPDATE character_hunt h SET heartbeat=clock_timestamp(),session_key=b.k,status=b.report::jsonb
 FROM unnest($1::integer[],$2::integer[],$3::text[],$4::text[]) b(cid,uid,k,report)
 JOIN characters c ON c.id=b.cid AND c.user_id=b.uid AND c.server_id=$5 AND c.deletion_end IS NULL
 WHERE h.character_id=b.cid
 RETURNING h.character_id,h.session_key,h.command,h.run_session,(h.settings || jsonb_build_object('offline',h.offline))::text";
pub(crate) fn attach(mut cmds: Commands, players: Query<(Entity, &Position), (Added<MacroSession>, With<Player>)>) {
    for (e, pos) in &players {
        cmds.entity(e).insert(Run::new(*pos));
    }
}
// Native auto-potion normally lives in the client. While detached, only
// consume matching HP or MP medicine via the same validated item-use path.
fn medicine(mac: &MacroSession, bag: &PlayerInventory, hp: &Health, mp: &Mana) -> Option<ItemUseRequest> {
    use silkroad_definitions::type_id::{
        ObjectConsumable, ObjectConsumableRecovery as Recovery, ObjectItem, ObjectType,
    };
    use silkroad_game_base::MainInventorySlot;
    if mac.enabled & MACRO_POTION == 0 {
        return None;
    }
    let config = mac.saved[0].as_ref()?.potion_config()?;
    for (rule, (kind, current, max)) in config.rules().into_iter().zip([
        (Recovery::HP, hp.current_health, hp.max_health),
        (Recovery::MP, mp.current_mana, mp.max_mana),
    ]) {
        if !rule.checked || rule.percent > 100 || u64::from(current) * 100 >= u64::from(max) * u64::from(rule.percent) {
            continue;
        }
        for (slot, item) in bag.items() {
            let t = item.reference.common.type_id;
            if matches!(slot, MainInventorySlot::Bag(_))
                && item.reference.common.ref_id == rule.item
                && matches!(ObjectType::from_type_id(&t),Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Recovery(k)))) if k==kind)
            {
                return Some(ItemUseRequest {
                    slot: slot.into(),
                    type_id: t.to_packed_le_bytes(),
                    extra: vec![],
                });
            }
        }
    }
    None
}
use silkroad_protocol::inventory::ItemUseRequest;

fn learned(book: &SkillBook) -> Vec<(u32, &'static str, bool)> {
    static INDEX: std::sync::OnceLock<HashMap<(u32, u8), u32>> = std::sync::OnceLock::new();
    let mut rows = Vec::new();
    for key in book.entries().take(256) {
        let index = INDEX.get_or_init(|| {
            WorldData::skills()
                .iter()
                .filter(|s| {
                    !matches!(s.type_, silkroad_data::skilldata::SkillType::Passive)
                        && !crate::agent::chain::is_follow_up(s.ref_id)
                })
                .map(|s| ((s.group, s.level), s.ref_id))
                .collect()
        });
        if let Some(s) = index.get(&key).and_then(|&id| WorldData::skills().find_id(id)) {
            rows.push((s.ref_id, s.id.as_str(), crate::game::status::is_buff_or_imbue_skill(s)));
        }
    }
    rows.sort_unstable();
    rows
}
pub(crate) fn tick(
    time: Res<Time>,
    tasks: Res<TaskCreator>,
    db: Res<DbPool>,
    server: Res<ServerId>,
    mut poll: Local<Poll>,
    mut cmds: Commands,
    peers: Query<(
        &Client,
        Option<&crate::game::boosters::Boosters>,
        Has<OfflineHunt>,
        Option<&crate::comp::Playing>,
    )>,
    mut players: Query<
        (
            Entity,
            &Player,
            &GameEntity,
            &Position,
            &Health,
            &Mana,
            &PlayerInventory,
            &MacroSession,
            &Visibility,
            &SkillBook,
            &ActiveStatusEffects,
            &mut GoalTracker,
            &mut Run,
            Has<Logout>,
        ),
        With<Client>,
    >,
    mobs: Query<(&GameEntity, &Position, &Health, &Monster)>,
    drops: Query<(&GameEntity, &Position, &Drop)>,
    mut moves: MessageReader<PlayerInputEvent<PlayerMovementRequest>>,
    mut actions: MessageWriter<PlayerInputEvent<PerformAction>>,
    mut medicines: MessageWriter<PlayerInputEvent<ItemUseRequest>>,
) {
    let now = time.elapsed();
    let manual: HashSet<_> = moves.read().map(|e| e.player).collect();
    let mut updates = HashMap::new();
    if let Some((sent, mut rx)) = poll.pending.take() {
        match rx.try_recv() {
            Ok(Ok(rows)) if now.saturating_sub(sent) < Duration::from_secs(4) => {
                for (id, k, seq, start, cfg) in rows {
                    updates.insert(id, (k, seq, start, cfg));
                }
            },
            Err(TryRecvError::Empty) => poll.pending = Some((sent, rx)),
            Ok(Err(_)) => {
                tracing::warn!("Hunt status sync failed");
                poll.next = now + Duration::from_secs(15);
            },
            _ => {},
        }
    }
    let send = now >= poll.next && poll.pending.is_none();
    let (mut ids, mut owners, mut keys, mut reports) = (vec![], vec![], vec![], vec![]);
    for (entity, p, actor, pos, hp, mp, bag, mac, vis, book, status, mut goal, mut run, leaving) in &mut players {
        let id = p.character.id as i32;
        let Ok((client, boosts, offline, playing)) = peers.get(entity) else {
            continue;
        };
        let plus = boosts.and_then(|b| b.offline_hunt_until(crate::game::inventory::current_unix_ms()));
        let was = run.plan.is_some();
        if let Some((key, seq, start, cfg)) = updates.remove(&id) {
            if key == run.key {
                run.receive(now, seq, start, &cfg, *pos);
            }
        }
        let unsafe_state = if leaving
            || (!offline && client.is_disconnected())
            || playing.is_some_and(|p| p.1.is_replaced())
            || p.character.state != SpawningState::Finished
        {
            Some("Leaving world")
        } else if hp.is_dead() {
            Some("Dead")
        } else if is_town(pos.location().region()) {
            Some("In town")
        } else if bag.exchange_held || bag.market_held {
            Some("Trading")
        } else if mac.enabled & (MACRO_HUNT | MACRO_SKILL) != 0 {
            Some("Native macro on")
        } else if manual.contains(&entity) {
            Some("Manual movement")
        } else if now.saturating_sub(run.fresh) > Duration::from_secs(6) {
            Some("Connection lost")
        } else {
            None
        };
        if let Some(plan) = &run.plan {
            let stop = unsafe_state.or_else(|| {
                if plan.offline && plus.is_none() {
                    Some("Premium PLUS required")
                } else if offline && !plan.offline {
                    Some("Stopped")
                } else if now.saturating_sub(run.since) >= Duration::from_secs(plan.minutes as u64 * 60) {
                    Some("Timer finished")
                } else if pos.distance_to(&run.center) > (plan.radius as f32 * 10. + 30.).powi(2) {
                    Some("Outside radius")
                } else if hp.current_health.saturating_mul(100) < hp.max_health.saturating_mul(plan.min_hp) {
                    Some("Low HP")
                } else if mp.current_mana.saturating_mul(100) < mp.max_mana.saturating_mul(plan.min_mp) {
                    Some("Low MP")
                } else if plan.full_stop && bag.empty_slot().is_none() {
                    Some("Bag full")
                } else {
                    None
                }
            });
            if let Some(reason) = stop {
                run.plan = None;
                run.state = reason;
            }
        }
        if was && run.plan.is_none() {
            goal.reset();
            actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
        }
        let detach = !offline && run.plan.as_ref().is_some_and(|p| p.offline);
        if detach {
            cmds.entity(entity).insert(OfflineHunt);
            client.close_transport();
        }
        if send && !leaving && p.character.state == SpawningState::Finished {
            ids.push(id);
            owners.push(p.user.id as i32);
            keys.push(run.key.clone());
            let skills = mac.saved[1]
                .as_ref()
                .and_then(MacroSection::auto_skills)
                .unwrap_or_default();
            let nearby: std::collections::BTreeSet<_> = vis
                .entities_in_radius
                .iter()
                .filter_map(|r| mobs.get(r.0).ok())
                .map(|(ge, _, _, _)| (ge.ref_id, WorldData::character_code(ge.ref_id).unwrap_or("Monster")))
                .take(100)
                .collect();
            let supplies: std::collections::BTreeSet<_> = bag
                .items()
                .map(|(_, item)| (item.reference.common.ref_id, item.reference.common.id.as_str()))
                .collect();
            reports.push(json!({"nearby":nearby,"learned":learned(book),"supplies":supplies,"plusUntil":plus,"offline":offline || detach,"active":run.plan.is_some(),"state":run.state,"seq":run.seq,"hp":hp.current_health,"maxHp":hp.max_health,"mp":mp.current_mana,"maxMp":mp.max_mana,"elapsed":now.saturating_sub(run.since).as_secs(),"attempts":run.attempts,"pickups":run.pickups,"native":mac.enabled,"attackIds":skills.attack.skills,"buffIds":skills.buff.skills}).to_string());
        }
        if run.plan.is_none() || now < run.next || status.is_action_blocked() {
            continue;
        }

        let run = &mut *run;
        let plan = run.plan.as_ref().unwrap();
        let radius = (plan.radius as f32 * 10.).powi(2);
        run.next = now + Duration::from_millis(plan.pace.into());
        if offline && plan.offline_potions {
            if let Some(request) = medicine(mac, bag, hp, mp) {
                medicines.write(PlayerInputEvent::new(entity, request));
            }
        }
        let skipped = |e: Entity| run.skip.is_some_and(|(x, t)| x == e && now < t);
        if goal.has_goal() {
            if let Some((e, t)) = run.last {
                let escaped = mobs
                    .get(e)
                    .is_ok_and(|(_, p, _, _)| p.distance_to(&run.center) > radius);
                if escaped || now.saturating_sub(t) > Duration::from_secs(12) && goal.attack_target().is_none() {
                    goal.reset();
                    run.last = None;
                    run.skip = Some((e, now + Duration::from_secs(10)));
                    actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
                }
            }
            continue;
        }
        let mut emit = |kind| {
            actions.write(PlayerInputEvent::new(entity, PerformAction::Do(kind)));
        };
        let presets = mac.saved[1]
            .as_ref()
            .and_then(MacroSection::auto_skills)
            .unwrap_or_default();
        let known = |id: u32| {
            WorldData::skills()
                .find_id(id)
                .is_some_and(|s| book.knows_rank(s.group, s.level) && !crate::agent::chain::is_follow_up(id))
        };
        if plan.buffs && now >= run.buff_due {
            let buffs: Vec<u32> = if plan.buff_skills.is_empty() {
                presets.buff.skills.iter().map(|s| s.1).collect()
            } else {
                plan.buff_skills.clone()
            };
            run.buff_due = now + Duration::from_secs(6);
            if let Some(id) = buffs.into_iter().find(|&id| {
                known(id)
                    && WorldData::skills()
                        .find_id(id)
                        .is_some_and(crate::game::status::is_buff_or_imbue_skill)
                    && !status.buffs.iter().any(|b| b.skill_id == id)
            }) {
                emit(DoActionType::UseSkill {
                    ref_id: id,
                    target: ActionTarget::Entity(actor.unique_id),
                });
                run.state = "Buffing";
                continue;
            }
        }
        let mut target = None;
        let mut loot = None;
        for seen in &vis.entities_in_radius {
            let e = seen.0;
            if skipped(e) {
                continue;
            }
            if let Ok((ge, at, life, m)) = mobs.get(e) {
                let dist = pos.distance_to(at);
                let home = at.distance_to(&run.center);
                let rank = m.rarity.kind() as u8;
                if ge.unique_id != seen.1.unique_id
                    || life.is_dead()
                    || home > radius
                    || !dist.is_finite()
                    || !plan.accepts(
                        ge.ref_id,
                        rank,
                        m.rarity.is_party(),
                        m.target.is_some_and(|t| t != entity),
                    )
                {
                    continue;
                }
                let key = (
                    !(plan.defend && m.target == Some(entity)),
                    match plan.priority.as_str() {
                        "rare" => u32::from(rank == 0),
                        "weak" => life.current_health,
                        "center" => home as u32,
                        _ => 0,
                    },
                    dist as u32,
                    ge.unique_id,
                    e,
                );
                if target.is_none_or(|old| key < old) {
                    target = Some(key)
                }
            } else if plan.loot != "off" {
                let Ok((ge, at, item)) = drops.get(e) else { continue };
                let dist = pos.distance_to(at);
                if ge.unique_id != seen.1.unique_id
                    || item.claimed
                    || item.trader.is_some()
                    || !item.owned_by(actor, p.character.id)
                    || !plan.pick(item.item.reference.common.ref_id)
                    || dist > (plan.loot_radius as f32 * 10.).powi(2)
                    || at.distance_to(&run.center) > radius
                {
                    continue;
                }
                let key = (dist as u32, ge.unique_id, e);
                if loot.is_none_or(|old| key < old) {
                    loot = Some(key)
                }
            }
        }
        if let Some((_, uid, e)) = loot.filter(|_| target.is_none_or(|t| t.0) && bag.empty_slot().is_some()) {
            emit(DoActionType::PickupItem {
                target: ActionTarget::Entity(uid),
            });
            run.pickups += 1;
            run.state = "Collecting";
            run.last = Some((e, now));
            run.skip = Some((e, now + Duration::from_secs(5)));
        } else if let Some((_, _, _, uid, e)) = target {
            let list = match plan.attack.as_str() {
                "macro" => presets.attack.skills.iter().map(|s| s.1).collect(),
                "custom" => plan.skills.clone(),
                _ => vec![],
            };
            let skill = list
                .get(run.cursor % list.len().max(1))
                .copied()
                .filter(|id| known(*id));
            run.cursor = run.cursor.wrapping_add(1);
            let target = ActionTarget::Entity(uid);
            emit(match skill {
                Some(ref_id) => DoActionType::UseSkill { ref_id, target },
                None => DoActionType::Attack { target },
            });
            run.state = "Attacking";
            run.attempts += 1;
            run.last = Some((e, now));
        } else {
            run.state = "Searching";
            run.last = None;
        }
    }
    if send {
        poll.next = now + Duration::from_millis(1400);
        if !ids.is_empty() {
            let pool = sqlx::PgPool::clone(&db);
            let server = server.0 as i32;
            poll.pending = Some((
                now,
                tasks.create_task(async move {
                    sqlx::query_as::<_, Row>(PULSE)
                        .bind(ids)
                        .bind(owners)
                        .bind(keys)
                        .bind(reports)
                        .bind(server)
                        .fetch_all(&pool)
                        .await
                }),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_game_base::{GlobalPosition, Heading};
    const SETTINGS: &str = r#"{"radius":30,"minutes":15,"minHp":20,"minMp":0,"pace":1000,"priority":"nearest","avoidBusy":true,"partyMobs":false,"defend":true,"ranks":[0,1],"monsters":[],"exclude":[42],"loot":"allow","items":[15],"lootRadius":15,"fullStop":true,"attack":"basic","buffs":false,"skills":[],"buffSkills":[]}"#;
    #[test]
    fn offline_keeps_one_player_only_until_expiry_and_refuses_regular_tickets() {
        use crate::event::ClientDisconnectedEvent;
        use crate::game::boosters::plus_for_test;
        use std::sync::Arc;
        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _guard = rt.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(TaskCreator::from(rt.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(ServerId(1))
            .add_message::<PlayerInputEvent<PlayerMovementRequest>>()
            .add_message::<PlayerInputEvent<PerformAction>>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<ItemUseRequest>>()
            .add_systems(Update, (attach, tick, retire).chain());
        let at = Position::new(GlobalPosition(cgmath::Vector3::new(10000., 0., 10000.)), Heading(0.));
        let (conn, _peer) = skrillax_server::Connection::detached();
        let mut player = Player::for_test("tester");
        player.character.state = SpawningState::Finished;
        let e = app
            .world_mut()
            .spawn((
                (
                    Client(conn),
                    player,
                    GameEntity {
                        unique_id: 1,
                        ref_id: 1907,
                    },
                    at,
                    GoalTracker::default(),
                ),
                (
                    Health::new(1000),
                    Mana::with_max(1000),
                    SkillBook::new(&[]),
                    Visibility::with_radius(500.),
                    ActiveStatusEffects::default(),
                ),
                (
                    PlayerInventory::for_test(32),
                    MacroSession::default(),
                    plus_for_test(24196, i64::MAX),
                ),
            ))
            .id();
        app.update();
        let start = |app: &mut App, seq| {
            let mut r = app.world_mut().get_mut::<Run>(e).unwrap();
            let key = r.key.clone();
            r.receive(
                Duration::ZERO,
                seq,
                Some(key),
                &SETTINGS.replace("{", "{\"offline\":true,"),
                at,
            );
        };
        start(&mut app, 1);
        app.update();
        assert_eq!(app.world().get::<Run>(e).unwrap().state, "Premium PLUS required");
        assert!(!app.world().get::<Client>(e).unwrap().is_disconnected());
        app.world_mut().entity_mut(e).insert(plus_for_test(24305, i64::MAX));
        let ge = GameEntity {
            unique_id: 42,
            ref_id: 5,
        };
        let monster = app
            .world_mut()
            .spawn((
                ge,
                at,
                Health::new(100),
                Monster {
                    target: None,
                    rarity: silkroad_definitions::rarity::EntityRarityType::Normal.into(),
                },
            ))
            .id();
        app.world_mut()
            .get_mut::<Visibility>(e)
            .unwrap()
            .entities_in_radius
            .insert(crate::comp::EntityReference(monster, ge));
        start(&mut app, 2);
        app.update();
        app.update();
        assert_eq!(app.world().get::<Run>(e).unwrap().attempts, 1);
        assert!(app.world().get::<OfflineHunt>(e).is_some());
        assert!(app.world().get::<Client>(e).unwrap().is_disconnected());
        assert!(app.world().resource::<Messages<ClientDisconnectedEvent>>().is_empty());
        app.world_mut().entity_mut(e).insert(plus_for_test(24305, 1));
        app.update();
        assert!(app.world().get::<Run>(e).unwrap().plan.is_none());
        assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
    }
    #[test]
    fn filters_enforce_target_and_item_lists() {
        let mut plan: Plan = serde_json::from_str(SETTINGS).unwrap();
        assert!(plan.valid() && plan.accepts(5, 0, false, false));
        assert!(!plan.accepts(42, 0, false, false));
        assert!(!plan.accepts(5, 0, true, false));
        assert!(!plan.accepts(5, 4, false, false));
        assert!(!plan.accepts(5, 1, false, true));
        assert!(plan.pick(15) && !plan.pick(20));
        plan.radius = 101;
        assert!(!plan.valid());
    }
    #[test]
    fn starts_once_and_never_replays_after_stop_or_reconnect() {
        let at = Position::new(GlobalPosition(cgmath::Vector3::new(10000., 0., 10000.)), Heading(0.));
        let mut run = Run::new(at);
        let key = Some(run.key.clone());
        run.receive(Duration::ZERO, 1, key.clone(), SETTINGS, at);
        assert!(run.plan.is_some());
        run.plan = None;
        run.receive(Duration::ZERO, 1, key.clone(), SETTINGS, at);
        assert!(run.plan.is_none());
        run.receive(Duration::ZERO, 2, key.clone(), SETTINGS, at);
        run.receive(Duration::ZERO, 3, None, SETTINGS, at);
        assert!(run.plan.is_none());
        let mut other = Run::new(at);
        other.receive(Duration::ZERO, 4, key, SETTINGS, at);
        assert!(other.plan.is_none());
        other.receive(Duration::ZERO, 5, Some(other.key.clone()), "{}", at);
        assert!(other.plan.is_none());
    }
}
