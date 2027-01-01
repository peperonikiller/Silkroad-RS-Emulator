//! Local admin overrides. Each desk keeps the rules it advertised until registration closes.
use super::{Arena, ArenaType, Game, GameConfig, PARTY, SOLO};
use bevy::prelude::*;
use chrono::{Datelike, Duration, NaiveDateTime};
use serde::Deserialize;
use serde_json::json;
use std::{fs, path::PathBuf};

pub(super) const IDS: [&str; 8] = [
    "random", "party", "guild", "job", "styria", "capture", "solo", "survival",
];
pub(super) const KINDS: [ArenaType; 5] = [
    ArenaType::Random,
    ArenaType::Party,
    ArenaType::Guild,
    ArenaType::Job,
    ArenaType::Styria,
];
pub(super) fn battle(k: ArenaType) -> usize {
    if k == ArenaType::Styria {
        4
    } else {
        k as usize
    }
}
pub(super) fn index(g: Game) -> usize {
    match g {
        Game::Battle(k, _) => battle(k),
        Game::Capture => 5,
        Game::Solo(_) => 6,
        Game::Party(_) => 7,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    #[default]
    Server,
    Off,
    Custom,
}

#[derive(Clone, Copy, Default, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    source: Source,
    days: u8,
    start: u32,
    every: u32,
    runs: u32,
    pub signup: u32,
    pub minutes: u32,
    pub min: usize,
    pub max: usize,
    pub level: u8,
    pub group: usize,
    pub wait: u32,
    pub rules: u8,
}
impl Profile {
    pub fn custom(self) -> Option<Self> {
        (self.source == Source::Custom).then_some(self)
    }
    pub fn inherited(self) -> bool {
        self.source == Source::Server
    }
    fn valid(self, i: usize) -> bool {
        let cap = [32, 32, 16, 32, 100, 8, 32, 16][i];
        let duration = [60, 60, 60, 60, 60, 20, 30, 30][i];
        (1..=127).contains(&self.days)
            && self.start < 1440
            && (1..=1440).contains(&self.every)
            && (1..=48).contains(&self.runs)
            && self.start + (self.runs - 1) * self.every < 1440
            && (1..=180).contains(&self.signup)
            && (1..=duration).contains(&self.minutes)
            && (if i == 6 { 2 } else { 1 }..=cap).contains(&self.min)
            && (self.min..=cap).contains(&self.max)
            && (1..=140).contains(&self.level)
            && (i != 4 || self.level >= 70)
            && (1..=if i == 2 { 16 } else { 8 }).contains(&self.group)
            && (!matches!(i, 1 | 2 | 7) || self.group <= self.max)
            && (0..=1800).contains(&self.wait)
            && (1..=3).contains(&self.rules)
    }
    fn window(self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        self.custom()?;
        for day in [now.date(), now.date().pred_opt()?] {
            if self.days & (1 << day.weekday().num_days_from_monday()) == 0 {
                continue;
            }
            let first = day.and_hms_opt(0, 0, 0)? + Duration::minutes(self.start.into());
            if now < first {
                continue;
            }
            // A single opening can outlast its unused repeat interval.
            let n = ((now - first).num_minutes() / i64::from(self.every)).min(i64::from(self.runs - 1));
            let end = first + Duration::minutes(n * i64::from(self.every) + i64::from(self.signup));
            if now < end {
                return Some(end);
            }
        }
        None
    }
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    revision: String,
    events: [Profile; 8],
}
impl Plan {
    fn valid(&self) -> bool {
        if self.revision.len() != 24 || !self.revision.bytes().all(|b| b.is_ascii_hexdigit()) {
            return false;
        }
        let mut busy = vec![false; 3 * 10080];
        for (i, p) in self.events.iter().copied().enumerate() {
            if !p.valid(i) {
                return false;
            }
            if p.custom().is_none() {
                continue;
            }
            let desk = if i < 5 {
                0
            } else if i == 5 {
                1
            } else {
                2
            };
            let span = p.signup + if i < 6 { p.minutes + 2 } else { 0 };
            for d in 0..7 {
                if p.days & (1 << d) == 0 {
                    continue;
                }
                for run in 0..p.runs {
                    for m in 0..span {
                        let t = (1440 * d + p.start + run * p.every + m) % 10080;
                        if std::mem::replace(&mut busy[desk * 10080 + t as usize], true) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

/// Aggregate resolved outcomes only. Early departures are not completed results.
#[derive(serde::Serialize, Deserialize)]
pub(super) struct Summary {
    at: i64,
    mode: String,
    level: u32,
    totals: [usize; 3],
}

impl Summary {
    pub(super) fn new(game: Game, level: u32, totals: [usize; 3]) -> Self {
        Self { at: chrono::Utc::now().timestamp_millis(), mode: IDS[index(game)].to_owned(), level, totals }
    }
}

#[derive(Default)]
pub(super) struct Control {
    recent: std::collections::VecDeque<Summary>,
    restored: bool,
    plan: Plan,
    pub live: [Profile; 8],
    pub survival_custom: bool,
    pub next_check: std::time::Duration,
    invalid: bool,
}
impl Control {
    pub(super) fn record(&mut self, summary: Summary) {
        self.recent.push_front(summary);
        self.recent.truncate(100);
    }

    fn restore(&mut self, status: &std::path::Path) {
        if self.restored {
            return;
        }
        self.restored = true;
        #[derive(Deserialize)]
        struct Previous {
            recent: Vec<Summary>,
        }
        if let Some(previous) = fs::read(status).ok().and_then(|bytes| serde_json::from_slice::<Previous>(&bytes).ok()) {
            self.recent.extend(previous.recent.into_iter().filter(|m| IDS.contains(&m.mode.as_str())));
            self.recent.truncate(100);
        }
    }

    pub fn get(&self, game: Game) -> Option<Profile> {
        self.live[index(game)].custom()
    }
    pub fn sync(&mut self, battle: bool, capture: bool, survival: bool) {
        if !battle {
            self.live[..5].copy_from_slice(&self.plan.events[..5]);
        }
        if !capture {
            self.live[5] = self.plan.events[5];
        }
        if !survival {
            self.live[6..].copy_from_slice(&self.plan.events[6..]);
        }
    }
    pub fn opening(&self, range: std::ops::Range<usize>, now: NaiveDateTime) -> Option<(usize, NaiveDateTime)> {
        range
            .into_iter()
            .find_map(|i| self.live[i].window(now).map(|end| (i, end)))
    }
    pub fn survival(&self, now: NaiveDateTime) -> Option<(u8, NaiveDateTime)> {
        self.opening(6..8, now)
            .map(|(i, end)| (if i == 6 { SOLO } else { PARTY }, end))
    }
}

pub(super) fn poll(
    mut arena: ResMut<Arena>,
    settings: Res<GameConfig>,
    time: Res<Time>,
    mut last: Local<Option<String>>,
) {
    let elapsed = time.elapsed();
    if elapsed < arena.control.next_check {
        return;
    }
    arena.control.next_check = elapsed + std::time::Duration::from_secs(3);
    let Some(file) = std::env::var_os("SKRILLAX_SMC_SETTINGS").map(PathBuf::from) else {
        return;
    };
    let Some(dir) = file.parent() else { return };
    arena.control.restore(&dir.join("pvp-status.json"));
    let path = dir.join("pvp.json");
    match fs::read_to_string(path) {
        Ok(raw) if last.as_ref() != Some(&raw) => {
            match serde_json::from_str::<Plan>(&raw) {
                Ok(plan) if plan.valid() => {
                    arena.control.plan = plan;
                    arena.control.invalid = false;
                },
                _ => {
                    arena.control.invalid = true;
                    tracing::warn!("Rejected PvP schedule, retaining previous settings");
                },
            }
            *last = Some(raw);
        },
        Ok(_) => (),
        Err(e) => arena.control.invalid = e.kind() != std::io::ErrorKind::NotFound || last.is_some(),
    }
    let now = crate::game::events::schedule::now();
    let fmt = |t: NaiveDateTime| t.format("%a %H:%M").to_string();
    let span = |s: &crate::game::events::schedule::Schedule| {
        s.current(now)
            .or_else(|| s.next(now))
            .map(|w| format!("{} – {}", fmt(w.start), fmt(w.end)))
    };
    let switches = &settings.systems;
    let rows:Vec<_>=(0..8).map(|i|{
        let closes=match i{
            0..=4=>arena.battle.as_ref().filter(|r|battle(r.kind)==i)
                .map(|r|now+Duration::seconds(r.until.saturating_sub(elapsed).as_secs() as i64)),
            5=>arena.capture.as_ref().map(|r|r.end),
            _=>arena.survival.filter(|(k,_)|*k==if i==6{SOLO}else{PARTY}).map(|(_,end)|end),
        };
        let waiting:usize=arena.units.iter().filter(|u|index(u.game)==i).map(|u|u.members.len()).sum();
        let active:usize=arena.matches.iter().filter(|m|index(m.game)==i).map(|m|m.members.len()).sum();
        let enabled=match i{
            0..=4=>switches.battle_arena && (i<3||switches.jobs) && (i!=4||!arena.missing.styria),
            5=>switches.capture_the_flag && !arena.missing.capture,
            _=>switches.survival_arena && !arena.missing.survival.iter().all(|b|*b)
        };
        let server=match i{
            4=>span(&settings.arena.styria),5=>span(&settings.capture_the_flag.schedule),
            0..=3 if !settings.arena.teams.iter().any(|k|battle(k.kind())==i)=>None,
            _=>span(&settings.arena.schedule)
        };
        json!({"id":IDS[i],"waiting":waiting,"active":active,"closes":closes.map(fmt),"enabled":enabled,"server":server})
    }).collect();
    let report = json!({"at":chrono::Utc::now().timestamp_millis(),"revision":arena.control.plan.revision,"invalid":arena.control.invalid,"rows":rows,"recent":arena.control.recent,
        "fortress":if switches.fortress_war{span(&settings.fortress.schedule)}else{None}});
    let temp = dir.join("pvp-status.tmp");
    if fs::write(&temp, report.to_string()).is_ok() {
        let _ = fs::rename(&temp, dir.join("pvp-status.json"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan() -> Plan {
        let mut p = Plan {
            revision: "a".repeat(24),
            ..default()
        };
        for row in &mut p.events {
            *row = Profile {
                days: 127,
                start: 120,
                every: 120,
                runs: 1,
                signup: 10,
                minutes: 10,
                min: 2,
                max: 8,
                level: 70,
                group: 1,
                wait: 60,
                rules: 3,
                ..default()
            };
        }
        p
    }
    #[test]
    fn validates_limits_and_cross_day_reservations() {
        let mut p = plan();
        p.events[4].source = Source::Custom;
        p.events[4].start = 1430;
        p.events[0].source = Source::Custom;
        p.events[0].start = 5;
        assert!(!p.valid());
        p.events[0].start = 12;
        assert!(p.valid());
        p.events[4].max = 101;
        assert!(!p.valid());
        p.events[4].max = 10;
        p.events[5].minutes = 21;
        assert!(!p.valid());
    }
    #[test]
    fn custom_repeats_end_exclusively_and_open_registrations_keep_rules() {
        let mut c = Control {
            plan: plan(),
            ..default()
        };
        let row = &mut c.plan.events[4];
        row.source = Source::Custom;
        row.days = 1;
        row.runs = 3;
        let monday = chrono::NaiveDate::from_ymd_opt(2026, 12, 28)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        c.sync(false, false, false);
        for (minute, open) in [
            (119, false),
            (120, true),
            (129, true),
            (130, false),
            (240, true),
            (360, true),
            (480, false),
            (1560, false),
        ] {
            assert_eq!(c.opening(0..5, monday + Duration::minutes(minute)).is_some(), open);
        }
        let long = Profile {
            runs: 1,
            every: 1,
            signup: 90,
            ..c.live[4]
        };
        assert_eq!(
            long.window(monday + Duration::minutes(189)),
            Some(monday + Duration::minutes(210))
        );
        c.plan.events[4].min = 3;
        c.sync(true, false, false);
        assert_eq!(c.get(Game::STYRIA).unwrap().min, 2);
        c.sync(false, false, false);
        assert_eq!(c.get(Game::STYRIA).unwrap().min, 3);
    }
}

#[cfg(test)]
impl Control {
    pub(super) fn override_test(&mut self, i: usize, row: serde_json::Value) {
        self.plan.events[i] = serde_json::from_value(row).unwrap();
    }
}

#[test]
fn history_restores_once_with_latest_results_first() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("status.json");
    let mut before = Control::default();
    for n in 1..=110 {
        before.record(Summary::new(Game::Capture, n, [2, 0, 2]));
    }
    fs::write(&path, json!({"recent": before.recent}).to_string()).unwrap();
    let mut after = Control::default();
    after.record(Summary::new(Game::Solo(0), 140, [1, 0, 5]));
    after.restore(&path);
    after.restore(&path);
    assert_eq!(after.recent.len(), 100);
    assert_eq!(after.recent[0].mode, "solo");
    assert_eq!(after.recent[1].level, 110);
    assert_eq!(after.recent[99].level, 12);
}
