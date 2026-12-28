//! "The Golden Weekend for Beginners" of Event So-Ok: the quests 420 to 423. Each is open in one
//! hour of Friday, Saturday and Sunday and gives three scrolls. See docs/npc-quests.md.
use super::*;
use crate::game::events::config::WeekendGiftsConfig;
use crate::game::events::schedule::{self, Schedule};
use chrono::{NaiveDate, NaiveDateTime};

/// NPC_CH_EVENT_KISAENG1
const SO_OK: u32 = 3861;

/// The speeches of these quests have no English text. So-Ok has said the same at another event.
const FULL: u8 = 3;
const LATE: u8 = 4;

macro_rules! gift {
    ($id:literal, $code:literal, $scroll:literal) => {
        More {
            rule: HuntDefinition {
                id: $id,
                code: $code,
                giver: SO_OK,
                turn_in: SO_OK,
                monsters: &[(0, 1)],
                item_reward: Some(($scroll, 3)),
                ..PLAIN.rule
            },
            talk: $code,
            lines: Lines { full: FULL, ..PLAIN.lines },
            limit: QuestLimit::Daily,
            givers: &[SO_OK],
            receivers: &[SO_OK],
            ..PLAIN
        }
    };
}

pub(super) const GIFTS: &[More] = &[
    gift!(420, "QEV_ALL_BASIC3_11", 24640),
    gift!(421, "QEV_ALL_BASIC3_15", 24198),
    gift!(422, "QEV_ALL_BASIC3_19", 24641),
    gift!(423, "QEV_ALL_BASIC3_23", 24196),
];

pub(in crate::game::quest) fn is_gift(quest: u32) -> bool {
    GIFTS.iter().any(|gift| gift.rule.id == quest)
}

pub(super) fn line(number: u8) -> Option<&'static str> {
    match number {
        FULL => Some("SN_QEV_CH_EVENT_KISAENG_SROR_2_D"),
        LATE => Some("SN_TALK_COMMON_FAIL"),
        _ => None,
    }
}

/// What is said when there is no gift: its hour is over, or another character of the account had it.
pub(in crate::game::quest) fn late(quest: u32) -> Option<u8> {
    is_gift(quest).then_some(LATE)
}

fn schedule_of(settings: &WeekendGiftsConfig, quest: u32) -> Option<&Schedule> {
    match quest {
        420 => Some(&settings.return_scrolls),
        421 => Some(&settings.speed_scrolls),
        422 => Some(&settings.skill_scrolls),
        423 => Some(&settings.experience_scrolls),
        _ => None,
    }
}

/// The hour that is open now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game::quest) struct GiftHour {
    /// The day on which it began, by the clock of the machine. One gift a day for an account.
    pub(in crate::game::quest) day: i32,
    /// Its end in seconds since 1970.
    pub(in crate::game::quest) ends: i64,
}

impl GiftHour {
    fn at(schedule: &Schedule, now: NaiveDateTime, seconds: i64) -> Option<Self> {
        let opening = schedule.current(now)?;
        let day = opening.start.date().signed_duration_since(NaiveDate::default()).num_days() as i32;
        Some(Self { day, ends: seconds + (opening.end - now).num_seconds() })
    }
}

impl StarterQuests {
    /// Nobody can take a gift any more.
    pub(crate) fn close_weekend_gifts(&mut self) {
        for quest in self.0.iter_mut().filter(|quest| is_gift(quest.id())) {
            quest.closed = true;
            quest.gift_hour = None;
        }
    }

    /// `now` and `seconds` are the same moment.
    pub(in crate::game::quest) fn look_at(&mut self, settings: &WeekendGiftsConfig, now: NaiveDateTime, seconds: i64) {
        for quest in &mut self.0 {
            if let Some(schedule) = schedule_of(settings, quest.id()) {
                quest.gift_hour = GiftHour::at(schedule, now, seconds);
            }
        }
    }
}

/// Looks at the clock once a second.
pub(crate) fn watch(
    settings: Res<GameConfig>, time: Res<Time<Real>>, mut next: Local<Duration>, mut rules: ResMut<StarterQuests>,
) {
    if time.elapsed() >= *next {
        *next = time.elapsed() + Duration::from_secs(1);
        rules.look_at(&settings.events.weekend_gifts, schedule::now(), quest_now());
    }
}
