//! Web starts are single-use and bound to one agent session, including detached portal logins.
use super::*;
pub(crate) mod drive;
mod dungeon;
mod protection;
pub(crate) mod ranks;
mod pursuit;
mod xp;
mod route;
mod roam;
mod travel;
pub(crate) use pursuit::Approach;
pub(crate) mod supply;
use crate::agent::goal::GoalTracker;
use crate::comp::{
    drop::Drop, inventory::PlayerInventory, monster::Monster, skill::SkillBook, status::ActiveStatusEffects,
    visibility::Visibility, GameEntity, Health, Mana,
};
use crate::ext::DbPool;
use crate::game::logout::Logout;
use crate::game::stall::{web, Stalls};
use crate::world::WorldData;
use drive::{category, learned, xy};
use serde::Deserialize;
use serde_json::json;
use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction};
use silkroad_protocol::movement::PlayerMovementRequest;
use silkroad_protocol::world::BerserkRequest;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
struct Plan {
    #[serde(default)]
    supply: supply::Config,
    #[serde(default)]
    offline: bool,
    #[serde(default)]
    offline_potions: bool,
    #[serde(default)]
    auto_stat: Option<String>,
    #[serde(default)]
    hp_potion: protection::Slot,
    #[serde(default)]
    mp_potion: protection::Slot,
    #[serde(default)]
    training: Option<[f32;2]>,
    dungeon_training: Option<dungeon::Center>,
    web_dungeon: Option<String>,
    #[serde(default)]
    destination: Option<String>,
    #[serde(default)]
    town_gates: bool,
    #[serde(default)]
    gold_reserve: u64,
    #[serde(default)]
    allow_keys: bool,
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
    #[serde(default)]
    skip_loot: Vec<String>,
    #[serde(default)]
    sell_ids: Vec<u32>,
    #[serde(default)]
    imbue: u32,
    #[serde(default)]
    speed_skill: u32,
    #[serde(default)]
    speed_drug: u32,
    #[serde(default)]
    always_speed: bool,
    #[serde(default)]
    devil: bool,
    #[serde(default)]
    berserk: bool,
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
            && self.supply.valid()
            && self.hp_potion.valid(self.min_hp)
            && self.mp_potion.valid(self.min_mp)
            && self.sell_ids.len() <= 100 && !self.sell_ids.contains(&0)
            && !(self.supply.enabled && self.offline)
            && self.min_hp <= 95
            && self.min_mp <= 95
            && (700..=5000).contains(&self.pace)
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
            && (self.monsters.contains(&id) || (self.monsters.is_empty() && !crate::game::statues::trap(id)))
    }
    fn accepts_drop(&self, d: &Drop) -> bool {
        let item = d.item.reference;
        self.pick(item.common.ref_id)
            && !self.skip_loot.iter().any(|k| {
                drive::excluded(
                    k,
                    &item.common.type_id,
                    &item.common.id,
                    matches!(d.item.type_data, silkroad_game_base::ItemTypeData::Gold { .. }),
                )
            })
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
    shutdown: Option<Res<crate::management::ShutdownRequest>>,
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
    let restarting = shutdown.is_some_and(|s| s.offline_paused(std::time::Instant::now()));
    for (entity, run, boosts, playing) in &offline {
        if playing.is_some_and(|p| p.1.is_replaced()) {
            continue; // close_replaced_sessions already handles this case.
        }
        if restarting || !run.is_some_and(|r| {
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
    trip: Option<supply::Trip>,
    radar: Option<dungeon::Radar>,
    catalog: web::Catalog,
    pending_stall: Option<web::Request>,
    retry: HashMap<u32, Duration>,
    pub(crate) key: String,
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
    xp:u64,
    pace: xp::Pace,
    kills:u64,
    pub(crate) mail: std::sync::Arc<std::sync::Mutex<crate::chat::web::Mailbox>>,
    roaming: Option<(Position, Duration)>,
    pursuit: pursuit::Pursuit,
}
impl Run {
    pub(crate) fn gain(&mut self,amount:i64){
        if self.plan.is_some() && amount>0 {self.xp=self.xp.saturating_add(amount as u64)}
    }
    pub(crate) fn kill(&mut self){
        if self.plan.is_some(){self.kills+=1}
    }
    pub(crate) fn pet_allows(&self, drop: &Drop, at: &Position, owner: &Position) -> bool {
        self.plan.as_ref().is_none_or(|p| {
            let radius = (p.radius as f32 * 10.).powi(2);
            p.accepts_drop(drop) && at.distance_to(&self.center) <= radius && at.distance_to(owner) <= radius
        })
    }
    pub(crate) fn connected(&self, now: Duration) -> bool {
        now.saturating_sub(self.fresh) < Duration::from_secs(7)
    }
    pub(crate) fn new(center: Position) -> Self {
        Self {
            trip: None,
            radar: None,
            catalog: Default::default(),
            pending_stall: None,
            retry: HashMap::new(),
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
            xp:0,kills:0,
            pace: xp::Pace::default(),
            mail:default(),
            roaming: None,
            pursuit: default(),
        }
    }
    fn receive(&mut self, now: Duration, seq: i64, start: Option<String>, cfg: &str, at: Position) {
        self.fresh = now;
        if seq <= self.seq {
            return;
        }
        self.seq = seq;
        self.trip = None;
        self.plan = None;
        self.roaming = None;
        self.pursuit = default();
        if start.as_deref() != Some(&self.key) {
            self.state = "Stopped";
            return;
        }
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(cfg) {
            if let Some(web) = value.get("webStall") {
                self.pending_stall = serde_json::from_value(web.clone()).ok();
                self.state = "Check stall settings";
                return;
            }
        }
        self.retry.clear();
        let Ok(mut plan) = serde_json::from_str::<Plan>(cfg) else {
            self.state = "Invalid settings";
            return;
        };
        if !plan.offline && plan.web_dungeon != dungeon::key(&at) {
            self.state = "Map changed. Refresh Botting";
            return;
        }
        if plan.web_dungeon.is_some() || plan.offline {
            // Keep outdoor shopping and sale preferences in the saved plan only.
            plan.supply.enabled = false;
        }
        if !plan.valid() {
            self.state = "Invalid settings";
            return;
        }
        self.center = at;
        self.since = now;
        self.xp=0;
        self.pace = xp::Pace::default();
        self.kills=0;
        self.mail.lock().unwrap().rares.clear();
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
use silkroad_protocol::inventory::ItemUseRequest;

pub(crate) fn tick(
    time: Res<Time>,
    tasks: Res<TaskCreator>,
    db: Res<DbPool>,
    server: Res<ServerId>,
    mut poll: Local<Poll>,
    stalls: Option<Res<Stalls>>,
    (quests,nav,shutdown,config): (Option<Res<crate::game::quest::StarterQuests>>,Option<Res<crate::ext::Navmesh>>,
        Option<Res<crate::management::ShutdownRequest>>, Res<crate::config::GameConfig>),
    mut rage: MessageWriter<PlayerInputEvent<BerserkRequest>>,
    mut cmds: Commands,
    mut peers: Query<(
        &Client,
        Option<&crate::game::boosters::Boosters>,
        Has<OfflineHunt>,
        Has<web::Detached>,
        Option<&web::ResultText>,
        Option<&crate::comp::player::Buffed>,
        Has<crate::agent::state::Moving>,
        Option<&crate::comp::Playing>,
        Option<&mut crate::comp::player::StatPoints>,
        Has<crate::persistence::ProgressHold>,
        &crate::comp::exp::Leveled,
        &crate::comp::exp::Experienced,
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
            Option<&crate::game::quest::QuestJournal>,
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
    let restarting = shutdown.is_some_and(|s| s.offline_paused(std::time::Instant::now()));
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
    for (entity, p, actor, pos, hp, mp, bag, mac, vis, book, status, mut goal, mut run, leaving, journal) in &mut players {
        let id = p.character.id as i32;
        let Ok((client, boosts, offline, shop_offline, shop_msg, buffed, moving, playing, points, held, level, experience)) = peers.get_mut(entity) else {
            continue;
        };
        let plus = boosts.and_then(|b| b.offline_hunt_until(crate::game::inventory::current_unix_ms()));
        let was = run.plan.is_some();
        if let Some((key, seq, start, cfg)) = updates.remove(&id) {
            if key == run.key {
                let close = seq > run.seq && start.is_none();
                let changed=seq>run.seq;
                run.receive(now, seq, start, &cfg, *pos);
                if changed && run.plan.is_some() {
                    if run.plan.as_ref().is_some_and(|p|p.offline) && !supply::has_return(bag) {
                        run.plan=None;
                        run.state="Missing town return scroll";
                    } else if let Err(reason)=supply::select_training(&mut run, *pos, nav.as_deref(), now) {
                        run.plan=None;
                        run.state=reason;
                    } else if run.trip.is_some() {
                        goal.reset();
                        actions.write(PlayerInputEvent::new(entity,PerformAction::Stop));
                    }
                }
                if close && stalls.as_ref().is_some_and(|s| s.web_status(entity).is_some()) {
                    cmds.entity(entity).insert(web::Close);
                }
                if let Some(req) = run.pending_stall.take() {
                    if !was
                        && !offline
                        && !shop_offline
                        && !leaving
                        && !client.is_disconnected()
                        && is_town(pos.location().region())
                    {
                        if let Some(order) = run.catalog.order(req) {
                            cmds.entity(entity).remove::<web::ResultText>().insert(order);
                            run.state = "Opening stall";
                        } else {
                            run.state = "Inventory changed"
                        }
                    } else {
                        run.state = "Stop hunting and stand in town"
                    }
                }
            }
        }
        let unsafe_state = if leaving
            || (!offline && client.is_disconnected())
            || playing.is_some_and(|p| p.1.is_replaced())
            || (p.character.state != SpawningState::Finished && !run.trip.as_ref().is_some_and(supply::Trip::loading))
        {
            Some("Leaving world")
        } else if hp.is_dead() {
            Some("Dead")
        } else if run.trip.is_none() && is_town(pos.location().region()) {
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
                if run.trip.is_none() && !dungeon::same_map(pos, &run.center) {
                    Some("Left the training map")
                } else if plan.offline && restarting {
                    Some("Offline hunting paused for restart")
                } else if plan.offline && plus.is_none() {
                    Some("Premium PLUS required")
                } else if offline && !plan.offline {
                    Some("Stopped")
                } else if now.saturating_sub(run.since) >= Duration::from_secs(plan.minutes as u64 * 60) {
                    Some("Timer finished")
                } else if run.trip.is_none() && pos.distance_to(&run.center) > (plan.radius as f32 * 10. + 30.).powi(2)
                {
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
        if !held && send && run.trip.is_none() {
            if let (Some(mut stats), Some(mode)) = (points, run.plan.as_ref().and_then(|p|p.auto_stat.as_deref())) {
                if stats.remaining_points()>0 {
                    match mode {
                        "str"=>{stats.spend_str();client.send(silkroad_protocol::world::IncreaseStrResponse::Success);},
                        "int"=>{stats.spend_int();client.send(silkroad_protocol::world::IncreaseIntResponse::Success);},
                        _=>{}
                    }
                }
            }
        }
        if was || run.plan.is_some(){run.mail.lock().unwrap().active=run.plan.is_some();}
        if was && run.plan.is_none() {
            goal.reset();
            actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
        }
        let detach = !offline && run.plan.as_ref().is_some_and(|p| p.offline);
        if detach {
            cmds.entity(entity).insert(OfflineHunt);
            client.close_transport();
            if let Some(playing) = playing {
                playing.1.mark_offline_hunt();
            }
        }
        if send && !leaving && (p.character.state == SpawningState::Finished || run.trip.is_some()) {
            ids.push(id);
            owners.push(p.user.id as i32);
            crate::chat::web::attach(&run.mail,client,&run.key,p.user.id,id);
            keys.push(run.key.clone());
            let skills = mac.saved[1]
                .as_ref()
                .and_then(MacroSection::auto_skills)
                .unwrap_or_default();
            let nearby: std::collections::BTreeSet<_> = vis
                .entities_in_radius
                .iter()
                .filter_map(|r| mobs.get(r.0).ok().filter(|(ge, at, _, _)| {
                    ge.unique_id == r.1.unique_id && dungeon::visible(nav.as_deref(), pos, at)
                }))
                .map(|(ge, _, _, _)| {
                    (
                        ge.ref_id,
                        crate::management::admin::catalogue::label(
                            WorldData::character_code(ge.ref_id).unwrap_or("Monster"),
                        ),
                    )
                })
                .take(100)
                .collect();
            let supplies: std::collections::BTreeSet<_> = bag
                .items()
                .map(|(_, item)| (item.reference.common.ref_id, item.reference.common.id.as_str()))
                .collect();
            let mut points = Vec::new();
            for seen in &vis.entities_in_radius {
                let e = seen.0;
                if let Ok((ge, at, h, m)) = mobs.get(e) {
                    if ge.unique_id == seen.1.unique_id && !h.is_dead() && dungeon::visible(nav.as_deref(), pos, at) {
                        points.push(json!([
                            xy(at),
                            "mob",
                            ge.ref_id,
                            h.current_health,
                            h.max_health,
                            m.target == Some(entity),
                            goal.attack_target() == Some(e),
                            m.rarity.kind() as u8
                        ]));
                    }
                } else if let Ok((ge, at, d)) = drops.get(e) {
                    if ge.unique_id == seen.1.unique_id
                        && !d.claimed
                        && d.trader.is_none()
                        && d.owned_by(actor, p.character.id)
                        && dungeon::visible(nav.as_deref(), pos, at)
                    {
                        points.push(json!([xy(at), "drop", d.item.reference.common.ref_id]));
                    }
                }
                if points.len() >= 256 {
                    break;
                }
            }
            let sale = stalls.as_ref().and_then(|s| s.web_status(entity));
            let items = run.catalog.rows(bag);
            let loc = pos.position().to_local();
            let effects: Vec<_> = status.buffs.iter().map(|b| (b.skill_id, b.remaining_ms)).collect();
            let active = quests.as_deref().zip(journal).map(|(q,j)|q.web_progress(j));
            let floor = serde_json::to_value(run.radar(nav.as_deref(), pos)).unwrap_or_default();
            let level = level.current_level();
            let capped = level >= config.max_level;
            let current = experience.experience();
            let required = if capped {
                None
            } else {
                WorldData::levels().get_exp_for_level(level).filter(|&n| n > 0)
            };
            let elapsed = now.saturating_sub(run.since).as_secs();
            let gained = run.xp;
            let eta = if run.plan.is_some() {
                required.and_then(|n| run.pace.estimate(elapsed, gained, n.saturating_sub(current)))
            } else {
                None
            };
            let progress = json!({"level":level, "current":current, "required":required, "capped":capped, "etaSeconds":eta});
            let stats=json!({"progress":progress,"xp":run.xp,"kills":run.kills,"rares":run.mail.lock().unwrap().rares});
            reports.push(json!({"stats":stats,"dungeonKey":dungeon::key(pos),"floor":floor,"height":loc.1.y/10.,"quests":active,"bag":supply::inventory(bag),"location":xy(pos),"huntRadius":run.plan.as_ref().map(|p|p.radius),"traveling":run.trip.is_some(),"centerRegion":run.center.location().region().id(),"center":xy(if run.plan.is_some(){&run.center}else{pos}),"region":loc.0.id(),"dungeon":loc.0.is_dungeon(),"town":is_town(loc.0),"points":points,"effects":effects,"rage":p.character.berserk_points,"spirit":crate::game::devil::auto_skill(bag),"speedDrugs":drive::drugs(bag),"stall":sale,"stallOffline":shop_offline,"stallMessage":shop_msg.map(|m|m.0),"inventory":items,"nearby":nearby,"learned":learned(book),"supplies":supplies,"plusUntil":plus,"offline":offline || detach,"active":run.plan.is_some(),"state":run.state,"seq":run.seq,"hp":hp.current_health,"maxHp":hp.max_health,"mp":mp.current_mana,"maxMp":mp.max_mana,"elapsed":now.saturating_sub(run.since).as_secs(),"attempts":run.attempts,"pickups":run.pickups,"native":mac.enabled,"attackIds":skills.attack.skills,"buffIds":skills.buff.skills}).to_string());
        }
        if run.trip.is_some() || run.plan.is_none() || now < run.next || status.is_action_blocked() {
            continue;
        }

        let run = &mut *run;
        let plan = run.plan.as_ref().unwrap();
        let radius = (plan.radius as f32 * 10.).powi(2);
        run.next = now + Duration::from_millis(plan.pace.into());
        if plan.supply.low(bag) && !bag.busy() && pos.copy_number() == 0 && !pos.location().region().is_dungeon() {
            goal.reset();
            actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
            run.last = None;
            run.trip = Some(supply::Trip::new(now, *pos));
            run.state = "Starting supply trip";
            continue;
        }

        let skip = run.skip;
        run.pursuit.unreachable.retain(|_, until| now < *until);
        let skipped = |e: Entity| {
            skip.is_some_and(|(x, t)| x == e && now < t) || run.pursuit.unreachable.contains_key(&e)
        };
        // Ordinary attack goals persist after a skill finishes. Keep the target,
        // but allow the next ready cast as soon as the queued skill is consumed.
        let locked = goal.attack_target();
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
            if let Some((anchor, since)) = run.roaming.filter(|_| locked.is_none()) {
                if now.saturating_sub(since) > Duration::from_secs(6) && anchor.distance_to(pos) < 25. {
                    goal.reset();
                    actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
                    run.roaming = None;
                    continue;
                }
            } else if locked.is_none() || goal.waiting_for_skill() || !goal.has_goal() {
                continue;
            }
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
        let ready = |id: u32| {
            WorldData::skills().find_id(id).is_some_and(|s| {
                !p.timers.blocked(s.group, now)
                    && s.consumed_mp <= mp.current_mana
                    && !status.buffs.iter().any(|b| b.skill_id == id)
                    && run.retry.get(&id).is_none_or(|t| *t <= now)
            })
        };
        let use_self = |id| DoActionType::UseSkill {
            ref_id: id,
            target: ActionTarget::Entity(actor.unique_id),
        };
        let speed_active =
            buffed.is_some_and(|b| b.speed_drug.is_some()) || status.buffs.iter().any(|b| b.mods.speed_pct > 0.0);
        if plan.always_speed && !speed_active && !moving && now >= run.buff_due {
            let id = plan.speed_skill;
            if id > 0
                && known(id)
                && ready(id)
                && WorldData::skills().find_id(id).is_some_and(|s| category(s) == "Speed")
            {
                emit(use_self(id));
                run.retry.insert(id, now + Duration::from_secs(6));
                run.state = "Speed buff";
                continue;
            }
            if plan.speed_drug > 0 && run.retry.get(&0).is_none_or(|t| *t <= now) && (id == 0 || !known(id)) {
                if let Some((_, raw, _)) = drive::drugs(bag).into_iter().find(|a| a.0 == plan.speed_drug) {
                    let slot = bag.slot_from_raw(raw).unwrap();
                    if let Some(item) = bag.get_item_at(slot) {
                        medicines.write(PlayerInputEvent::new(
                            entity,
                            ItemUseRequest {
                                slot: raw,
                                type_id: item.reference.common.type_id.to_packed_le_bytes(),
                                extra: vec![],
                            },
                        ));
                        run.retry.insert(0, now + Duration::from_secs(12));
                        run.state = "Speed drug";
                        continue;
                    }
                }
            }
        }
        if plan.buffs && now >= run.buff_due && !moving {
            let buffs: Vec<u32> = if plan.buff_skills.is_empty() {
                presets.buff.skills.iter().map(|s| s.1).collect()
            } else {
                plan.buff_skills.clone()
            };
            run.buff_due = now + Duration::from_secs(2);
            if let Some(id) = buffs.into_iter().find(|&id| {
                known(id)
                    && WorldData::skills()
                        .find_id(id)
                        .is_some_and(|s| matches!(category(s), "Buff" | "Support" | "Speed"))
                    && ready(id)
            }) {
                emit(DoActionType::UseSkill {
                    ref_id: id,
                    target: ActionTarget::Entity(actor.unique_id),
                });
                run.retry.insert(id, now + Duration::from_secs(12));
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
                if locked.is_some_and(|x| x != e) {
                    continue;
                }
                let dist = pos.distance_to(at);
                let home = at.distance_to(&run.center);
                let rank = m.rarity.kind() as u8;
                if ge.unique_id != seen.1.unique_id
                    || life.is_dead()
                    || home > radius
                    || !dist.is_finite()
                    || !dungeon::visible(nav.as_deref(), pos, at)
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
                    || !dungeon::visible(nav.as_deref(), pos, at)
                    || !plan.accepts_drop(item)
                    || dist > radius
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
        if run.roaming.is_some() && (target.is_some() || loot.is_some() || !goal.has_goal()) {
            if goal.has_goal() && locked.is_none() {
                goal.reset();
                actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
                run.roaming=None;
                run.next=now+Duration::from_millis(150);
                continue;
            }
            run.roaming = None;
        }
        if let Some((_, uid, e)) =
            loot.filter(|_| locked.is_none() && target.is_none_or(|t| t.0) && bag.empty_slot().is_some())
        {
            emit(DoActionType::PickupItem {
                target: ActionTarget::Entity(uid),
            });
            run.pickups += 1;
            run.state = "Collecting";
            run.last = Some((e, now));
            run.skip = Some((e, now + Duration::from_secs(5)));
        } else if let Some((_, _, _, uid, e)) = target {
            if plan.berserk
                && p.character.berserk_points >= 5
                && !status.is_berserk()
                // The refusal has a text, which would come again and again.
                && !crate::game::disguise::is_disguised(status)
                && run.retry.get(&u32::MAX).is_none_or(|t| *t <= now)
            {
                rage.write(PlayerInputEvent::new(entity, BerserkRequest(1)));
                run.retry.insert(u32::MAX, now + Duration::from_secs(8));
                continue;
            }
            if !moving {
                let imbue = plan.imbue;
                if imbue > 0
                    && known(imbue)
                    && ready(imbue)
                    && WorldData::skills()
                        .find_id(imbue)
                        .is_some_and(|s| category(s) == "Imbue")
                {
                    emit(use_self(imbue));
                    run.retry.insert(imbue, now + Duration::from_secs(3));
                    run.state = "Imbuing";
                    run.next = now + Duration::from_millis(400);
                    continue;
                }
                if let Some(id) = crate::game::devil::auto_skill(bag).filter(|id| plan.devil && ready(*id)) {
                    emit(use_self(id));
                    run.retry.insert(id, now + Duration::from_secs(12));
                    run.state = "Devil's Spirit";
                    continue;
                }
            }
            let list = match plan.attack.as_str() {
                "macro" => presets.attack.skills.iter().map(|s| s.1).collect(),
                "custom" => plan.skills.clone(),
                _ => vec![],
            };
            if locked.is_some() && moving {
                continue;
            }
            let skill = drive::next_attack(&list, &mut run.cursor, |id| {
                known(id) && ready(id) && WorldData::skills().find_id(id).is_some_and(|s| category(s) == "Attack")
            });
            if locked.is_some() && skill.is_none() {
                continue;
            }
            let target = ActionTarget::Entity(uid);
            // A goal can be accepted a frame before combat registers its cooldown.
            // Reserve only this skill, leaving the rest of the rotation available.
            if let Some(s) = skill.and_then(|id| WorldData::skills().find_id(id)) {
                run.retry
                    .insert(s.ref_id, now + Duration::from_millis(u64::from(s.timings.cooldown)));
            }
            emit(match skill {
                Some(ref_id) => DoActionType::UseSkill { ref_id, target },
                None => DoActionType::Attack { target },
            });
            run.state = "Attacking";
            run.attempts += 1;
            run.last = Some((e, now));
        } else {
            // A locked monster can disappear or become ineligible between
            // casts. Do not leave a stale attack chasing it without a route.
            if locked.is_some() && run.last.map(|(e, _)| e) == locked {
                goal.reset();
                actions.write(PlayerInputEvent::new(entity, PerformAction::Stop));
            }
            run.last = None;
            run.state = "Searching";
            if !moving && !goal.has_goal() && locked.is_none() {
                if let Some(next) = nav.as_deref().and_then(|mesh| roam::point(mesh, pos, &run.center, radius, rand::random())) {
                    goal.switch_goal(crate::agent::goal::AgentGoal::moving_to(next));
                    run.roaming = Some((*pos, now));
                }
            }
            if run.roaming.is_some() {
                run.state = "Searching on foot";
            }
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
    pub(super) const SETTINGS: &str = r#"{"radius":30,"minutes":15,"minHp":20,"minMp":0,"pace":1000,"priority":"nearest","avoidBusy":true,"partyMobs":false,"defend":true,"ranks":[0,1],"monsters":[],"exclude":[42],"loot":"allow","items":[15],"lootRadius":15,"fullStop":true,"attack":"basic","buffs":false,"skills":[],"buffSkills":[]}"#;
    #[test]
    fn session_counters_only_track_active_hunts_and_reset_on_start() {
        let at = Position::new(GlobalPosition(cgmath::Vector3::new(10000., 0., 10000.)), Heading(0.));
        let mut run = Run::new(at);
        run.gain(10);
        run.kill();
        assert_eq!((run.xp, run.kills), (0, 0));
        run.receive(Duration::ZERO, 1, Some(run.key.clone()), SETTINGS, at);
        run.gain(150);
        run.gain(-10);
        run.kill();
        assert_eq!((run.xp, run.kills), (150, 1));
        run.receive(Duration::ZERO, 2, None, SETTINGS, at);
        run.kill();
        assert_eq!((run.xp, run.kills), (150, 1));
        run.receive(Duration::ZERO, 3, Some(run.key.clone()), SETTINGS, at);
        assert_eq!((run.xp, run.kills), (0, 0));
    }
    #[test]
    fn offline_keeps_one_player_only_until_expiry_and_refuses_regular_tickets() {
        exercise(false, None)
    }
    #[test]
    fn restart_retires_detached_hunters_on_first_warning_or_direct_shutdown() {
        exercise(false, Some("Rusty will restart in 60 seconds for maintenance. Please log out safely."));
        exercise(false, Some("Scheduled server restart in 15 minutes. Please find a safe place and log out."));
        exercise(false, Some("shutdown"));
        exercise(false, Some("before detach"));
    }
    #[test]
    #[ignore = "Requires isolated Global 1.696 Media.pk2"]
    fn same_target_imbue_and_attacks() {
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        let media =
            pk2_sync::sync::readonly::Pk2::open_readonly(std::path::PathBuf::from(path), crate::world::BLOWFISH_KEY)
                .unwrap();
        WorldData::load_data_from(&media).unwrap();
        exercise(true, None)
    }
    fn exercise(rotation: bool, restart: Option<&str>) {
        use crate::event::ClientDisconnectedEvent;
        use crate::game::boosters::plus_for_test;
        use std::sync::Arc;
        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _guard = rt.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        // Use a capped player in the pack-free fixture. Active hunts still report level XP.
        let mut config = crate::config::GameConfig::default();
        config.max_level = 70;
        app.init_resource::<Time>()
            .insert_resource(config)
            .insert_resource(TaskCreator::from(rt.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(ServerId(1))
            .add_message::<PlayerInputEvent<PlayerMovementRequest>>()
            .add_message::<PlayerInputEvent<PerformAction>>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<BerserkRequest>>()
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
                    crate::comp::exp::Leveled::new(70, 70),
                    crate::comp::exp::Experienced::new(0, 0),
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
        if rotation {
            use crate::agent::goal::AgentGoal;
            // The preceding rejected non-PLUS offline request issued a Stop.
            let old = app
                .world_mut()
                .resource_mut::<Messages<PlayerInputEvent<PerformAction>>>()
                .drain()
                .collect::<Vec<_>>();
            assert_eq!(old.len(), 1);
            assert!(matches!(old[0].input, PerformAction::Stop));
            let find = |ty: &str, skip: u32| {
                WorldData::skills()
                    .iter()
                    .find(|s| {
                        s.level == 1
                            && s.id.starts_with("SKILL_CH_")
                            && s.group != skip
                            && s.consumed_mp > 0
                            && s.consumed_mp < 1000
                            && category(s) == ty
                            && !crate::agent::chain::is_follow_up(s.ref_id)
                    })
                    .unwrap()
            };
            let imbue = find("Imbue", 0);
            let first = find("Attack", 0);
            let second = find("Attack", first.group);
            let speed = find("Speed", 0);
            let buff = find("Buff", 0);
            let book = SkillBook::new(&[imbue, first, second, speed, buff].map(|s| (s.group, s.level)));
            let rows = learned(&book);
            println!("{rows:?}");
            assert_eq!(rows.len(), 5);
            app.world_mut().entity_mut(e).insert(book);
            let mut cfg: serde_json::Value = serde_json::from_str(SETTINGS).unwrap();
            cfg["attack"] = json!("custom");
            cfg["skills"] = json!([first.ref_id, second.ref_id]);
            cfg["imbue"] = json!(imbue.ref_id);
            let key = app.world().get::<Run>(e).unwrap().key.clone();
            app.world_mut()
                .get_mut::<Run>(e)
                .unwrap()
                .receive(Duration::ZERO, 2, Some(key), &cfg.to_string(), at);
            let step = |app: &mut App, expected: u32, uid: u32| {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs(1));
                app.update();
                let mut events = app
                    .world_mut()
                    .resource_mut::<Messages<PlayerInputEvent<PerformAction>>>();
                let actions: Vec<_> = events.drain().collect();
                assert_eq!(actions.len(), 1);
                assert!(
                    matches!(&actions[0].input,PerformAction::Do(DoActionType::UseSkill{ref_id,target:ActionTarget::Entity(id)}) if *ref_id==expected && *id==uid)
                );
            };
            step(&mut app, imbue.ref_id, 1);
            app.world_mut()
                .get_mut::<ActiveStatusEffects>(e)
                .unwrap()
                .add_or_replace_buff(crate::game::status::build_skill_buff(imbue, 42, 1000, 1000));
            step(&mut app, first.ref_id, 42);
            app.world_mut()
                .get_mut::<GoalTracker>(e)
                .unwrap()
                .switch_goal(AgentGoal::attacking(monster));
            app.world_mut()
                .get_mut::<Player>(e)
                .unwrap()
                .timers
                .cast(first.group, 1500, 0, Duration::from_secs(2));
            step(&mut app, second.ref_id, 42);
            // The first attack still has one second left on its declared cooldown.
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs(1));
            step(&mut app, first.ref_id, 42);
            app.world_mut()
                .get_mut::<ActiveStatusEffects>(e)
                .unwrap()
                .tick_buffs(600_000);
            step(&mut app, imbue.ref_id, 1);
            return;
        }
        start(&mut app, 2);
        if restart == Some("before detach") {
            let shutdown = crate::management::ShutdownRequest::default();
            shutdown.observe_notice("Server restart in 30 seconds.", std::time::Instant::now());
            app.insert_resource(shutdown);
            app.update();
            assert!(app.world().get::<Run>(e).unwrap().plan.is_none());
            assert!(app.world().get::<OfflineHunt>(e).is_none());
            assert!(!app.world().get::<Client>(e).unwrap().is_disconnected());
            assert!(app.world().resource::<Messages<ClientDisconnectedEvent>>().is_empty());
            return;
        }
        app.update();
        app.update();
        assert_eq!(app.world().get::<Run>(e).unwrap().attempts, 1);
        assert!(app.world().get::<OfflineHunt>(e).is_some());
        assert!(app.world().get::<Client>(e).unwrap().is_disconnected());
        assert!(app.world().resource::<Messages<ClientDisconnectedEvent>>().is_empty());
        // Detached hunters must continue to wake nearby nests on the same copy.
        use crate::game::player_activity::{PlayerActivity,update_player_activity};
        app.init_resource::<PlayerActivity>().add_systems(Update,update_player_activity);
        app.update();
        let here=app.world().get::<Position>(e).unwrap();
        let activity=app.world().resource::<PlayerActivity>();
        assert!(activity.active_regions().any(|(copy,r)|copy==here.copy_number() && r==here.location().region()));
        // Run just the spawn activity system with the detached player on B1.
        use bevy::ecs::system::RunSystemOnce;
        let original=*here;
        let cave=Position::new(silkroad_game_base::LocalLocation(32775u16.into(),cgmath::Vector2::new(-150.,6300.)).to_global().with_y(224.), Heading(0.));
        app.world_mut().entity_mut(e).insert(cave);
        app.world_mut().run_system_once(update_player_activity).unwrap();
        let activity=app.world().resource::<PlayerActivity>();
        assert!(activity.is_dungeon_part_active(&cave,false));
        assert!(activity.is_dungeon_part_active(&cave,true));
        assert!(!activity.is_dungeon_part_active(&original,false));
        app.world_mut().entity_mut(e).insert(original);
        if let Some(notice) = restart {
            let shutdown = crate::management::ShutdownRequest::default();
            if notice == "shutdown" {
                shutdown.request();
            } else {
                shutdown.observe_notice(notice, std::time::Instant::now());
            }
            app.insert_resource(shutdown);
            app.add_systems(Last, crate::net::despawn_disconnected);
            app.update();
            let closed = app.world_mut().resource_mut::<Messages<ClientDisconnectedEvent>>()
                .drain().map(|event| event.0).collect::<Vec<_>>();
            assert_eq!(closed, vec![e]);
            assert!(app.world().get_entity(e).is_err());
            return;
        }
        // The closest monster was unreachable. The next search must pick
        // another one even if the blocked monster is still visible.
        app.world_mut().get_mut::<Run>(e).unwrap().pursuit.unreachable
            .insert(monster, Duration::from_secs(10));
        let other = GameEntity { unique_id: 43, ref_id: 5 };
        let alternative = app.world_mut().spawn((
            other,
            Position::new(GlobalPosition(cgmath::Vector3::new(10060., 0., 10000.)), Heading(0.)),
            Health::new(100),
            Monster { target: None, rarity: silkroad_definitions::rarity::EntityRarityType::Normal.into() },
        )).id();
        app.world_mut().get_mut::<Visibility>(e).unwrap().entities_in_radius
            .insert(crate::comp::EntityReference(alternative, other));
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
        app.update();
        assert_eq!(app.world().get::<Run>(e).unwrap().last.unwrap().0, alternative);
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
        for id in (14840..=14845).chain(14862..=14867) {
            assert!(!plan.accepts(id, 0, false, false));
            plan.monsters.push(id);
            assert!(plan.accepts(id, 0, false, false));
            plan.exclude.push(id);
            assert!(!plan.accepts(id, 0, false, false));
            plan.monsters.clear();
        }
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
