//! Native So-Ok menu and inventory operations. The SMC writes one versioned
//! schedule next to its overlay. All decisions use UTC on the game agent.
use super::{collect, rewards::Items, Draft, MainInventorySlot, Reply};
use crate::comp::{inventory::PlayerInventory, net::Client, player::Player, pos::Position};
use crate::game::inventory::checkout::{Receipt, Store};
use crate::world::WorldData;
use bevy::prelude::*;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use silkroad_data::DataEntry;
use silkroad_game_base::{Item, SpawningState};
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use silkroad_protocol::inventory::InventoryOperationResult;
use silkroad_protocol::world::{bonus, GameNotification};
use std::{collections::BTreeMap, fs, path::PathBuf, time::Duration};

const TEMPLATE: &str = include_str!("../../../../tools/smc/seasons.json");
const FLAKE: u32 = 28244;
const BOX_ID: u32 = 40753;
const LETTERS: &str = "THANKS";
pub(crate) const SNOW: u32 = 28122;
pub(crate) const SNOW_HP: u32 = 5;

pub(crate) fn hit_damage(id: u32, damage: u32) -> u32 {
    if id == SNOW { damage.min(1) } else { damage }
}
// Only ground-tradable prizes. A bound So-Ok item would disappear on spawn.
const BOSS_DROPS: [u32; 5] = [10129, 41444, 41445, 41446, 43789];
const KINDS: [&str; 3] = ["winter", "lucky", "letters"];
const TITLES: [&str; 3] = ["Freezing Winter", "Lucky Boxes", "Event Letters"];
const GOAL_PER_CHARACTER: u64 = 1_000;
const DIRTY: u32 = 41436;
const CLEAN: u32 = 41440;
const MENU: [&str; 4] = [
    "SN_QEV_SERVER_EVENT_QUEST_A",
    "SN_TALK_QEV_EVENT_120123_B",
    "SN_QEV_CH_EVENT_KISAENG_LETTER_THANKS",
    "SN_QEV_GACHA_LAMP_B",
];

#[derive(Deserialize, Clone)]
struct Event {
    enabled: bool,
    start: i64,
    end: i64,
    chance: f64,
    gap: u8,
    weights: BTreeMap<u32, u32>,
}
impl Event {
    fn active(&self, now: i64) -> bool {
        self.enabled && self.start <= now && now < self.end
    }
    fn drops(&self, level: u8, mob: u8, percent: f64) -> bool {
        (self.gap == 0 || level.abs_diff(mob) <= self.gap) && percent < self.chance
    }
    fn prize(&self, mut ticket: u32) -> Option<u32> {
        for (&id, &weight) in &self.weights {
            if ticket < weight {
                return Some(id);
            }
            ticket -= weight;
        }
        None
    }
    fn roll(&self) -> u32 {
        self.prize(rand::rng().random_range(0..self.weights.values().sum::<u32>()))
            .expect("validated nonempty pool")
    }
}
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Winter {
    #[serde(default)]
    snowflake_goal: u64,
    level: u8,
    percent: u32,
    minutes: u32,
    interval: u32,
    cap: u32,
}
// A managed window replaces the repeating game schedule, even after it
// ends. Absence preserves an existing installation until its first edit.
#[derive(Deserialize, Clone, Copy, Default)]
pub(crate) struct Carnival {
    enabled: bool,
    start: i64,
    end: i64,
}

impl Carnival {
    fn valid(self) -> bool {
        (!self.enabled && self.start == 0 && self.end == 0)
            || (self.start > 0 && self.end > self.start && self.end <= 4102444800000)
    }

    pub(crate) fn window(self, now: i64) -> Option<(super::schedule::Opening, bool)> {
        if !self.enabled || now >= self.end {
            return None;
        }
        // Compare UTC instants before formatting times on the server clock.
        let local = |ms| chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).naive_local());
        Some((super::schedule::Opening {
            start: local(self.start)?,
            end: local(self.end)?,
        }, now >= self.start))
    }
}

#[derive(Deserialize, Clone)]
struct Plan {
    carnival: Option<Carnival>,
    #[serde(default = "initial")]
    revision: String,
    events: BTreeMap<String, Event>,
    winter: Winter,
    boxes: u16,
    word: String,
}
fn initial() -> String {
    "initial".into()
}
impl Default for Plan {
    fn default() -> Self {
        serde_json::from_str(TEMPLATE).expect("checked seasonal presets")
    }
}
fn letter(b: u8) -> Option<u32> {
    LETTERS.bytes().position(|c| c == b).map(|n| 42566 + n as u32)
}
fn token(id: u32) -> bool {
    matches!(id, FLAKE | BOX_ID | 42566..=42571)
}
pub(crate) fn collectible(item: &Item) -> bool {
    token(item.reference.ref_id())
}
impl Plan {
    fn valid(&self, items: Items) -> bool {
        let w = &self.winter;
        let template = Plan::default();
        BOSS_DROPS
            .iter()
            .all(|&id| crate::game::magic_pop::unit(items, id).is_some_and(|item| item.reference.allows_ground_loot()))
            && self.carnival.is_none_or(Carnival::valid)
            && self.revision.len() <= 32
            && self.events.keys().eq(template.events.keys())
            && (1..=10).contains(&self.boxes)
            && (1..=12).contains(&self.word.len())
            && self.word.bytes().all(|c| letter(c).is_some())
            && matches!(w.level, 110 | 120 | 130 | 140)
            && w.snowflake_goal <= i32::MAX as u64 && w.snowflake_goal % 10 == 0
            && w.percent == 20
            && w.minutes == 60
            && [DIRTY, CLEAN]
                .into_iter()
                .all(|id| crate::game::magic_pop::unit(items, id).is_some())
            && (10..=3600).contains(&w.interval)
            && (1..=500).contains(&w.cap)
            && self.events.iter().all(|(key, e)| {
                (!e.enabled || (e.start > 0 && e.end > e.start && e.end <= 4102444800000))
                    && e.gap <= 140
                    && e.chance > 0.0
                    && e.chance <= 100.0
                    && e.weights.keys().eq(template.events[key].weights.keys())
                    && e.weights.values().any(|n| *n > 0)
                    && e.weights
                        .iter()
                        .all(|(&id, &n)| n <= 10000 && (n == 0 || crate::game::magic_pop::unit(items, id).is_some()))
            })
            && [FLAKE, BOX_ID, 42566, 42567, 42568, 42569, 42570, 42571]
                .into_iter()
                .all(|id| items.find_id(id).is_some_and(|r| r.common.service))
    }
    fn costs(&self, i: usize) -> Vec<(u32, u16)> {
        match i {
            0 => vec![(FLAKE, 10)],
            1 => vec![(BOX_ID, self.boxes)],
            _ => self.word.bytes().map(|b| (letter(b).unwrap(), 1)).collect(),
        }
    }
    fn exchange(&self, i: usize, items: Items, draft: &mut Draft) -> Option<()> {
        let slot = draft.inventory.empty_slot()?;
        for (id, n) in self.costs(i) {
            collect(draft, items.find_id(id)?.code(), n)?;
        }
        let item = crate::game::magic_pop::unit(items, self.events[KINDS[i]].roll())?;
        draft.inventory.put_item_at(slot, item).ok()?;
        draft.debits.push(InventoryOperationResult::success_gain_item(
            slot.as_raw(),
            crate::game::chest::build_item_content_data(&item),
        ));
        Some(())
    }
}

#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(default)]
struct Progress {
    start: i64,
    flakes: u64,
    goal: u64,
    manual_goal: bool,
    queued: u32,
    // Lifetime credits earned. The number spent lives in character_event_claims
    // in the very transaction that consumes a Dirty Lamp and delivers the clean one.
    credits: BTreeMap<u32, u32>,
    clears: u32,
    remaining: u8,
    until: i64,
    expired: i64,
}
impl Progress {
    // Remember the source of a saved goal across restarts, so returning to
    // automatic mode requests a fresh census without resetting the round.
    fn sync_goal(&mut self, goal: u64) {
        if goal != 0 || self.manual_goal {
            self.goal = goal;
            self.manual_goal = goal != 0;
        }
    }

    fn advance(&mut self, w: &Winter, now: i64) -> bool {
        if self.goal == 0 || self.flakes < self.goal {
            return false;
        }
        self.flakes -= self.goal;
        self.goal = w.snowflake_goal;
        self.until = now + i64::from(w.minutes) * 60_000;
        if self.remaining == 0 {
            self.remaining = 0b0111;
        } else {
            self.queued = self.queued.saturating_add(1);
        }
        true
    }
    fn defeat(&mut self, index: usize) -> bool {
        if self.remaining & (1 << index) == 0 {
            return false;
        }
        self.remaining &= !(1 << index);
        if self.remaining == 0 {
            if self.clears == 5 {
                self.clears = 0;
            } else {
                self.clears += 1;
                if self.clears == 5 {
                    self.remaining = 0b1111;
                }
            }
        }
        if self.remaining == 0 && self.queued > 0 {
            self.queued -= 1;
            self.remaining = 7;
        }
        true
    }
    fn cleaning(&self, id: u32) -> super::claims::Claim {
        let limit = self.credits.get(&id).copied().unwrap_or(0);
        super::claims::Claim::daily("winter-lamp-spent", limit, chrono::DateTime::UNIX_EPOCH.naive_utc())
    }
}
#[derive(Resource, Default)]
pub(crate) struct Seasonal {
    plan: Plan,
    live: u8,
    progress: Progress,
    saved: Progress,
    next: Duration,
    spawn_at: Duration,
    directory: Option<PathBuf>,
    last_file: Vec<u8>,
    error: bool,
    pending: u8,
    retry_at: Duration,
    /// Whether the players were told that the bonus runs. Not saved: nobody is online over a restart.
    told: bool,
}
impl Seasonal {
    pub(crate) fn winter_active(&self) -> bool {
        self.live & 1 != 0
    }

    /// The notice that is due. More time for a running bonus is no new start.
    fn bonus_notice(&mut self, now: i64) -> Option<GameNotification> {
        let runs = self.progress.until > now;
        if std::mem::replace(&mut self.told, runs) == runs {
            return None;
        }
        let kind = bonus::EXPERIENCE;
        Some(if runs { GameNotification::BonusStarted { kind } } else { GameNotification::BonusEnded { kind } })
    }

    pub(crate) fn has_cleaning_credit(&self, id: u32, claims: &super::claims::Claims) -> bool {
        self.progress.credits.get(&id).copied().unwrap_or(0) > 0 && claims.allows(&self.progress.cleaning(id))
    }

    fn cleanup(&self) -> Option<super::claims::Claim> {
        if self.progress.expired == 0 {
            return None;
        }
        let end = chrono::DateTime::from_timestamp_millis(self.progress.expired)?.naive_utc();
        Some(super::claims::Claim::once(
            "lucky-expiration",
            super::schedule::Opening { start: end, end },
        ))
    }
    pub(super) fn ready(&self, claims: Option<&super::claims::Claims>) -> bool {
        self.cleanup()
            .is_none_or(|claim| claims.is_some_and(|c| !c.allows(&claim)))
    }
    pub(crate) fn accepts(&self, item: &Item, claims: Option<&super::claims::Claims>) -> bool {
        match item.reference.ref_id() {
            FLAKE => self.live & 1 != 0,
            BOX_ID => self.live & 2 != 0 && self.ready(claims),
            id @ 42566..=42571 => self.live & 4 != 0 && self.plan.word.bytes().any(|c| letter(c) == Some(id)),
            _ => false,
        }
    }
    pub(super) fn start(&self) -> i64 {
        self.progress.start
    }
    pub(super) fn menu(&self) -> u8 {
        self.live | if !self.progress.credits.is_empty() { 8 } else { 0 }
    }
    pub(super) fn revision(&self) -> &str {
        &self.plan.revision
    }
    pub(crate) fn multiplier(&self) -> f32 {
        self.multiplier_at(chrono::Utc::now().timestamp_millis())
    }
    fn multiplier_at(&self, now: i64) -> f32 {
        if self.progress.until > now {
            1.0 + self.plan.winter.percent as f32 / 100.0
        } else {
            1.0
        }
    }
    pub(crate) fn carnival(&self) -> Option<Carnival> {
        if self.error { Some(Carnival::default()) } else { self.plan.carnival }
    }
    pub(crate) fn report(&self, carnival_active: bool) -> Value {
        let p = &self.progress;
        let rows:Vec<_>=KINDS.iter().enumerate().filter_map(|(i,&k)|{
        let row=&self.plan.events[k];
        (row.enabled && row.end>chrono::Utc::now().timestamp_millis()).then(||json!({"name":TITLES[i],"key":k,"start":row.start,"end":row.end,"active":self.live&(1<<i)!=0,"chance":row.chance,"gap":row.gap}))
    }).collect();
        json!({"revision":self.plan.revision,"error":self.error,"events":rows,"active":KINDS.iter().enumerate().filter_map(|(i,k)|(self.live&(1<<i)!=0).then_some(*k)).chain(carnival_active.then_some("carnival")).collect::<Vec<_>>(),
        "snowflakeGoal":self.plan.winter.snowflake_goal,"goalPerCharacter":GOAL_PER_CHARACTER,"level":self.plan.winter.level,"flakes":p.flakes,"goal":p.goal,"until":p.until,"clears":p.clears,"bosses":p.remaining.count_ones(),"percent":self.plan.winter.percent,"minutes":self.plan.winter.minutes,"boxes":self.plan.boxes,"word":self.plan.word})
    }
    fn reload(&mut self, dir: &std::path::Path) -> Result<(), String> {
        let path = dir.join("seasonal.json");
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        if bytes == self.last_file {
            return Ok(());
        }
        let plan: Plan = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if !plan.valid(WorldData::items()) {
            return Err("invalid schedule or unavailable prize".into());
        }
        if self.directory.is_none() {
            let state = dir.join("seasonal-progress.json");
            if state.exists() {
                self.progress =
                    serde_json::from_slice(&fs::read(state).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                self.saved = self.progress.clone();
            }
            self.directory = Some(dir.to_owned());
        }
        self.last_file = bytes;
        self.plan = plan;
        Ok(())
    }
    fn save(&mut self) -> std::io::Result<()> {
        if self.saved == self.progress {
            return Ok(());
        }
        if let Some(dir) = &self.directory {
            let tmp = dir.join("seasonal-progress.tmp");
            fs::write(&tmp, serde_json::to_vec(&self.progress)?)?;
            fs::rename(tmp, dir.join("seasonal-progress.json"))?;
            self.saved = self.progress.clone();
        }
        Ok(())
    }
}

pub(super) fn choices(mask: u8) -> Vec<String> {
    MENU.iter()
        .enumerate()
        .filter_map(|(i, k)| (mask & (1 << i) != 0).then(|| k.to_string()))
        .collect()
}
fn clean_lamp(p: &Progress, id: u32, claims: &super::claims::Claims, items: Items, draft: &mut Draft) -> Option<()> {
    if p.credits.get(&id).copied().unwrap_or_default() == 0 {
        return None;
    }
    let claim = p.cleaning(id);
    if !claims.allows(&claim) {
        return None;
    }
    let slot = draft.inventory.empty_slot()?;
    let lamp = crate::game::magic_pop::unit(items, CLEAN)?;
    collect(draft, items.find_id(DIRTY)?.code(), 1)?;
    draft.inventory.put_item_at(slot, lamp).ok()?;
    draft.debits.push(InventoryOperationResult::success_gain_item(
        slot.as_raw(),
        crate::game::chest::build_item_content_data(&lamp),
    ));
    draft.progress = Some(crate::game::inventory::checkout::Progress::Event(claim));
    Some(())
}
pub(super) fn trade(
    s: &Seasonal,
    index: usize,
    id: u32,
    claims: Option<&super::claims::Claims>,
    bag: &PlayerInventory,
    gold: crate::comp::gold::GoldPouch,
    client: &Client,
) -> Option<Draft> {
    if index >= 4
        || s.menu() & (1 << index) == 0
        || (index < 3 && !s.plan.events[KINDS[index]].active(chrono::Utc::now().timestamp_millis()))
        || bag.busy()
    {
        return None;
    }
    if bag.empty_slot().is_none() {
        super::talk::say(client, "SN_TALK_QEV_SERVER_EVENT_QUEST_D");
        return None;
    }
    let mut draft = Draft::new(bag, gold);
    if index == 3 {
        if clean_lamp(&s.progress, id, claims?, WorldData::items(), &mut draft).is_none() {
            notice(
                client,
                "Bring one Dirty Lamp and a winter boss cleaning credit to Event So-Ok.".into(),
            );
            return None;
        }
        return Some(draft);
    }
    if s.plan.exchange(index, WorldData::items(), &mut draft).is_none() {
        let need = match index {
            0 => "10 Snowflakes".to_owned(),
            1 => format!("{} Lucky Box(es)", s.plan.boxes),
            _ => s.plan.word.clone(),
        };
        notice(client, format!("Event So-Ok needs {need} and one empty slot."));
        return None;
    }
    Some(draft)
}
pub(super) fn notice(client: &Client, msg: String) {
    client.send(ChatUpdate::new(ChatSource::Notice, msg));
}
/// The client shows it as a banner and in the chat, like its own bonus events.
pub(super) fn announce_bonus(mut s: ResMut<Seasonal>, players: Query<(&Client, &Player)>) {
    let Some(news) = s.bonus_notice(chrono::Utc::now().timestamp_millis()) else { return };
    for (client, player) in &players {
        if player.character.state == SpawningState::Finished {
            client.send(news.clone());
        }
    }
}

fn tell(players: &Query<(&Client, &Player)>, msg: String) {
    for (client, p) in players {
        if p.character.state == SpawningState::Finished {
            notice(client, msg.clone())
        }
    }
}

// Take a fresh snapshot for each collection round. Joining/leaving the
// world cannot change the threshold, and another shard never counts here.
async fn character_goal(pool: sqlx::PgPool, server: i32) -> Result<u64, sqlx::Error> {
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM characters WHERE server_id=$1 AND (deletion_end IS NULL OR deletion_end > NOW())",
    )
    .bind(server)
    .fetch_one(&pool)
    .await?;
    Ok(total as u64 * GOAL_PER_CHARACTER)
}
#[derive(Default)]
pub(super) struct Census {
    result: Option<tokio::sync::oneshot::Receiver<Result<u64, sqlx::Error>>>,
    retry: Duration,
}
pub(super) fn tick(
    mut s: ResMut<Seasonal>,
    clock: Res<Time<Real>>,
    players: Query<(&Client, &Player)>,
    mut census: Local<Census>,
    server: Option<Res<crate::server_plugin::ServerId>>,
    tasks: Res<crate::tasks::TaskCreator>,
    pool: Res<crate::ext::DbPool>,
) {
    if clock.elapsed() < s.next {
        return;
    }
    s.next = clock.elapsed() + Duration::from_secs(1);
    let Some(path) = std::env::var_os("SKRILLAX_SMC_SETTINGS").map(PathBuf::from) else {
        return;
    };
    let Some(dir) = path.parent() else { return };
    if s.directory.is_none() && !dir.join("seasonal.json").exists() {
        return;
    }
    let now = chrono::Utc::now().timestamp_millis();
    let result = s.reload(dir);
    if let Err(ref error) = result {
        if !s.error {
            tracing::error!(%error,"Seasonal schedule unavailable")
        }
    }
    let before = s.live;
    s.live = 0;
    if result.is_ok() {
        for (i, k) in KINDS.iter().enumerate() {
            if s.plan.events[*k].active(now) {
                s.live |= 1 << i
            }
        }
    }
    for i in 0..3 {
        if (s.live ^ before) & (1 << i) != 0 {
            tell(
                &players,
                format!(
                    "{} {}",
                    TITLES[i],
                    if s.live & (1 << i) != 0 {
                        "has started. Visit Event So-Ok!"
                    } else {
                        "has ended."
                    }
                ),
            );
        }
    }
    let lucky = &s.plan.events["lucky"];
    if result.is_ok() && lucky.enabled && now >= lucky.end && s.progress.expired < lucky.end {
        s.progress.expired = lucky.end
    }
    if s.live & 1 != 0 {
        let start = s.plan.events["winter"].start;
        if s.progress.start != start {
            s.progress = Progress {
                start,
                expired: s.progress.expired,
                credits: std::mem::take(&mut s.progress.credits),
                until: s.progress.until,
                ..Default::default()
            };
            s.pending = 0;
        }
        let s = &mut *s;
        let w = &s.plan.winter;
        s.progress.sync_goal(w.snowflake_goal);
        if s.progress.manual_goal {
            // Never let a late census overwrite an admin change.
            *census = Census::default();
        } else if s.progress.goal == 0 {
            use tokio::sync::oneshot::error::TryRecvError;
            if let Some(rx) = &mut census.result {
                match rx.try_recv() {
                    Err(TryRecvError::Empty) => {},
                    result => {
                        census.result = None;
                        match result {
                            Ok(Ok(goal)) => s.progress.goal = goal,
                            _ => tracing::warn!("Waiting for shard character count before giving a Snowflake bonus"),
                        }
                    },
                }
            } else if let Some(server) = server.filter(|_| clock.elapsed() >= census.retry) {
                census.result = Some(tasks.create_task(character_goal((**pool).clone(), i32::from(server.0))));
                census.retry = clock.elapsed() + Duration::from_secs(10);
            }
        }
        if s.progress.advance(w, now) {
            if s.progress.queued == 0 {
                s.pending = 0;
            }
            census.retry = Duration::ZERO;
            tell(
                &players,
                format!(
                    "Snowflake goal reached! +{}% EXP and skill EXP for {} minutes. White Knights {}!",
                    w.percent,
                    w.minutes,
                    if s.progress.queued > 0 {
                        "will follow this wave"
                    } else {
                        "have arrived"
                    }
                ),
            );
        }
    }
    let saved = s.save();
    if let Err(ref error) = saved {
        if !s.error {
            tracing::error!(%error,"Saving seasonal progress failed")
        }
    }
    s.error = result.is_err() || saved.is_err();
}

use crate::comp::{
    damage::DamageReceiver,
    gold::GoldPouch,
    monster::{Monster, SpawnedBy},
    GameEntity, Health,
};
use crate::event::{EntityDeath, SpawnMonster};
use crate::game::drop::SpawnDrop;
use crate::world::monster_data::is_town;
use silkroad_game_base::GlobalLocation;

// Credit the gauge only after the ten-flake exchange commits, including
// a player disconnecting between So-Ok and the database acknowledgement.
pub(in crate::game) fn contribute(cmd: &mut Commands, start: i64) {
    cmd.queue(move |world: &mut World| {
        if let Some(mut s) = world.get_resource_mut::<Seasonal>() {
            if s.progress.start == start {
                s.progress.flakes = s.progress.flakes.saturating_add(10);
            }
        }
    });
}

// Choose safe, open-world ground near each landmark. The official files list
// the models and levels but do not supply the winter event's server positions.
const FIELDS: [(f32, f32); 4] = [(6417., 895.), (4978., 306.), (4253., -33.), (4920., 306.)];
fn ground(
    nav: &crate::ext::Navmesh,
    settings: &crate::config::GameConfig,
    center: GlobalLocation,
) -> Option<GlobalLocation> {
    for n in 0..128 {
        let a = n as f32 * 2.4;
        let pos = GlobalLocation(center.0 + cgmath::Vector2::new(a.cos(), a.sin()) * (n as f32).sqrt() * 70.);
        if !is_town(pos.region())
            && !settings.disabled_regions.contains(&pos.region().id())
            && nav.height_for(pos).is_some()
        {
            return Some(pos);
        }
    }
    None
}
pub(super) fn spawns(
    mut s: ResMut<Seasonal>,
    clock: Res<Time<Real>>,
    settings: Res<crate::config::GameConfig>,
    players: Query<(&Player, &Position, &Health)>,
    mobs: Query<(Entity, &Position, &SpawnedBy, &Health), With<Monster>>,
    nav: Res<crate::ext::Navmesh>,
    mut out: MessageWriter<SpawnMonster>,
    mut cmd: Commands,
    mut previous: Local<bool>,
    mut next: Local<Duration>,
) {
    let on = s.live & 1 != 0;
    if (!on && !*previous) || clock.elapsed() < *next {
        return;
    }
    *next = clock.elapsed() + Duration::from_secs(2);
    *previous = on;
    let mut existing = 0;
    let mut snow = Vec::new();
    for (entity, pos, by, hp) in &mobs {
        let SpawnedBy::Winter(start, slot) = *by else { continue };
        if hp.is_dead() {
            continue;
        }
        if !on || start != s.progress.start {
            cmd.entity(entity).try_despawn();
            continue;
        }
        if let Some(index) = slot {
            existing |= 1 << index;
        } else if players
            .iter()
            .any(|(_, near, _)| near.copy_number() == pos.copy_number() && near.distance_to(pos) < 1500. * 1500.)
        {
            snow.push(*pos);
        } else {
            cmd.entity(entity).try_despawn();
        }
    }
    if !on {
        return;
    }
    if clock.elapsed() >= s.retry_at {
        s.pending = 0;
        s.retry_at = clock.elapsed() + Duration::from_secs(15)
    }
    let level = s.plan.winter.level;
    for (index, (x, z)) in FIELDS.iter().copied().enumerate() {
        let bit = 1 << index;
        if s.progress.remaining & !(existing | s.pending) & bit == 0 {
            continue;
        }
        let boss = if index == 3 { "PRINCESS" } else { "WHITEKNIGHT" };
        let code = format!("MOB_EV_WINTER_{boss}_{level}");
        let Some(def) = WorldData::characters().find_code(&code).filter(|d| d.common.service) else {
            continue;
        };
        let Some(location) = ground(&nav, &settings, GlobalLocation::from_ingame_location(x, z)) else {
            continue;
        };
        out.write(SpawnMonster {
            ref_id: def.ref_id(),
            location,
            beside: None,
            spawner: Some(SpawnedBy::Winter(s.progress.start, Some(index as u8))),
            rarity: Some(silkroad_definitions::rarity::EntityRarityType::Unique.into()),
        });
        s.pending |= bit;
    }
    if clock.elapsed() < s.spawn_at {
        return;
    }
    s.spawn_at = clock.elapsed() + Duration::from_secs(s.plan.winter.interval.into());
    if WorldData::characters().find_id(SNOW).is_none() {
        return;
    }
    let mut rng = rand::rng();
    for (p, pos, hp) in &players {
        if snow.len() >= s.plan.winter.cap as usize {
            break;
        }
        let at = pos.location();
        if p.character.state != SpawningState::Finished
            || hp.is_dead()
            || pos.copy_number() != 0
            || (at.region().is_dungeon() && !matches!(at.region().id(), 0x8004..=0x8007))
            || is_town(at.region())
            || snow.iter().any(|a| a.distance_to(pos) < 300. * 300.)
        {
            continue;
        }
        for _ in 0..12 {
            let angle = rng.random_range(0.0f32..std::f32::consts::TAU);
            let location =
                GlobalLocation(at.0 + cgmath::Vector2::new(angle.cos(), angle.sin()) * rng.random_range(120.0..280.0));
            if is_town(location.region())
                || settings.disabled_regions.contains(&location.region().id())
                || (at.region().is_dungeon() && at.region() != location.region())
                || nav.footing(pos.position(), location).is_none()
                || !nav.clear_segment(pos, location, |_| true)
            {
                continue;
            }
            out.write(SpawnMonster {
                ref_id: SNOW,
                location,
                beside: Some(*pos),
                spawner: Some(SpawnedBy::Winter(s.progress.start, None)),
                rarity: None,
            });
            snow.push(*pos);
            break;
        }
    }
}

pub(super) fn kills(
    mut s: ResMut<Seasonal>,
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&Position, &SpawnedBy, Option<&DamageReceiver>), With<Monster>>,
    players: Query<(Entity, &GameEntity, &crate::comp::exp::Leveled), With<Player>>,
    owners: Query<(&Player, Option<&Client>)>,
    parties: Res<crate::game::party::Parties>,
    mut drops: MessageWriter<SpawnDrop>,
) {
    for death in deaths.read() {
        if s.live == 0 {
            continue;
        }
        let Ok((pos, by, damage)) = monsters.get(death.died.0) else {
            continue;
        };
        let mut drop = |id, owner: crate::comp::EntityReference, share: bool| {
            let Some(item) = crate::game::magic_pop::unit(WorldData::items(), id) else {
                return;
            };
            let shared_party = if share { parties.loot_party(owner.0) } else { None };
            drops.write(SpawnDrop {
                item,
                origin: *pos,
                fallback_y: pos.position().y,
                owner: shared_party.is_none().then_some(owner),
                shared_party,
                quest_id: None,
                trader: None,
            });
        };
        if let SpawnedBy::Winter(start, Some(index)) = *by {
            if s.live & 1 == 0 || s.progress.start != start {
                continue;
            }
            let winner = damage
                .and_then(|d| {
                    players
                        .iter()
                        .map(|(entity, obj, _)| {
                            (
                                (
                                    d.total_damage_of(obj.unique_id),
                                    death.killer.is_some_and(|k| k.0 == entity),
                                    std::cmp::Reverse(obj.unique_id),
                                ),
                                crate::comp::EntityReference(entity, *obj),
                            )
                        })
                        .filter(|(key, _)| key.0 > 0)
                        .max_by_key(|(key, _)| *key)
                        .map(|(_, owner)| owner)
                })
                .or_else(|| death.killer.filter(|k| players.contains(k.0)));
            let Some(winner) = winner else { continue };
            if !s.progress.defeat(index as usize) {
                continue;
            }
            if let Ok((player, client)) = owners.get(winner.0) {
                let earned = s.progress.credits.entry(player.character.id as u32).or_default();
                *earned = earned.saturating_add(1).min(i32::MAX as u32);
                if let Some(client) = client {
                    notice(client,"You earned one Lamp Cleaning credit. Bring a Dirty Lamp to Event So-Ok and select Hand the lamp.".into());
                }
            }
            if s.progress.remaining == 15 {
                s.pending = 0;
            }
            let count = if index == 3 { 3 } else { 1 };
            for _ in 0..count {
                drop(BOSS_DROPS[rand::rng().random_range(0..BOSS_DROPS.len())], winner, false);
            }
            if let Err(error) = s.save() {
                tracing::error!(%error,"Saving winter wave failed")
            }
            continue;
        }
        let Some(killer) = death.killer else { continue };
        let Ok((_, _, level)) = players.get(killer.0) else {
            continue;
        };
        let Some(mob) = WorldData::characters().find_id(death.died.1.ref_id) else {
            continue;
        };
        let mut rng = rand::rng();
        let roll = |e: &Event, mob: u8| e.drops(level.current_level(), mob, rand::rng().random_range(0.0..100.0));
        match *by {
            SpawnedBy::Winter(start, None) if s.live & 1 != 0 && start == s.progress.start => {
                if roll(&s.plan.events["winter"], mob.level) {
                    drop(FLAKE, killer, true)
                }
            },
            SpawnedBy::Spawner(_) | SpawnedBy::None => {
                if s.live & 2 != 0 && roll(&s.plan.events["lucky"], mob.level) {
                    drop(BOX_ID, killer, true)
                }
                if s.live & 4 != 0 && roll(&s.plan.events["letters"], mob.level) {
                    let word = s.plan.word.as_bytes();
                    drop(letter(word[rng.random_range(0..word.len())]).unwrap(), killer, true)
                }
            },
            _ => {},
        }
    }
}

// Offline bags are cleaned at the next login. Mark the cutoff in the same
// checkout so an old cleanup cannot eat a new season's boxes on reconnect.
pub(super) fn expire(
    s: Res<Seasonal>,
    mut players: Query<(
        Entity,
        &Player,
        &Client,
        &mut PlayerInventory,
        &GoldPouch,
        &super::claims::Claims,
    )>,
    mut store: Store,
    mut cmd: Commands,
    ground: Query<(Entity, &crate::comp::drop::Drop)>,
    mut next: Local<Duration>,
    clock: Res<Time<Real>>,
) {
    if s.progress.expired == 0 || clock.elapsed() < *next {
        return;
    }
    *next = clock.elapsed() + Duration::from_secs(2);
    if s.live & 2 == 0 {
        for (entity, d) in &ground {
            if d.item.reference.ref_id() == BOX_ID {
                cmd.entity(entity).try_despawn()
            }
        }
    }
    let Some(claim) = s.cleanup() else { return };
    for (entity, p, c, mut bag, gold, claims) in &mut players {
        if p.character.state != SpawningState::Finished || bag.busy() || !claims.allows(&claim) {
            continue;
        }
        let mut draft = Draft::new(&bag, *gold);
        let slots: Vec<_> = bag
            .items()
            .filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && item.reference.ref_id() == BOX_ID)
            .map(|(slot, item)| (slot, item.stack_size()))
            .collect();
        if slots
            .into_iter()
            .any(|(slot, n)| super::take(&mut draft, slot, n).is_none())
        {
            continue;
        }
        draft.progress = Some(crate::game::inventory::checkout::Progress::Event(claim.clone()));
        store.submit(entity, p, &mut bag, draft, Receipt::Event(Reply::Seasonal(None)), c);
    }
}

#[cfg(test)]
pub(crate) fn simulate_boost(world: &mut World) {
    let mut state = Seasonal::default();
    state.progress.goal = GOAL_PER_CHARACTER;
    state.progress.flakes = GOAL_PER_CHARACTER;
    assert!(state.progress.advance(&state.plan.winter, chrono::Utc::now().timestamp_millis()));
    world.insert_resource(state);
}

#[cfg(test)]
pub(crate) fn simulate_final_wave(world: &mut World) {
    let mut state = world.resource_mut::<Seasonal>();
    state.live = 1;
    state.next = Duration::MAX;
    state.progress.remaining = 15;
    state.progress.clears = 5;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::magic_pop::unit;
    use crate::game::spend_item::bag;

    #[test]
    fn carnival_loads_old_plans_and_preserves_expiry_after_restart() {
        let mut data: Value = serde_json::from_str(TEMPLATE).unwrap();
        assert!(serde_json::from_value::<Plan>(data.clone()).unwrap().carnival.is_none());
        data["carnival"] = json!({"enabled":true,"start":1000,"end":1500});
        let loaded = serde_json::from_value::<Plan>(data).unwrap().carnival.unwrap();
        assert!(loaded.valid());
        assert!(loaded.window(1500).is_none());
        assert!(!Carnival { start: 1500, ..loaded }.valid());
        assert!(Carnival::default().valid());
        assert_eq!(Seasonal::default().report(true)["active"], json!(["carnival"]));
    }

    #[test]
    fn schedules_and_rolls_are_bounded() {
        let mut p = Plan::default();
        assert!(p.events.values().all(|r| !r.enabled));
        let r = p.events.get_mut("letters").unwrap();
        r.enabled = true;
        r.start = 5;
        r.end = 10;
        r.gap = 3;
        assert!(!r.active(4) && r.active(5) && !r.active(10));
        assert!(r.drops(20, 23, 0.99) && !r.drops(20, 24, 0.) && !r.drops(20, 23, 1.));
        let mut n = 0;
        for (&id, &count) in &r.weights {
            for _ in 0..count {
                assert_eq!(r.prize(n), Some(id));
                n += 1;
            }
        }
        assert!(r.prize(n).is_none());
        p.word = "HATS".into();
        assert_eq!(p.costs(2).len(), 4);
        assert_eq!(letter(b'P'), None);
    }
    #[test]
    fn manual_goal_preserves_progress_and_can_return_to_census_after_restart() {
        let mut w = Plan::default().winter;
        let mut p = Progress { goal: 21_000, flakes: 150, ..Default::default() };
        p.sync_goal(0);
        assert_eq!(p.goal, 21_000);
        w.snowflake_goal = 200;
        p.sync_goal(w.snowflake_goal);
        assert_eq!((p.flakes, p.goal), (150, 200));
        assert!(!p.advance(&w, 1));
        w.snowflake_goal = 100;
        p.sync_goal(w.snowflake_goal);
        assert!(p.advance(&w, 2));
        assert_eq!((p.flakes, p.goal, p.remaining), (50, 100, 7));
        let mut saved: Progress = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        saved.sync_goal(0);
        assert_eq!((saved.goal, saved.flakes, saved.remaining, saved.until), (0, 50, 7, p.until));
        assert!(!saved.advance(&w, 3));
    }

    #[test]
    fn gauge_waits_for_commit_and_princess_joins_on_fifth_clear() {
        let mut app = App::new();
        app.init_resource::<Seasonal>();
        let mut cmd = app.world_mut().commands();
        contribute(&mut cmd, 1);
        contribute(&mut cmd, 0);
        app.world_mut().flush();
        let seasonal = app.world().resource::<Seasonal>();
        assert_eq!(seasonal.report(false)["goalPerCharacter"], 1_000);
        let mut p = seasonal.progress.clone();
        assert_eq!(p.flakes, 10);
        let w = Plan::default().winter;
        assert!(!p.advance(&w, 1));
        for i in 1..=5 {
            p.goal = 20 * GOAL_PER_CHARACTER;
            assert_eq!(p.goal, 20_000);
            p.flakes = p.goal - 10;
            assert!(!p.advance(&w, 99));
            p.flakes += 10;
            assert!(p.advance(&w, 100));
            assert_eq!(p.until, 3600100);
            assert_eq!(p.remaining, 7);
            assert!(!p.advance(&w, 200));
            assert!(p.defeat(0) && !p.defeat(0) && p.defeat(1) && p.defeat(2));
            assert_eq!(p.clears, i);
            p = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        }
        assert_eq!(p.remaining, 15);
        for n in [3, 0, 1, 2] {
            assert!(p.defeat(n));
        }
        assert_eq!((p.clears, p.remaining), (0, 0));
    }

    #[test]
    fn shared_hour_survives_relog_and_does_not_wait_for_a_wave() {
        let mut s = Seasonal::default();
        s.progress.goal = GOAL_PER_CHARACTER;
        s.progress.flakes = GOAL_PER_CHARACTER;
        s.progress.remaining = 3;
        assert_eq!(s.multiplier_at(900), 1.);
        assert!(s.progress.advance(&s.plan.winter, 1000));
        assert_eq!((s.progress.queued, s.progress.remaining), (1, 3));
        s.progress = serde_json::from_slice(&serde_json::to_vec(&s.progress).unwrap()).unwrap();
        assert_eq!(s.multiplier_at(1000), 1.2);
        assert_eq!(s.multiplier_at(3600999), 1.2);
        assert_eq!(s.multiplier_at(3601000), 1.);
        assert!(s.progress.defeat(0) && s.progress.defeat(1));
        assert_eq!((s.progress.queued, s.progress.remaining), (0, 7));
    }
    #[test]
    fn everybody_in_the_world_hears_once_when_the_bonus_starts_and_ends() {
        let mut app = App::new();
        app.init_resource::<Seasonal>().add_systems(Update, announce_bonus);
        let peers = [1, 2, 3].map(|id| crate::chat::fixture::join(&mut app, id, &format!("Player{id}")));
        app.world_mut().get_mut::<Player>(peers[2].0).unwrap().character.state = SpawningState::Loading;
        let mut heard = |until: i64| {
            app.world_mut().resource_mut::<Seasonal>().progress.until = until;
            app.update();
            peers.each_ref().map(|(_, peer)| {
                crate::chat::fixture::received::<GameNotification>(peer).into_iter().map(|news| match news {
                    GameNotification::BonusStarted { kind: 3 } => true,
                    GameNotification::BonusEnded { kind: 3 } => false,
                    news => panic!("{news:?}"),
                }).collect::<Vec<_>>()
            })
        };
        let now = chrono::Utc::now().timestamp_millis();
        let nothing = || [(); 3].map(|()| Vec::<bool>::new());
        assert_eq!(heard(0), nothing());
        assert_eq!(heard(now - 1), nothing(), "it ended while the server was off");
        assert_eq!(heard(now + 600_000), [vec![true], vec![true], vec![]]);
        assert_eq!(heard(now + 600_000), nothing());
        assert_eq!(heard(now + 900_000), nothing(), "more time is no new start");
        assert_eq!(heard(now - 1), [vec![false], vec![false], vec![]]);
        assert_eq!(heard(now - 1), nothing());
        assert_eq!(heard(now + 600_000), [vec![true], vec![true], vec![]]);
    }
    #[tokio::test]
    #[ignore = "requires SILKROAD_TEST_DATABASE_URL"]
    async fn shard_census_and_lamp_debit() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        sqlx::raw_sql("CREATE TEMP TABLE characters(server_id integer,deletion_end timestamptz);
            INSERT INTO characters VALUES(1,NULL),(1,NULL),(2,NULL),(1,now()-interval '1 day'),(1,now()+interval '1 day');
            CREATE TEMP TABLE character_event_claims(character_id integer,event text,period timestamp,uses integer,PRIMARY KEY(character_id,event));")
            .execute(&pool).await.unwrap();
        assert_eq!(character_goal(pool.clone(), 1).await.unwrap(), 3_000);
        assert_eq!(character_goal(pool.clone(), 3).await.unwrap(), 0);
        let mut p = Progress::default();
        p.credits.insert(42, 1);
        let mut tx = pool.begin().await.unwrap();
        assert!(p.cleaning(42).write(&mut tx, 42).await.unwrap());
        tx.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert!(p.cleaning(42).write(&mut tx, 42).await.unwrap());
        assert!(!p.cleaning(42).write(&mut tx, 42).await.unwrap());
        p.credits.insert(42, 2);
        assert!(p.cleaning(42).write(&mut tx, 42).await.unwrap());
        tx.rollback().await.unwrap();
    }
    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 with Global 1.697 winter tables"]
    fn packed_seasonal_exchanges_and_bosses() {
        let items = crate::world::packed_test_items();
        let mut p = Plan::default();
        for (key, e) in &p.events {
            for id in e.weights.keys() {
                let item = unit(items, *id).unwrap_or_else(|| panic!("invalid {key} prize {id}"));
                if BOSS_DROPS.contains(id) {
                    assert!(item.reference.allows_ground_loot(), "{id}");
                }
            }
        }
        assert!(p.valid(items));
        let mut credits = Progress::default();
        credits.credits.insert(123, 1);
        let mut claims = super::super::claims::Claims::default();
        let dirty = bag(&[(17, unit(items, DIRTY).unwrap())]);
        let fresh = || Draft::new(&dirty, GoldPouch::new(0));
        assert!(clean_lamp(&credits, 124, &claims, items, &mut fresh()).is_none());
        assert!(clean_lamp(
            &credits,
            123,
            &claims,
            items,
            &mut Draft::new(&bag(&[]), GoldPouch::new(0))
        )
        .is_none());
        let mut draft = fresh();
        clean_lamp(&credits, 123, &claims, items, &mut draft).unwrap();
        assert_eq!(
            draft
                .inventory
                .items()
                .map(|(_, item)| item.reference.ref_id())
                .collect::<Vec<_>>(),
            vec![CLEAN]
        );
        claims.record(credits.cleaning(123));
        assert!(clean_lamp(&credits, 123, &claims, items, &mut fresh()).is_none());
        assert_eq!(dirty.items().next().unwrap().1.reference.ref_id(), DIRTY);
        for i in 0..3 {
            let mut slot = 17;
            let mut offered = Vec::new();
            for (id, count) in p.costs(i) {
                for _ in 0..count {
                    offered.push((slot, unit(items, id).unwrap()));
                    slot += 1;
                }
            }
            let live = bag(&offered);
            let mut draft = Draft::new(&live, GoldPouch::new(0));
            p.exchange(i, items, &mut draft).unwrap();
            assert_eq!(draft.inventory.items().count(), 1);
            assert_eq!(live.items().count(), offered.len());
            offered.pop();
            let mut short = Draft::new(&bag(&offered), GoldPouch::new(0));
            assert!(p.exchange(i, items, &mut short).is_none());
        }
        let full = bag(&(17..45)
            .map(|slot| (slot, unit(items, FLAKE).unwrap()))
            .collect::<Vec<_>>());
        assert!(p
            .exchange(0, items, &mut Draft::new(&full, GoldPouch::new(0)))
            .is_none());
        p.word = "HAPPY".into();
        assert!(!p.valid(items));
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        let chars = silkroad_data::characterdata::load_character_map(&media).unwrap();
        assert!(chars.find_id(SNOW).unwrap().common.service);
        for level in [110, 120, 130, 140] {
            for boss in ["WHITEKNIGHT", "PRINCESS"] {
                let code = format!("MOB_EV_WINTER_{boss}_{level}");
                assert!(chars.find_code(&code).unwrap().common.service);
            }
        }
        let skills = crate::world::packed_test_skills();
        for id in (38199..=38206).chain(38214..=38221) {
            assert!(skills.find_id(id).is_some(), "missing skill {id}");
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Counter {
    start: i64,
    bucket: i64,
    current: u32,
    goal: u32,
}

impl Counter {
    fn sample(p: &Progress, now: i64, last: Option<Self>) -> Option<Self> {
        // The next goal is loaded asynchronously on rollover.
        if p.goal == 0 {
            return last.filter(|old| old.start == p.start);
        }
        let goal = p.goal.min(i32::MAX as u64) as u32;
        let current = p.flakes.min(u64::from(goal)) as u32;
        let bucket = now.div_euclid(300);
        if let Some(old) = last {
            if old.start == p.start && old.goal == goal && old.bucket == bucket && old.current <= current {
                return last;
            }
        }
        Some(Self { start: p.start, bucket, current, goal })
    }
}

pub(super) fn tracker(
    s: Res<Seasonal>,
    players: Query<(Entity, &Client, &Player, Has<crate::game::recovery::Recovery>)>,
    mut loads: MessageReader<crate::input::PlayerInputEvent<silkroad_protocol::character::FinishLoading>>,
    mut told: Local<std::collections::HashMap<Entity, Counter>>,
) {
    use silkroad_protocol::world::LunarEventInfo;
    for event in loads.read() {
        told.remove(&event.player);
    }
    if !s.winter_active() && told.is_empty() {
        return;
    }
    let now = chrono::Utc::now().timestamp();
    told.retain(|entity, _| players.contains(*entity));
    for (entity, client, player, loading) in &players {
        if loading || player.character.state != SpawningState::Finished {
            told.remove(&entity);
            continue;
        }
        if !s.winter_active() {
            if told.remove(&entity).is_some() {
                client.send(LunarEventInfo::hide_snow_flakes());
            }
            continue;
        }
        let last = told.get(&entity).copied();
        if let Some(next) = Counter::sample(&s.progress, now, last) {
            if last.map(|v| (v.current, v.goal, v.start)) != Some((next.current, next.goal, next.start)) {
                client.send(LunarEventInfo::snow_flakes(next.current, next.goal));
            }
            told.insert(entity, next);
        }
    }
}

#[test]
fn winter_damage_and_counter() {
    assert_eq!([0, 2, 50000, 1, 900, 1].map(|n| hit_damage(SNOW, n)).iter().sum::<u32>(), SNOW_HP);
    assert_eq!(hit_damage(1, 2000), 2000);
    let mut p = Progress::default();
    assert!(Counter::sample(&p, 0, None).is_none());
    p.goal = 54_082;
    p.flakes = 48_382;
    let old = Counter::sample(&p, 0, None);
    p.flakes += 690;
    assert_eq!(Counter::sample(&p, 299, old).unwrap().current, 48_382);
    assert_eq!(Counter::sample(&p, 299, None).unwrap().current, 49_072);
    assert_eq!(Counter::sample(&p, 300, old).unwrap().current, 49_072);
    p.flakes = 3;
    assert_eq!(Counter::sample(&p, 3, old).unwrap().current, 3);
}
