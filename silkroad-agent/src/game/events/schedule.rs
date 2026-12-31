//! When something is open: a list of windows in the configuration.
//!
//! ```toml
//! schedule = [
//!     { days = ["sunday"], from = "20:00", to = "22:00" },
//!     { every-minutes = 60, for-minutes = 10 },
//!     { first-date = "2026-12-20", last-date = "2027-01-06" },
//! ]
//! ```
//!
//! Every key is optional, but a window needs at least one. A key that is absent
//! does not restrict: no `days` means every day, no dates means always, no times
//! mean the whole day. `to` may be earlier than `from`: the window then ends on
//! the next day and belongs to the day on which it began. `every-minutes` counts
//! from the beginning of the window. No windows at all means never.
//!
//! All times are the clock of the machine, see [`now`]. The functions take the
//! time as an argument, so that tests need no clock.
use chrono::{Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::Deserialize;
use std::str::FromStr;

const DAY: u32 = 24 * 60;

/// The time that every schedule is compared with.
pub(crate) fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// One uninterrupted time in which something is open. `end` is not part of it.
/// `start` identifies a round, for example to count one entry for each round.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Opening {
    pub(crate) start: NaiveDateTime,
    pub(crate) end: NaiveDateTime,
}

/// The windows were checked when they were read, so a `Schedule` is always valid.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(transparent)]
pub(crate) struct Schedule(Vec<Window>);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(try_from = "RawWindow")]
struct Window {
    /// Empty means every day.
    days: Vec<Weekday>,
    first_date: Option<NaiveDate>,
    last_date: Option<NaiveDate>,
    /// Minutes after midnight, and the length in minutes.
    from: u32,
    length: u32,
    /// Minutes between two beginnings, and how long each lasts.
    repeat: Option<(u32, u32)>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
struct RawWindow {
    days: Option<Vec<String>>,
    first_date: Option<String>,
    last_date: Option<String>,
    from: Option<String>,
    to: Option<String>,
    every_minutes: Option<u32>,
    for_minutes: Option<u32>,
}

impl TryFrom<RawWindow> for Window {
    type Error = String;

    fn try_from(raw: RawWindow) -> Result<Self, String> {
        let RawWindow { days, first_date, last_date, from, to, every_minutes, for_minutes } = raw;
        if days.is_none()
            && first_date.is_none()
            && last_date.is_none()
            && from.is_none()
            && to.is_none()
            && every_minutes.is_none()
            && for_minutes.is_none()
        {
            return Err("an empty schedule window would always be open".to_owned());
        }
        let days = match days {
            Some(days) if days.is_empty() => return Err("`days` names no day".to_owned()),
            Some(days) => days.iter().map(|day| weekday(day)).collect::<Result<_, _>>()?,
            None => Vec::new(),
        };
        let first_date = first_date.as_deref().map(date).transpose()?;
        let last_date = last_date.as_deref().map(date).transpose()?;
        if let (Some(first), Some(last)) = (first_date, last_date) {
            if last < first {
                return Err(format!("`last-date` {last} is before `first-date` {first}"));
            }
        }
        let from = from.as_deref().map_or(Ok(0), minutes)?;
        let to = to.as_deref().map_or(Ok(DAY), minutes)?;
        if from == DAY {
            return Err("`from` must be earlier than 24:00".to_owned());
        }
        if from == to {
            return Err("`from` and `to` are the same time".to_owned());
        }
        let length = if to > from { to - from } else { DAY - from + to };
        let repeat = match (every_minutes, for_minutes) {
            (None, None) => None,
            (Some(every), Some(lasting)) if 0 < lasting && lasting < every && every <= length => Some((every, lasting)),
            (Some(_), Some(_)) => {
                return Err("`for-minutes` must be above 0 and below `every-minutes`, which must fit the window".to_owned())
            },
            _ => return Err("`every-minutes` and `for-minutes` belong together".to_owned()),
        };
        Ok(Self { days, first_date, last_date, from, length, repeat })
    }
}

fn weekday(text: &str) -> Result<Weekday, String> {
    Weekday::from_str(text).map_err(|_| format!("`{text}` is not a day of the week"))
}

fn date(text: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| format!("`{text}` is not a date like 2026-12-24"))
}

/// Minutes after midnight. 24:00 is the end of the day.
fn minutes(text: &str) -> Result<u32, String> {
    let digits = |part: &str| -> Option<u32> {
        let valid = part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
        valid.then(|| part.parse().ok()).flatten()
    };
    let parsed = text.split_once(':').and_then(|(hour, minute)| Some((digits(hour)?, digits(minute)?)));
    match parsed {
        Some((hour, minute)) if minute < 60 && hour * 60 + minute <= DAY => Ok(hour * 60 + minute),
        _ => Err(format!("`{text}` is not a time like 19:00")),
    }
}

impl Window {
    /// Whether a window begins on this day.
    fn begins_on(&self, day: NaiveDate) -> bool {
        use chrono::Datelike;
        (self.days.is_empty() || self.days.contains(&day.weekday()))
            && self.first_date.is_none_or(|first| first <= day)
            && self.last_date.is_none_or(|last| day <= last)
    }

    fn openings_of(&self, day: NaiveDate) -> impl Iterator<Item = Opening> + '_ {
        let start = day.and_time(NaiveTime::MIN) + Duration::minutes(self.from.into());
        let end = start + Duration::minutes(self.length.into());
        let (every, lasting) = self.repeat.unwrap_or((self.length, self.length));
        let rounds = if self.begins_on(day) { self.length.div_ceil(every) } else { 0 };
        (0..rounds).map(move |round| {
            let start = start + Duration::minutes(i64::from(round) * i64::from(every));
            Opening { start, end: end.min(start + Duration::minutes(lasting.into())) }
        })
    }
}

impl Schedule {
    /// The balloon event as the client describes it, and other rules like it.
    /// Panics on impossible numbers, so use it for constants only.
    pub(crate) fn repeating(every_minutes: u32, for_minutes: u32) -> Self {
        Self::built(RawWindow {
            every_minutes: Some(every_minutes),
            for_minutes: Some(for_minutes),
            ..RawWindow::default()
        })
    }

    /// Every day between two times such as "19:00". For constants only.
    pub(crate) fn daily(from: &str, to: &str) -> Self {
        Self::built(RawWindow { from: Some(from.to_owned()), to: Some(to.to_owned()), ..RawWindow::default() })
    }

    /// A second time on each day. For constants only.
    pub(crate) fn and(mut self, from: &str, to: &str) -> Self {
        self.0.extend(Self::daily(from, to).0);
        self
    }

    /// On one day of the week between two times. For constants only.
    pub(crate) fn weekly(day: &str, from: &str, to: &str) -> Self {
        Self::built(RawWindow {
            days: Some(vec![day.to_owned()]),
            from: Some(from.to_owned()),
            to: Some(to.to_owned()),
            ..RawWindow::default()
        })
    }

    /// The same time on several days of the week. For constants only.
    pub(crate) fn on(days: &[&str], from: &str, to: &str) -> Self {
        Self::built(RawWindow {
            days: Some(days.iter().map(|day| (*day).to_owned()).collect()),
            from: Some(from.to_owned()),
            to: Some(to.to_owned()),
            ..RawWindow::default()
        })
    }

    fn built(raw: RawWindow) -> Self {
        Self(vec![Window::try_from(raw).expect("a schedule in the code is valid")])
    }

    /// Without windows it never opens.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn has_date_bounds(&self) -> bool {
        self.0.iter().all(|w| w.first_date.is_some() && w.last_date.is_some())
    }

    #[cfg(test)]
    pub(crate) fn is_open(&self, now: NaiveDateTime) -> bool {
        self.current(now).is_some()
    }

    /// The opening that contains this moment. If windows overlap, the one that
    /// ends last. Windows that only touch each other stay separate openings.
    pub(crate) fn current(&self, now: NaiveDateTime) -> Option<Opening> {
        // A window can last until the end of the next day at most.
        let days = [now.date().pred_opt(), Some(now.date())];
        self.0
            .iter()
            .flat_map(|window| days.into_iter().flatten().flat_map(|day| window.openings_of(day)))
            .filter(|opening| opening.start <= now && now < opening.end)
            .max_by_key(|opening| opening.end)
    }

    /// The last opening that is over, if there was one in the past week.
    pub(crate) fn previous(&self, now: NaiveDateTime) -> Option<Opening> {
        let days = std::iter::successors(Some(now.date()), NaiveDate::pred_opt).take(9);
        self.0
            .iter()
            .flat_map(|window| days.clone().flat_map(|day| window.openings_of(day)))
            .filter(|opening| opening.end <= now)
            .max_by_key(|opening| opening.end)
    }

    /// The next opening that begins after this moment, for announcements.
    pub(crate) fn next(&self, now: NaiveDateTime) -> Option<Opening> {
        self.0
            .iter()
            .filter_map(|window| {
                let yesterday = now.date().pred_opt()?;
                let first = window.first_date.map_or(yesterday, |first| first.max(yesterday));
                // Yesterday, today and a full week find every weekday.
                first
                    .iter_days()
                    .take(9)
                    .flat_map(|day| window.openings_of(day))
                    .find(|opening| now < opening.start)
            })
            .min_by_key(|opening| opening.start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Schedule, String> {
        #[derive(Deserialize)]
        struct Holder {
            schedule: Schedule,
        }
        config::Config::builder()
            .add_source(config::File::from_str(text, config::FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize::<Holder>()
            .map(|holder| holder.schedule)
            .map_err(|error| error.to_string())
    }

    fn schedule(windows: &str) -> Schedule {
        read(&format!("schedule = [{windows}]")).unwrap()
    }

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    fn opening(start: &str, end: &str) -> Option<Opening> {
        Some(Opening { start: at(start), end: at(end) })
    }

    #[test]
    fn no_window_never_opens() {
        let never = schedule("");
        assert!(never.is_empty() && !never.is_open(at("2026-12-23 12:00:00")));
        assert_eq!(never.next(at("2026-12-23 12:00:00")), None);
        assert_eq!(never, Schedule::default());
    }

    #[test]
    fn a_daily_time_includes_its_beginning_and_not_its_end() {
        let evening = schedule(r#"{ from = "19:00", to = "22:00" }"#);
        assert_eq!(evening, Schedule::daily("19:00", "22:00"));
        assert!(!evening.is_open(at("2026-12-23 18:59:59")));
        assert!(evening.is_open(at("2026-12-23 19:00:00")));
        assert!(evening.is_open(at("2026-12-23 21:59:59")));
        assert!(!evening.is_open(at("2026-12-23 22:00:00")));
        assert_eq!(evening.next(at("2026-12-23 19:00:00")), opening("2026-12-24 19:00:00", "2026-12-24 22:00:00"));
        assert_eq!(evening.next(at("2026-12-23 18:00:00")), opening("2026-12-23 19:00:00", "2026-12-23 22:00:00"));
    }

    #[test]
    fn a_weekday_opens_on_that_day_only() {
        // 2026-12-27 is a Sunday.
        let war = schedule(r#"{ days = ["sunday"], from = "20:00", to = "22:00" }"#);
        assert_eq!(war, Schedule::weekly("Sunday", "20:00", "22:00"));
        assert!(war.is_open(at("2026-12-27 20:00:00")));
        assert!(!war.is_open(at("2026-12-26 20:00:00")));
        assert_eq!(war.next(at("2026-12-23 12:00:00")), opening("2026-12-27 20:00:00", "2026-12-27 22:00:00"));
        assert_eq!(war.next(at("2026-12-27 20:00:00")), opening("2027-01-03 20:00:00", "2027-01-03 22:00:00"));
        assert_eq!(war.previous(at("2026-12-27 21:59:59")), opening("2026-12-20 20:00:00", "2026-12-20 22:00:00"));
        assert_eq!(war.previous(at("2026-12-27 22:00:00")), opening("2026-12-27 20:00:00", "2026-12-27 22:00:00"));
    }

    #[test]
    fn a_window_over_midnight_belongs_to_the_day_it_began() {
        let night = schedule(r#"{ days = ["sat"], from = "22:00", to = "02:00", last-date = "2026-12-26" }"#);
        assert!(night.is_open(at("2026-12-26 23:00:00")));
        assert_eq!(night.current(at("2026-12-27 01:59:59")), opening("2026-12-26 22:00:00", "2026-12-27 02:00:00"));
        assert!(!night.is_open(at("2026-12-27 02:00:00")));
        assert!(!night.is_open(at("2026-12-26 01:00:00")), "Friday night is not Saturday night");
        assert_eq!(night.next(at("2026-12-27 01:00:00")), None);
    }

    #[test]
    fn a_repeating_window_opens_every_hour() {
        let balloon = schedule("{ every-minutes = 60, for-minutes = 10 }");
        assert_eq!(balloon, Schedule::repeating(60, 10));
        assert!(balloon.is_open(at("2026-12-23 00:00:00")));
        assert_eq!(balloon.current(at("2026-12-23 13:09:59")), opening("2026-12-23 13:00:00", "2026-12-23 13:10:00"));
        assert!(!balloon.is_open(at("2026-12-23 13:10:00")));
        assert_eq!(balloon.next(at("2026-12-23 23:05:00")), opening("2026-12-24 00:00:00", "2026-12-24 00:10:00"));
        let open = (0..DAY).filter(|&m| balloon.is_open(at("2026-12-23 00:00:00") + Duration::minutes(m.into())));
        assert_eq!(open.count(), 240);
    }

    #[test]
    fn a_repetition_counts_from_the_window_and_stops_with_it() {
        let rounds = schedule(r#"{ from = "19:30", to = "21:00", every-minutes = 40, for-minutes = 20 }"#);
        let mut now = at("2026-12-23 12:00:00");
        let mut found = Vec::new();
        while let Some(next) = rounds.next(now).filter(|next| next.start.date() == now.date()) {
            found.push((next.start.format("%H:%M").to_string(), next.end.format("%H:%M").to_string()));
            now = next.start;
        }
        let expected = [("19:30", "19:50"), ("20:10", "20:30"), ("20:50", "21:00")];
        assert_eq!(found, expected.map(|(start, end)| (start.to_owned(), end.to_owned())));
    }

    #[test]
    fn dates_are_inclusive_and_may_be_far_away() {
        let season = schedule(r#"{ first-date = "2027-12-20", last-date = "2027-12-26" }"#);
        assert!(!season.is_open(at("2027-12-19 23:59:59")));
        assert!(season.is_open(at("2027-12-20 00:00:00")));
        assert!(season.is_open(at("2027-12-26 23:59:59")));
        assert!(!season.is_open(at("2027-12-27 00:00:00")));
        assert_eq!(season.next(at("2026-01-01 00:00:00")), opening("2027-12-20 00:00:00", "2027-12-21 00:00:00"));
        assert_eq!(season.next(at("2027-12-26 00:00:00")), None);
        let sunday = schedule(r#"{ first-date = "2027-12-20", days = ["sunday"] }"#);
        assert_eq!(sunday.next(at("2026-01-01 00:00:00")), opening("2027-12-26 00:00:00", "2027-12-27 00:00:00"));
    }

    #[test]
    fn several_windows_add_up() {
        let both = schedule(
            r#"{ from = "10:00", to = "12:00" }, { from = "11:00", to = "13:00" }, { days = ["wednesday"], from = "08:00", to = "09:00" }"#,
        );
        assert_eq!(both.current(at("2026-12-23 11:30:00")), opening("2026-12-23 11:00:00", "2026-12-23 13:00:00"));
        assert_eq!(both.next(at("2026-12-23 07:00:00")), opening("2026-12-23 08:00:00", "2026-12-23 09:00:00"));
        assert_eq!(both.next(at("2026-12-24 07:00:00")), opening("2026-12-24 10:00:00", "2026-12-24 12:00:00"));
    }

    #[test]
    fn the_whole_day_can_be_written_out() {
        assert!(schedule(r#"{ from = "00:00", to = "24:00" }"#).is_open(at("2026-12-23 23:59:59")));
        let after_midnight = schedule(r#"{ from = "23:00", to = "00:00" }"#);
        assert_eq!(
            after_midnight.current(at("2026-12-23 23:30:00")),
            opening("2026-12-23 23:00:00", "2026-12-24 00:00:00")
        );
    }

    #[test]
    fn a_mistake_stops_the_start() {
        for (window, reason) in [
            ("{}", "always be open"),
            ("{ days = [] }", "names no day"),
            (r#"{ days = ["someday"] }"#, "not a day"),
            (r#"{ first-date = "24.12.2026" }"#, "not a date"),
            (r#"{ first-date = "2026-02-30" }"#, "not a date"),
            (r#"{ first-date = "2026-12-24", last-date = "2026-12-23" }"#, "before"),
            (r#"{ from = "7:00" }"#, "not a time"),
            (r#"{ from = "+7:00" }"#, "not a time"),
            (r#"{ from = "12:60" }"#, "not a time"),
            (r#"{ to = "24:01" }"#, "not a time"),
            (r#"{ from = "24:00" }"#, "earlier than 24:00"),
            (r#"{ from = "12:00", to = "12:00" }"#, "same time"),
            ("{ every-minutes = 60 }", "belong together"),
            ("{ for-minutes = 60 }", "belong together"),
            ("{ every-minutes = 60, for-minutes = 0 }", "above 0"),
            ("{ every-minutes = 60, for-minutes = 60 }", "below"),
            (r#"{ from = "12:00", to = "12:30", every-minutes = 60, for-minutes = 10 }"#, "fit the window"),
            (r#"{ form = "12:00" }"#, "form"),
        ] {
            let error = read(&format!("schedule = [{window}]")).unwrap_err();
            assert!(error.contains(reason), "{window}: {error}");
        }
    }
}
