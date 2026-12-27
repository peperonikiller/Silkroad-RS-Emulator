//! When which union may enter the shrines of Anubis and Isis, and those of Haroeris and Seth.
use super::store::{read, Decision, Points, Snapshot};
use super::{TempleConfig, ALWAYS, LEVEL};
use crate::comp::exp::Leveled;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::config::GameConfig;
use crate::ext::DbPool;
use crate::game::events::schedule::{self, Opening};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use chrono::{Datelike, Duration as Span, NaiveDateTime, Timelike};
use silkroad_game_base::SpawningState;
use silkroad_protocol::egypt_temple::{TempleStanding, TempleTime, TempleTimes, TempleUnion};
use silkroad_protocol::world::{GameNotification, JobType};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Quests add points without telling this module.
const REFRESH: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(3);
/// Minutes before the ways in open. Local choice.
const BEFORE: [u8; 4] = [30, 10, 5, 1];
/// GAMEWORLD_DISAPPEARANCE_TIME. The last one is half a minute, which the message cannot say.
const CLOSING: [u8; 5] = [30, 10, 5, 2, 1];
/// Nothing is told late: neither after a pause nor after a clock that jumped.
const LATE: Span = Span::minutes(1);

#[derive(Resource, Default)]
pub(super) struct Season {
    /// Tests set the time here.
    pub(super) clock: Option<NaiveDateTime>,
    pub(super) known: Option<Snapshot>,
    reading: Option<Receiver<Option<Snapshot>>>,
    next: Duration,
    /// The periods that the last reading was asked to decide.
    asked: [Option<NaiveDateTime>; 2],
    last: Option<NaiveDateTime>,
    /// The ways in are open, and nobody was told yet.
    untold: [bool; 2],
}

impl Season {
    pub(super) fn now(&self) -> NaiveDateTime {
        self.clock.unwrap_or_else(schedule::now)
    }

    /// Who may enter in the period that runs, also before its gates open.
    fn decision(&self, group: usize, opening: Option<Opening>) -> Option<Decision> {
        let decision = self.known.as_ref()?.periods[group]?;
        opening.filter(|opening| opening.start == decision.start).map(|_| decision)
    }

    pub(super) fn may_enter(&self, group: usize, side: JobType, config: &TempleConfig) -> bool {
        if group == ALWAYS {
            return true;
        }
        let now = self.now();
        let opening = config.schedule(group).current(now);
        let open = opening.is_some_and(|opening| now >= opening.start + config.delay());
        let allowed = match self.decision(group, opening).filter(|_| open).map(|decision| decision.entrants) {
            Some(TempleUnion::Everybody) => true,
            Some(TempleUnion::Hunters) => side == JobType::Hunter,
            Some(TempleUnion::Thieves) => side == JobType::Thief,
            Some(TempleUnion::Nobody) | None => false,
        };
        allowed && side != JobType::None
    }

    pub(super) fn points(&self, group: usize) -> (u32, u32) {
        let (hunters, thieves): Points = self.known.as_ref().map_or((0, 0), |known| known.points[group]);
        let shown = |points: u64| u32::try_from(points).unwrap_or(u32::MAX);
        (shown(hunters), shown(thieves))
    }

    /// The points count until the next period begins. The ways in open a while after that.
    fn times(&self, group: usize, config: &TempleConfig) -> TempleTimes {
        let now = self.now();
        let schedule = config.schedule(group);
        let next = schedule.next(now).map(|opening| opening.start);
        let current = schedule.current(now).map(|opening| opening.start + config.delay()).filter(|gates| now < *gates);
        TempleTimes {
            collected_until: next.map(shown).unwrap_or_default(),
            opens: current.or(next.map(|start| start + config.delay())).map(shown).unwrap_or_default(),
        }
    }

    pub(super) fn standing(&self, group: usize, config: &TempleConfig) -> TempleStanding {
        let decision = self.decision(group, config.schedule(group).current(self.now()));
        let TempleTimes { collected_until, opens } = self.times(group, config);
        let (hunters, thieves) = self.points(group);
        let entrants = decision.map_or(TempleUnion::Nobody, |decision| decision.entrants);
        TempleStanding { entrants, collected_until, opens, hunters, thieves }
    }
}

impl TempleConfig {
    fn delay(&self) -> Span {
        Span::minutes(self.gates_open_minutes.into())
    }
}

fn shown(time: NaiveDateTime) -> TempleTime {
    TempleTime { month: time.month() as u8, day: time.day() as u8, hour: time.hour() as u8, minute: time.minute() as u8 }
}

/// The minutes of a warning that is due between two looks at the clock.
fn warning(minutes: &[u8], last: NaiveDateTime, now: NaiveDateTime, moment: NaiveDateTime) -> Option<u8> {
    minutes.iter().copied().find(|&before| passed(last, now, moment - Span::minutes(before.into())))
}

fn passed(last: NaiveDateTime, now: NaiveDateTime, moment: NaiveDateTime) -> bool {
    last < moment && moment <= now && now - last <= LATE
}

pub(super) fn run(
    mut season: ResMut<Season>,
    settings: Res<GameConfig>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    time: Res<Time<Real>>,
    players: Query<(&Client, &Player, &Position, &Leveled)>,
) {
    let config = &settings.egypt_temple;
    let now = season.now();
    let openings = [0, 1].map(|group| config.schedule(group).current(now));
    if let Some(reading) = &mut season.reading {
        match reading.try_recv() {
            Err(TryRecvError::Empty) => {},
            Ok(Some(snapshot)) => {
                (season.known, season.reading) = (Some(snapshot), None);
                season.next = time.elapsed() + REFRESH;
            },
            _ => {
                season.reading = None;
                season.next = time.elapsed() + RETRY;
            },
        }
    }
    // A period that nobody decided yet does not wait for the next look at the points.
    let due = [0, 1].map(|group| {
        openings[group].filter(|_| season.decision(group, openings[group]).is_none()).map(|opening| opening.start)
    });
    let news = due != [None; 2] && due != season.asked;
    if season.reading.is_none() && (news || time.elapsed() >= season.next) {
        season.asked = due;
        let (pool, server) = ((**pool).clone(), server.0);
        season.reading = Some(tasks.create_task(async move {
            read(&pool, server, due)
                .await
                .inspect_err(|error| tracing::warn!(%error, "Could not read the points of the Egypt temple"))
                .ok()
        }));
    }

    let Some(last) = season.last.replace(now) else { return };
    // Whoever cannot enter anyway hears nothing. Local choice.
    let tell = |notice: GameNotification, group: Option<usize>| {
        for (client, player, position, level) in &players {
            let concerned = match group {
                Some(group) => super::Shrine::at(position.position().region()).is_some_and(|shrine| shrine.group == group),
                None => level.current_level() >= LEVEL,
            };
            if concerned && player.character.state == SpawningState::Finished {
                client.send(notice.clone());
            }
        }
    };
    for (group, opening) in openings.into_iter().enumerate() {
        let shrines = group as u8;
        let Some(opening) = opening.filter(|opening| opening.start + config.delay() < opening.end) else {
            season.untold[group] = false;
            continue;
        };
        let gates = opening.start + config.delay();
        if let Some(minutes) = warning(&BEFORE, last, now, gates) {
            tell(GameNotification::ShrineOpensIn { shrines, minutes }, None);
        }
        season.untold[group] |= passed(last, now, gates);
        if let Some(decision) = season.decision(group, Some(opening)).filter(|_| season.untold[group]) {
            season.untold[group] = false;
            let times = Some(season.times(group, config));
            tell(GameNotification::ShrineOpen { shrines, entrants: decision.entrants, times }, None);
        }
        if let Some(minutes) = warning(&CLOSING, last, now, opening.end).filter(|_| now >= gates) {
            tell(GameNotification::DungeonCloses { minutes }, Some(group));
        }
    }
}
