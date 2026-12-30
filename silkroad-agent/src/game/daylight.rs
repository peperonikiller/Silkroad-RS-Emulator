use crate::comp::{net::Client, player::Player};
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::world::CelestialSync;

// Noon at the previous local agent launch (2026-12-21 23:20:22.967 UTC).
// The clock advances through downtime, independent of frame rate or simulation pauses.
const NOON_MS: i64 = 1_797_895_222_967;
const MINUTE_MS: i64 = 60 * (30_000 / 1440);
const DAY: i64 = 1440;
const SYNC_MINUTES: i64 = 15;

#[derive(Resource)]
pub struct DaylightCycle {
    minute: i64,
    offset: i64,
    changed: bool,
}

impl DaylightCycle {
    fn at(utc_ms: i64) -> Self {
        Self { minute: (utc_ms - NOON_MS).div_euclid(MINUTE_MS) + DAY / 2, offset: 0, changed: false }
    }

    pub fn now() -> Self {
        Self::at(chrono::Utc::now().timestamp_millis())
    }

    /// Set only the simulated sky. Server schedules and real-time effects keep their clocks.
    pub(crate) fn set_hour(&mut self, hour: u8) -> bool {
        if hour >= 24 {
            return false;
        }
        let delta = i64::from(hour) * 60 - self.minute.rem_euclid(DAY);
        self.offset += delta;
        self.minute += delta;
        self.changed = true;
        true
    }

    pub fn snapshot(&self) -> CelestialSync {
        let minute = self.minute.rem_euclid(DAY);
        CelestialSync {
            day: self.minute.div_euclid(DAY) as u16,
            hour: (minute / 60) as u8,
            minute: (minute % 60) as u8,
        }
    }

    fn refresh(&mut self, next: Self) -> Option<CelestialSync> {
        let minute = next.minute + self.offset;
        let due = self.changed || self.minute.div_euclid(SYNC_MINUTES) != minute.div_euclid(SYNC_MINUTES);
        self.minute = minute;
        self.changed = false;
        due.then(|| self.snapshot())
    }
}

pub fn advance_daylight(mut cycle: ResMut<DaylightCycle>, players: Query<(&Client, &Player)>) {
    let Some(clock) = cycle.refresh(DaylightCycle::now()) else {
        return;
    };
    for (client, player) in &players {
        if player.character.state == SpawningState::Finished {
            client.send(clock);
            tracing::debug!(?clock, "3027 world clock correction");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_and_counter_wrap() {
        let midnight = NOON_MS + 864_000;
        assert_eq!(
            DaylightCycle::at(midnight - 1).snapshot(),
            CelestialSync {
                day: 0,
                hour: 23,
                minute: 59
            }
        );
        assert_eq!(
            DaylightCycle::at(midnight).snapshot(),
            CelestialSync {
                day: 1,
                hour: 0,
                minute: 0
            }
        );
        assert_eq!(DaylightCycle { minute: 65536 * DAY, ..DaylightCycle::at(NOON_MS) }.snapshot().day, 0);
    }

    #[test]
    fn corrections_cross_boundaries_once_and_skip_missed_intervals() {
        let mut clock = DaylightCycle::at(NOON_MS);
        assert!(clock.refresh(DaylightCycle::at(NOON_MS + 17_999)).is_none());
        assert_eq!(clock.refresh(DaylightCycle::at(NOON_MS + 18_000)).unwrap().minute, 15);
        assert!(clock.refresh(DaylightCycle::at(NOON_MS + 18_001)).is_none());
        assert_eq!(clock.refresh(DaylightCycle::at(NOON_MS + 72_000)).unwrap().hour, 13);
    }

    #[test]
    fn gm_clock_broadcasts_once_and_continues_through_midnight() {
        let mut clock = DaylightCycle::at(NOON_MS);
        assert!(!clock.set_hour(24));
        assert_eq!(clock.snapshot().hour, 12);
        assert!(clock.set_hour(23));
        assert_eq!(clock.refresh(DaylightCycle::at(NOON_MS)), Some(CelestialSync { day: 0, hour: 23, minute: 0 }));
        assert!(clock.refresh(DaylightCycle::at(NOON_MS + MINUTE_MS)).is_none());
        assert_eq!(clock.snapshot().minute, 1);
        assert_eq!(clock.refresh(DaylightCycle::at(NOON_MS + 60 * MINUTE_MS)), Some(CelestialSync { day: 1, hour: 0, minute: 0 }));
        assert!(clock.set_hour(6));
        assert_eq!(clock.refresh(DaylightCycle::at(NOON_MS + 61 * MINUTE_MS)).unwrap().hour, 6);
    }

    #[test]
    fn fresh_agent_matches_running_world() {
        let mut clock = DaylightCycle::at(NOON_MS);
        let now = NOON_MS + 3 * 1_728_000 + 432_000;
        let update = clock.refresh(DaylightCycle::at(now)).unwrap();
        assert_eq!(update, DaylightCycle::at(now).snapshot());
        assert_eq!(
            update,
            CelestialSync {
                day: 3,
                hour: 18,
                minute: 0
            }
        );
    }
}
